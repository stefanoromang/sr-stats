//! Small helpers shared by readers and the UI.
use std::ffi::{CString, c_void};
use std::time::Instant;

/// sysctl by name into a plain value. None if the name is missing or the size differs.
pub fn sysctl<T: Copy + Default>(name: &str) -> Option<T> {
    let c = CString::new(name).ok()?;
    let mut v = T::default();
    let mut len = std::mem::size_of::<T>();
    let r = unsafe { libc::sysctlbyname(c.as_ptr(), &mut v as *mut T as *mut c_void, &mut len, std::ptr::null_mut(), 0) };
    (r == 0 && len == std::mem::size_of::<T>()).then_some(v)
}

pub fn sysctl_string(name: &str) -> Option<String> {
    let c = CString::new(name).ok()?;
    let mut buf = [0u8; 128];
    let mut len = buf.len();
    let r = unsafe { libc::sysctlbyname(c.as_ptr(), buf.as_mut_ptr() as *mut c_void, &mut len, std::ptr::null_mut(), 0) };
    if r != 0 {
        return None;
    }
    let end = buf[..len].iter().position(|&b| b == 0).unwrap_or(len);
    Some(String::from_utf8_lossy(&buf[..end]).into_owned())
}

/// Bytes/s from two monotonic counters. Handles counter resets (returns 0).
pub fn rate(prev: u64, now: u64, secs: f64) -> f64 {
    if secs <= 0.0 || now < prev { 0.0 } else { (now - prev) as f64 / secs }
}

/// Seconds since the previous call; first call returns 0.
pub struct Clock(Option<Instant>);
impl Clock {
    pub const fn new() -> Self {
        Self(None)
    }
    /// Seconds since the last tick, without resetting.
    pub fn elapsed(&self) -> Option<f64> {
        self.0.map(|p| p.elapsed().as_secs_f64())
    }

    pub fn tick(&mut self) -> f64 {
        let now = Instant::now();
        let dt = self.0.map_or(0.0, |p| now.duration_since(p).as_secs_f64());
        self.0 = Some(now);
        dt
    }
}

/// "1.2 GB", "980 MB", "12 KB" (decimal units, as Finder and Activity Monitor show them).
pub fn bytes(b: u64) -> String {
    let b = b as f64;
    let (v, u) = if b >= 1e12 {
        (b / 1e12, "TB")
    } else if b >= 1e9 {
        (b / 1e9, "GB")
    } else if b >= 1e6 {
        (b / 1e6, "MB")
    } else if b >= 1e3 {
        (b / 1e3, "KB")
    } else {
        return format!("{b:.0} B");
    };
    if v >= 100.0 { format!("{v:.0} {u}") } else { format!("{v:.1} {u}") }
}

/// Network speed in bytes/s as "12.3 MB/s"; below 1 KB/s shows "0 KB/s".
pub fn speed(bps: f64) -> String {
    if bps < 1e3 { "0 KB/s".into() } else { format!("{}/s", bytes(bps as u64)) }
}

/// Compact speed for the menu bar: "12M", "340K", "1.2G".
pub fn speed_short(bps: f64) -> String {
    if bps >= 1e9 {
        format!("{:.1}G", bps / 1e9)
    } else if bps >= 1e7 {
        format!("{:.0}M", bps / 1e6)
    } else if bps >= 1e6 {
        format!("{:.1}M", bps / 1e6)
    } else if bps >= 1e3 {
        format!("{:.0}K", bps / 1e3)
    } else {
        "0K".into()
    }
}

pub fn duration(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    if d > 0 { format!("{d}d {h}h {m}m") } else if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(bytes(999), "999 B");
        assert_eq!(bytes(1_500_000), "1.5 MB");
        assert_eq!(bytes(250_000_000_000), "250 GB");
        assert_eq!(speed(10.0), "0 KB/s");
        assert_eq!(speed_short(2_500_000.0), "2.5M");
        assert_eq!(speed_short(25_000_000.0), "25M");
        assert_eq!(duration(90061), "1d 1h 1m");
        assert_eq!(rate(10, 5, 1.0), 0.0);
        assert_eq!(rate(0, 100, 2.0), 50.0);
    }
    #[test]
    fn sysctl_reads() {
        assert!(sysctl::<i32>("hw.ncpu").unwrap() > 0);
        assert!(!sysctl_string("kern.ostype").unwrap().is_empty());
        assert!(sysctl::<i32>("no.such.name").is_none());
    }
}
