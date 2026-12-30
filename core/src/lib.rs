//! SR Stats metric readers. Public macOS interfaces only (Mach, sysctl, IOKit, getifaddrs, libproc).
//! This file is the contract between the readers and the UI: keep the public types stable.
// libc marks its Mach bindings deprecated in favour of the mach2 crate; they are the same calls.
#![allow(deprecated)]

pub mod alerts;
mod battery;
mod bt;
mod cf;
mod cpu;
mod disk;
mod gpu;
mod mem;
mod net;
mod procs;
mod smc;
mod stub;
pub mod util;

#[derive(Clone, Debug, Default)]
pub struct Cpu {
    /// 0.0..=1.0 of all cores together.
    pub total: f32,
    pub user: f32,
    pub system: f32,
    /// 0.0..=1.0 per logical core, in core-number order.
    pub per_core: Vec<f32>,
    /// Core kinds, fastest first: (name, core numbers of that kind). Core numbers index `per_core`.
    /// Read from each core's cluster type, because the numbering does not follow speed order.
    pub perf_levels: Vec<(String, Vec<usize>)>,
    pub load_avg: [f64; 3],
    pub uptime_secs: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Gpu {
    pub name: String,
    pub cores: u32,
    /// 0.0..=1.0
    pub utilization: f32,
    pub renderer: f32,
    pub tiler: f32,
    pub memory_used: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pressure {
    #[default]
    Normal,
    Warning,
    Critical,
}

#[derive(Clone, Debug, Default)]
pub struct Memory {
    /// Activity Monitor's "Memory Used": app + wired + compressed.
    pub used: u64,
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
    pub cached: u64,
    pub free: u64,
    pub total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub pressure: Pressure,
}

#[derive(Clone, Debug, Default)]
pub struct Disk {
    pub name: String,
    pub total: u64,
    pub free: u64,
    pub used: u64,
    pub read_bps: f64,
    pub write_bps: f64,
    /// Other drives the user can browse (external disks, USB sticks, mounted images), boot volume excluded.
    pub others: Vec<Volume>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Volume {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Network {
    pub interface: String,
    /// "Wi-Fi", "Ethernet", "Thunderbolt", "Other" or "" when offline.
    pub kind: String,
    pub down_bps: f64,
    pub up_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
    pub local_ipv4: Option<String>,
    pub local_ipv6: Option<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Battery {
    pub present: bool,
    /// 0.0..=1.0
    pub level: f32,
    pub charging: bool,
    pub plugged: bool,
    pub minutes_left: Option<u32>,
    pub cycles: u32,
    /// Full-charge capacity / design capacity, 0.0..=1.0.
    pub health: f32,
    pub temp_c: Option<f32>,
    /// Watts flowing in (+) or out (-) of the battery.
    pub power_w: f32,
    pub adapter_w: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Fan {
    pub rpm: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Sensors {
    pub cpu_c: Option<f32>,
    pub gpu_c: Option<f32>,
    pub battery_c: Option<f32>,
    pub system_w: Option<f32>,
    pub fans: Vec<Fan>,
}

#[derive(Clone, Debug, Default)]
pub struct BtDevice {
    pub name: String,
    pub battery: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Proc {
    pub pid: i32,
    pub name: String,
    /// 1.0 = one full core.
    pub cpu: f32,
    pub mem: u64,
    /// Bytes per second read from and written to disk since the previous sample.
    pub disk_bps: f64,
}

/// Owns the readers (previous counters, cached handles) and the latest values.
pub use stub::Sampler;

/// Fixed-size history for graphs. No allocation after `new`.
#[derive(Clone, Debug)]
pub struct Ring {
    buf: Vec<f32>,
    head: usize,
    len: usize,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Self { buf: vec![0.0; cap.max(1)], head: 0, len: 0 }
    }
    pub fn push(&mut self, v: f32) {
        self.buf[self.head] = v;
        self.head = (self.head + 1) % self.buf.len();
        self.len = (self.len + 1).min(self.buf.len());
    }
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Oldest first.
    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        let cap = self.buf.len();
        let start = (self.head + cap - self.len) % cap;
        (0..self.len).map(move |i| self.buf[(start + i) % cap])
    }
    pub fn last(&self) -> f32 {
        if self.len == 0 { 0.0 } else { self.buf[(self.head + self.buf.len() - 1) % self.buf.len()] }
    }
    pub fn max(&self) -> f32 {
        self.iter().fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::Ring;
    #[test]
    fn ring_keeps_newest_in_order() {
        let mut r = Ring::new(3);
        for v in 1..=5 {
            r.push(v as f32);
        }
        assert_eq!(r.iter().collect::<Vec<_>>(), vec![3.0, 4.0, 5.0]);
        assert_eq!(r.last(), 5.0);
        assert_eq!(r.max(), 5.0);
    }
}
