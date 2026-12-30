//! Network: byte counters from sysctl NET_RT_IFLIST2 (64-bit, one syscall for all interfaces),
//! primary interface, router and DNS from SCDynamicStore, addresses from getifaddrs.
use crate::cf::*;
use crate::util::{Clock, rate};
use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCreate(a: CFAllocatorRef, name: CFStringRef, cb: *const c_void, ctx: *const c_void) -> CFTypeRef;
    fn SCDynamicStoreCopyValue(store: CFTypeRef, key: CFStringRef) -> CFTypeRef;
}

const DETAILS_EVERY: Duration = Duration::from_secs(10);

pub struct NetReader {
    store: Cf,
    buf: Vec<u8>,
    primary: String,
    primary_index: u32,
    kind: &'static str,
    gateway: Option<String>,
    dns: Vec<String>,
    details_at: Option<Instant>,
    prev: Option<(u64, u64)>,
    start: Option<(u64, u64)>,
    clock: Clock,
}

impl NetReader {
    pub fn new() -> Self {
        let name = cfstr("SR Stats");
        let store = Cf(unsafe { SCDynamicStoreCreate(kCFAllocatorDefault, name.0, std::ptr::null(), std::ptr::null()) });
        Self {
            store,
            buf: Vec::new(),
            primary: String::new(),
            primary_index: 0,
            kind: "",
            gateway: None,
            dns: Vec::new(),
            details_at: None,
            prev: None,
            start: None,
            clock: Clock::new(),
        }
    }

    fn store_value(&self, key: &str) -> Option<Cf> {
        if self.store.0.is_null() {
            return None;
        }
        let k = cfstr(key);
        let v = unsafe { SCDynamicStoreCopyValue(self.store.0, k.0) };
        (!v.is_null()).then(|| Cf(v))
    }

    fn refresh_route(&mut self) {
        let g = self.store_value("State:/Network/Global/IPv4");
        let (iface, router) = match &g {
            Some(d) => unsafe {
                (to_string(dict_get(d.0, "PrimaryInterface")), to_string(dict_get(d.0, "Router")))
            },
            None => (None, None),
        };
        self.primary = iface.unwrap_or_default();
        self.gateway = router;
        self.primary_index = if self.primary.is_empty() {
            0
        } else {
            std::ffi::CString::new(self.primary.as_str()).map_or(0, |c| unsafe { libc::if_nametoindex(c.as_ptr()) })
        };
        let wifi = !self.primary.is_empty()
            && self.store_value(&format!("State:/Network/Interface/{}/AirPort", self.primary)).is_some();
        self.kind = if wifi { "Wi-Fi" } else { kind_of(&self.primary) };
        self.dns.clear();
        if let Some(d) = self.store_value("State:/Network/Global/DNS") {
            let arr = unsafe { dict_get(d.0, "ServerAddresses") };
            if !arr.is_null() && unsafe { CFGetTypeID(arr) == CFArrayGetTypeID() } {
                for i in 0..unsafe { CFArrayGetCount(arr) } {
                    if let Some(s) = unsafe { to_string(CFArrayGetValueAtIndex(arr, i)) } {
                        self.dns.push(s);
                    }
                }
            }
        }
    }

    /// (rx, tx) bytes of the primary interface, or of all non-loopback interfaces if there is none.
    fn counters(&mut self) -> Option<(u64, u64)> {
        let mut mib = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];
        let mut len = 0usize;
        let call = |buf: *mut c_void, len: &mut usize, mib: &mut [i32; 6]| unsafe {
            libc::sysctl(mib.as_mut_ptr(), 6, buf, len, std::ptr::null_mut(), 0)
        };
        if call(std::ptr::null_mut(), &mut len, &mut mib) != 0 {
            return None;
        }
        // Headroom so a new interface between the two calls does not fail the read.
        if self.buf.len() < len + 2048 {
            self.buf.resize(len + 2048, 0);
        }
        len = self.buf.len();
        if call(self.buf.as_mut_ptr() as *mut c_void, &mut len, &mut mib) != 0 {
            return None;
        }
        Some(sum_iflist2(&self.buf[..len], self.primary_index))
    }

    pub fn read(&mut self, out: &mut crate::Network, details: bool) {
        let now = Instant::now();
        let stale = self.details_at.is_none_or(|t| now - t >= DETAILS_EVERY);
        if stale {
            let before = self.primary_index;
            self.refresh_route();
            self.details_at = Some(now);
            if before != self.primary_index {
                // Interface changed: restart rates so the switch does not show as a spike.
                self.prev = None;
            }
        }
        let dt = self.clock.tick();
        if let Some((rx, tx)) = self.counters() {
            if let Some((prx, ptx)) = self.prev
                && dt > 0.0
            {
                out.down_bps = rate(prx, rx, dt);
                out.up_bps = rate(ptx, tx, dt);
            } else {
                out.down_bps = 0.0;
                out.up_bps = 0.0;
            }
            let (srx, stx) = *self.start.get_or_insert((rx, tx));
            out.rx_total = rx.saturating_sub(srx);
            out.tx_total = tx.saturating_sub(stx);
            self.prev = Some((rx, tx));
        }
        out.interface.clone_from(&self.primary);
        out.kind = self.kind.to_string();
        if details && (stale || out.local_ipv4.is_none()) {
            out.gateway.clone_from(&self.gateway);
            out.dns.clone_from(&self.dns);
            let (v4, v6) = addresses(&self.primary);
            out.local_ipv4 = v4;
            out.local_ipv6 = v6;
        }
    }
}

