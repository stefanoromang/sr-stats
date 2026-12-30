//! Boot-volume space via CFURL resource keys (the figure Finder shows, purgeable space counted as free),
//! read/write rates from IOBlockStorageDriver "Statistics" (all disks, as Activity Monitor sums them).
use crate::cf::*;
use crate::util::{Clock, rate};
use std::time::{Duration, Instant};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFURLVolumeTotalCapacityKey: CFStringRef;
    static kCFURLVolumeAvailableCapacityForImportantUsageKey: CFStringRef;
    static kCFURLVolumeLocalizedNameKey: CFStringRef;
    fn CFURLCreateWithFileSystemPath(a: CFAllocatorRef, path: CFStringRef, style: CFIndex, dir: u8) -> CFTypeRef;
    fn CFURLCopyResourcePropertyForKey(url: CFTypeRef, key: CFStringRef, out: *mut CFTypeRef, err: *mut CFTypeRef) -> u8;
}

const SPACE_EVERY: Duration = Duration::from_secs(30);
const DRIVERS_EVERY: Duration = Duration::from_secs(60);

pub struct DiskReader {
    space_at: Option<Instant>,
    drivers: Vec<io_object_t>,
    drivers_at: Option<Instant>,
    prev: (u64, u64),
    clock: Clock,
}

impl Drop for DiskReader {
    fn drop(&mut self) {
        self.release_drivers();
    }
}

impl DiskReader {
    pub fn new() -> Self {
        Self { space_at: None, drivers: Vec::new(), drivers_at: None, prev: (0, 0), clock: Clock::new() }
    }

    fn release_drivers(&mut self) {
        for d in self.drivers.drain(..) {
            unsafe { IOObjectRelease(d) };
        }
    }

    fn url_value(url: CFTypeRef, key: CFStringRef) -> Option<Cf> {
        let mut v: CFTypeRef = std::ptr::null();
        let ok = unsafe { CFURLCopyResourcePropertyForKey(url, key, &mut v, std::ptr::null_mut()) };
        (ok != 0 && !v.is_null()).then(|| Cf(v))
    }

    fn read_space(out: &mut crate::Disk) {
        let path = cfstr("/");
        let url = Cf(unsafe { CFURLCreateWithFileSystemPath(kCFAllocatorDefault, path.0, 0, 1) });
        if url.0.is_null() {
            return;
        }
        let num = |k| Self::url_value(url.0, k).and_then(|v| unsafe { to_i64(v.0) }).map(|n| n.max(0) as u64);
        if let (Some(total), Some(free)) =
            (num(unsafe { kCFURLVolumeTotalCapacityKey }), num(unsafe { kCFURLVolumeAvailableCapacityForImportantUsageKey }))
        {
            out.total = total;
            out.free = free.min(total);
            out.used = total - out.free;
        }
        if out.name.is_empty() {
            out.name = Self::url_value(url.0, unsafe { kCFURLVolumeLocalizedNameKey })
                .and_then(|v| unsafe { to_string(v.0) })
                .unwrap_or_else(|| "Macintosh HD".into());
        }
    }

    /// Browsable local and removable volumes other than the boot one: what Finder shows in its sidebar.
    fn read_others(out: &mut Vec<crate::Volume>) {
        out.clear();
        let n = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        if n <= 0 {
            return;
        }
        let mut buf: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; n as usize + 4];
        let size = (buf.len() * std::mem::size_of::<libc::statfs>()) as i32;
        let got = unsafe { libc::getfsstat(buf.as_mut_ptr(), size, libc::MNT_NOWAIT) };
        for fs in buf.iter().take(got.max(0) as usize) {
            let flags = fs.f_flags as i32;
            let mount = unsafe { std::ffi::CStr::from_ptr(fs.f_mntonname.as_ptr()) }.to_string_lossy().into_owned();
            // Skip the boot volume (shown already), system volumes, and anything Finder hides.
            if mount == "/" || mount.starts_with("/System/") || flags & libc::MNT_DONTBROWSE != 0 {
                continue;
            }
            let block = fs.f_bsize as u64;
            let total = fs.f_blocks * block;
            if total == 0 {
                continue;
            }
            let name = mount.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&mount).to_string();
            out.push(crate::Volume { name, mount, total, free: fs.f_bavail * block });
        }
    }

    fn refresh_drivers(&mut self) {
        self.release_drivers();
        let mut it: io_iterator_t = 0;
        let m = unsafe { IOServiceMatching(c"IOBlockStorageDriver".as_ptr()) };
        if unsafe { IOServiceGetMatchingServices(kIOMainPortDefault, m as CFDictionaryRef, &mut it) } != 0 {
            return;
        }
        loop {
            let s = unsafe { IOIteratorNext(it) };
            if s == 0 {
                break;
            }
            self.drivers.push(s);
        }
        unsafe { IOObjectRelease(it) };
    }

    fn io_totals(&self) -> (u64, u64) {
        let key = cfstr("Statistics");
        let (mut r, mut w) = (0u64, 0u64);
        for &d in &self.drivers {
            let stats = Cf(unsafe { IORegistryEntryCreateCFProperty(d, key.0, kCFAllocatorDefault, 0) });
            if stats.0.is_null() {
                continue;
            }
            unsafe {
                r += to_i64(dict_get(stats.0, "Bytes (Read)")).unwrap_or(0).max(0) as u64;
                w += to_i64(dict_get(stats.0, "Bytes (Write)")).unwrap_or(0).max(0) as u64;
            }
        }
        (r, w)
    }

    pub fn read(&mut self, out: &mut crate::Disk) {
        let now = Instant::now();
        if self.space_at.is_none_or(|t| now - t >= SPACE_EVERY) {
            Self::read_space(out);
            Self::read_others(&mut out.others);
            self.space_at = Some(now);
        }
        if self.drivers_at.is_none_or(|t| now - t >= DRIVERS_EVERY) {
            self.refresh_drivers();
            self.drivers_at = Some(now);
        }
        let dt = self.clock.tick();
        let (r, w) = self.io_totals();
        if dt > 0.0 {
            out.read_bps = rate(self.prev.0, r, dt);
            out.write_bps = rate(self.prev.1, w, dt);
        }
        self.prev = (r, w);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut d = crate::Disk::default();
        let mut r = super::DiskReader::new();
        r.read(&mut d);
        r.read(&mut d);
        assert!(d.total > 0 && d.used > 0 && d.used <= d.total, "{d:?}");
        assert!(!d.name.is_empty());
    }
}
