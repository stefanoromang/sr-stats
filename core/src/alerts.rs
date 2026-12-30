//! Alerts, as Stats has them: a notification when a figure stays past its limit. Pure logic, no UI,
//! so every rule is tested. An alert fires once when its condition has held for `hold` samples in a row,
//! and can fire again only after the figure has come back below the limit (no repeats while it stays high).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    CpuHigh,
    MemoryHigh,
    DiskFull,
    BatteryLow,
    CpuHot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    pub kind: Kind,
    /// Limit in the figure's own unit: fraction 0..1, or °C for CpuHot.
    pub limit: f32,
    /// Consecutive samples the condition must hold before the alert fires.
    pub hold: u32,
}

/// Defaults chosen to stay quiet in normal use: CPU above 90% for a minute (at the 2 s interval),
/// memory pressure past 90% of RAM, disk 95% full, battery 10% while unplugged, CPU above 100 °C.
pub const DEFAULT_RULES: [Rule; 5] = [
    Rule { kind: Kind::CpuHigh, limit: 0.90, hold: 30 },
    Rule { kind: Kind::MemoryHigh, limit: 0.90, hold: 15 },
    Rule { kind: Kind::DiskFull, limit: 0.95, hold: 1 },
    Rule { kind: Kind::BatteryLow, limit: 0.10, hold: 2 },
    Rule { kind: Kind::CpuHot, limit: 100.0, hold: 5 },
];

/// The figures the rules read, taken from one sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub cpu: f32,
    pub memory: f32,
    pub disk: f32,
    pub battery: Option<(f32, bool)>,
    pub cpu_c: Option<f32>,
}

impl Reading {
    /// (figure, is past the limit) for `r`, or None when the figure is not available.
    fn past(&self, r: &Rule) -> Option<bool> {
        Some(match r.kind {
            Kind::CpuHigh => self.cpu > r.limit,
            Kind::MemoryHigh => self.memory > r.limit,
            Kind::DiskFull => self.disk > r.limit,
            // Low battery counts only while unplugged.
            Kind::BatteryLow => {
                let (level, plugged) = self.battery?;
                !plugged && level <= r.limit
            }
            Kind::CpuHot => self.cpu_c? > r.limit,
        })
    }
}

pub struct Alerts {
    rules: Vec<Rule>,
    /// Per rule: consecutive samples past the limit, and whether it has fired since it last cleared.
    state: Vec<(u32, bool)>,
}

impl Alerts {
    pub fn new(rules: &[Rule]) -> Self {
        Self { rules: rules.to_vec(), state: vec![(0, false); rules.len()] }
    }

    /// Feeds one sample; returns the alerts that fire on it.
    pub fn check(&mut self, r: &Reading) -> Vec<Kind> {
        let mut fired = Vec::new();
        for (rule, (count, done)) in self.rules.iter().zip(self.state.iter_mut()) {
            match r.past(rule) {
                Some(true) => {
                    *count = count.saturating_add(1);
                    if *count >= rule.hold && !*done {
                        *done = true;
                        fired.push(rule.kind);
                    }
                }
                Some(false) => *count = 0,
                // Not available this sample: no change either way.
                None => {}
            }
            if *count == 0 {
                *done = false;
            }
        }
        fired
    }
}

/// Notification title and body for an alert.
pub fn message(kind: Kind, r: &Reading) -> (&'static str, String) {
    let pct = |f: f32| format!("{:.0}%", f * 100.0);
    match kind {
        Kind::CpuHigh => ("CPU is busy", format!("CPU has been at {} for a minute. The CPU panel shows which apps.", pct(r.cpu))),
        Kind::MemoryHigh => ("Memory is nearly full", format!("{} of memory is in use. Quitting an app in Activity Monitor frees it.", pct(r.memory))),
        Kind::DiskFull => ("Disk is nearly full", format!("The startup disk is {} full.", pct(r.disk))),
        Kind::BatteryLow => ("Battery is low", format!("{} left. Plug in soon.", pct(r.battery.map_or(0.0, |b| b.0)))),
        Kind::CpuHot => ("CPU is running hot", format!("{:.0} °C. Fans are at work; heavy apps may slow down.", r.cpu_c.unwrap_or(0.0))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu(v: f32) -> Reading {
        Reading { cpu: v, ..Default::default() }
    }

    #[test]
    fn fires_once_after_hold_and_rearms_after_clearing() {
        let mut a = Alerts::new(&[Rule { kind: Kind::CpuHigh, limit: 0.9, hold: 3 }]);
        assert!(a.check(&cpu(0.95)).is_empty());
        assert!(a.check(&cpu(0.95)).is_empty());
        assert_eq!(a.check(&cpu(0.95)), vec![Kind::CpuHigh]);
        // Stays high: no repeat.
        assert!(a.check(&cpu(0.99)).is_empty());
        // Drops below, then high again: fires again after the hold.
        assert!(a.check(&cpu(0.2)).is_empty());
        assert!(a.check(&cpu(0.95)).is_empty());
        assert!(a.check(&cpu(0.95)).is_empty());
        assert_eq!(a.check(&cpu(0.95)), vec![Kind::CpuHigh]);
    }

    #[test]
    fn a_dip_resets_the_count() {
        let mut a = Alerts::new(&[Rule { kind: Kind::CpuHigh, limit: 0.9, hold: 3 }]);
        a.check(&cpu(0.95));
        a.check(&cpu(0.95));
        a.check(&cpu(0.5));
        assert!(a.check(&cpu(0.95)).is_empty());
    }

    #[test]
    fn low_battery_only_when_unplugged() {
        let mut a = Alerts::new(&[Rule { kind: Kind::BatteryLow, limit: 0.1, hold: 1 }]);
        let r = |level, plugged| Reading { battery: Some((level, plugged)), ..Default::default() };
        assert!(a.check(&r(0.05, true)).is_empty());
        assert_eq!(a.check(&r(0.05, false)), vec![Kind::BatteryLow]);
        // No battery (desktop Mac): never fires.
        let mut b = Alerts::new(&[Rule { kind: Kind::BatteryLow, limit: 0.1, hold: 1 }]);
        assert!(b.check(&Reading::default()).is_empty());
    }

    #[test]
    fn missing_sensor_neither_fires_nor_resets() {
        let mut a = Alerts::new(&[Rule { kind: Kind::CpuHot, limit: 100.0, hold: 2 }]);
        let hot = Reading { cpu_c: Some(105.0), ..Default::default() };
        a.check(&hot);
        assert!(a.check(&Reading::default()).is_empty());
        assert_eq!(a.check(&hot), vec![Kind::CpuHot]);
    }

    #[test]
    fn messages_read_well() {
        let r = Reading { cpu: 0.93, memory: 0.91, disk: 0.96, battery: Some((0.08, false)), cpu_c: Some(101.0) };
        assert_eq!(message(Kind::DiskFull, &r).1, "The startup disk is 96% full.");
        assert_eq!(message(Kind::BatteryLow, &r).1, "8% left. Plug in soon.");
    }
}