fn kind_of(iface: &str) -> &'static str {
    if iface.is_empty() {
        ""
    } else if iface.starts_with("en") {
        "Ethernet"
    } else if iface.starts_with("bridge") {
        "Thunderbolt"
    } else if iface.starts_with("utun") || iface.starts_with("ipsec") {
        "VPN"
    } else {
        "Other"
    }
}

/// Walks RTM_IFINFO2 records. `index` 0 = sum every non-loopback interface.
fn sum_iflist2(buf: &[u8], index: u32) -> (u64, u64) {
    let hdr = std::mem::size_of::<libc::if_msghdr2>();
    let (mut rx, mut tx, mut off) = (0u64, 0u64, 0usize);
    while off + 4 <= buf.len() {
        let msglen = u16::from_ne_bytes([buf[off], buf[off + 1]]) as usize;
        if msglen == 0 || off + msglen > buf.len() {
            break;
        }
        if buf[off + 3] as i32 == libc::RTM_IFINFO2 && msglen >= hdr {
            let m: libc::if_msghdr2 = unsafe { std::ptr::read_unaligned(buf[off..].as_ptr() as *const libc::if_msghdr2) };
            let loopback = m.ifm_flags & libc::IFF_LOOPBACK != 0;
            if (index == 0 && !loopback) || m.ifm_index as u32 == index {
                rx += m.ifm_data.ifi_ibytes;
                tx += m.ifm_data.ifi_obytes;
            }
        }
        off += msglen;
    }
    (rx, tx)
}

fn addresses(iface: &str) -> (Option<String>, Option<String>) {
    let (mut v4, mut v6) = (None, None);
    if iface.is_empty() {
        return (v4, v6);
    }
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return (v4, v6);
    }
    let mut p = head;
    while !p.is_null() {
        let a = unsafe { &*p };
        p = a.ifa_next;
        if a.ifa_addr.is_null() || unsafe { CStr::from_ptr(a.ifa_name) }.to_bytes() != iface.as_bytes() {
            continue;
        }
        match unsafe { (*a.ifa_addr).sa_family } as i32 {
            libc::AF_INET if v4.is_none() => {
                let sin = unsafe { &*(a.ifa_addr as *const libc::sockaddr_in) };
                v4 = Some(std::net::Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)).to_string());
            }
            libc::AF_INET6 if v6.is_none() => {
                let sin6 = unsafe { &*(a.ifa_addr as *const libc::sockaddr_in6) };
                let ip = std::net::Ipv6Addr::from(sin6.sin6_addr.s6_addr);
                // Global unicast only (2000::/3): link-local and unique-local are not useful to show.
                if ip.segments()[0] & 0xe000 == 0x2000 {
                    v6 = Some(ip.to_string());
                }
            }
            _ => {}
        }
    }
    unsafe { libc::freeifaddrs(head) };
    (v4, v6)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut r = super::NetReader::new();
        let mut n = crate::Network::default();
        r.read(&mut n, true);
        std::thread::sleep(std::time::Duration::from_millis(300));
        r.read(&mut n, true);
        println!("{n:?}");
        assert!(n.down_bps >= 0.0 && n.up_bps >= 0.0);
    }
    #[test]
    fn walks_empty_buffer() {
        assert_eq!(super::sum_iflist2(&[], 0), (0, 0));
        assert_eq!(super::sum_iflist2(&[0, 0, 5, 18], 0), (0, 0));
    }
}
