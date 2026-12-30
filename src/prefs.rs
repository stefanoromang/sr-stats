//! Settings in user defaults (com.stefano.srstats): which modules show, and the update interval.
use crate::modules::Module;
use crate::theme::Theme;
use objc2_foundation::{NSString, NSUserDefaults};

fn key(m: Module) -> objc2::rc::Retained<NSString> {
    NSString::from_str(&format!("module.{}", m.key()))
}

/// 1 = on, 2 = off; 0 (never set) falls back to the module's default.
pub fn enabled(m: Module) -> bool {
    match NSUserDefaults::standardUserDefaults().integerForKey(&key(m)) {
        1 => true,
        2 => false,
        _ => m.default_on(),
    }
}

pub fn set_enabled(m: Module, on: bool) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(if on { 1 } else { 2 }, &key(m));
}

pub fn interval() -> f64 {
    match NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str("interval")) {
        s @ (1 | 2 | 5) => s as f64,
        _ => 2.0,
    }
}

pub fn set_interval(secs: f64) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(secs as isize, &NSString::from_str("interval"));
}

/// World-clock cities as indexes into `clock::CITIES`, comma-separated ("0,4,10").
pub fn cities() -> Vec<usize> {
    let v = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("cities"));
    let picks: Vec<usize> = v
        .map(|s| s.to_string().split(',').filter_map(|p| p.trim().parse().ok()).filter(|&i| i < crate::clock::CITIES.len()).collect())
        .unwrap_or_default();
    if picks.is_empty() { crate::clock::DEFAULT_CITIES.to_vec() } else { picks }
}

pub fn set_cities(picks: &[usize]) {
    let s = picks.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    unsafe { NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&NSString::from_str(&s)), &NSString::from_str("cities")) };
}

/// Alerts start on: 0 (never set) or 1 = on, 2 = off.
pub fn alerts() -> bool {
    NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str("alerts")) != 2
}

pub fn set_alerts(on: bool) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(if on { 1 } else { 2 }, &NSString::from_str("alerts"));
}

/// 0 (never set) is SR colors, the app's own look.
pub fn theme() -> Theme {
    match NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str("theme")) {
        2 => Theme::Dark,
        3 => Theme::Light,
        _ => Theme::Sr,
    }
}

pub fn set_theme(t: Theme) {
    let v = match t {
        Theme::Sr => 1,
        Theme::Dark => 2,
        Theme::Light => 3,
    };
    NSUserDefaults::standardUserDefaults().setInteger_forKey(v, &NSString::from_str("theme"));
}

#[cfg(test)]
mod tests {
    #[test]
    fn cities_round_trip_and_fall_back() {
        let key = objc2_foundation::NSString::from_str("cities");
        let d = objc2_foundation::NSUserDefaults::standardUserDefaults();
        let saved = d.stringForKey(&key);
        super::set_cities(&[3, 0, 21]);
        assert_eq!(super::cities(), vec![3, 0, 21]);
        unsafe { d.setObject_forKey(Some(&objc2_foundation::NSString::from_str("99,x,")), &key) };
        assert_eq!(super::cities(), crate::clock::DEFAULT_CITIES.to_vec());
        match saved {
            Some(v) => unsafe { d.setObject_forKey(Some(&v), &key) },
            None => d.removeObjectForKey(&key),
        }
    }
}
