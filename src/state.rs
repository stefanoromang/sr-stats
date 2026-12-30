//! App state shared by the menu bar and the popups. Main thread only.
use srstats_core::{Ring, Sampler};

/// Graph history: 120 samples (4 minutes at the 2 s interval). Allocated once.
pub struct History {
    pub cpu: Ring,
    pub gpu: Ring,
    pub mem: Ring,
    pub disk_r: Ring,
    pub disk_w: Ring,
    pub down: Ring,
    pub up: Ring,
    pub bat: Ring,
    pub temp: Ring,
}

const HIST: usize = 120;

impl History {
    fn new() -> Self {
        let r = || Ring::new(HIST);
        Self { cpu: r(), gpu: r(), mem: r(), disk_r: r(), disk_w: r(), down: r(), up: r(), bat: r(), temp: r() }
    }
}

pub struct State {
    pub data: Sampler,
    pub hist: History,
    /// "Updated 14:02:11" line shown in popups.
    pub updated: String,
    pub external_ip: Option<String>,
    /// Network row index just copied (shows "COPIED" until the next tick).
    pub copied: Option<usize>,
    /// (city, IANA zone, menu-bar code), in the order chosen.
    pub zones: Vec<(String, String, &'static str)>,
    /// Zone shown in the menu bar: the first that is not this Mac's own (its clock already shows that).
    pub chip_zone: usize,
    pub clock: crate::clock::Clocks,
}

impl State {
    pub fn new() -> Self {
        let mut s = Self {
            data: Sampler::new(),
            hist: History::new(),
            updated: String::new(),
            external_ip: None,
            copied: None,
            zones: Vec::new(),
            chip_zone: 0,
            clock: crate::clock::Clocks::new(&[]),
        };
        s.set_cities(&crate::prefs::cities());
        s
    }

    /// Rebuilds the world clock for these entries of `clock::CITIES`.
    pub fn set_cities(&mut self, picks: &[usize]) {
        self.zones = picks
            .iter()
            .filter_map(|&i| crate::clock::CITIES.get(i))
            .map(|&(c, z, k)| (c.to_string(), z.to_string(), k))
            .collect();
        let local = objc2_foundation::NSTimeZone::localTimeZone().name().to_string();
        self.chip_zone = self.zones.iter().position(|z| z.1 != local).unwrap_or(0);
        self.clock = crate::clock::Clocks::new(&self.zones);
    }

    pub fn clock_line(&self, i: usize) -> String {
        self.clock.time(i)
    }

    pub fn clock_date(&self, i: usize) -> String {
        self.clock.date(i)
    }

    /// Pushes the latest values into the graph history.
    pub fn record(&mut self) {
        let d = &self.data;
        self.hist.cpu.push(d.cpu.total);
        self.hist.gpu.push(d.gpu.utilization);
        self.hist.mem.push((d.mem.used as f64 / 1e9) as f32);
        self.hist.disk_r.push(d.disk.read_bps as f32);
        self.hist.disk_w.push(d.disk.write_bps as f32);
        self.hist.down.push(d.net.down_bps as f32);
        self.hist.up.push(d.net.up_bps as f32);
        self.hist.bat.push(d.bat.level);
        self.hist.temp.push(d.sensors.cpu_c.unwrap_or(0.0));
    }
}
