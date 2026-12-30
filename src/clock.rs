//! World clock: one NSDateFormatter per zone, created once (formatters are costly to build).

/// Cities offered in the settings menu: (city, IANA zone, 3-letter code for the menu-bar chip).
pub const CITIES: [(&str, &str, &str); 24] = [
    ("Miami", "America/New_York", "MIA"),
    ("New York", "America/New_York", "NYC"),
    ("Chicago", "America/Chicago", "CHI"),
    ("Denver", "America/Denver", "DEN"),
    ("Los Angeles", "America/Los_Angeles", "LAX"),
    ("Mexico City", "America/Mexico_City", "MEX"),
    ("Bogotá", "America/Bogota", "BOG"),
    ("Caracas", "America/Caracas", "CCS"),
    ("Buenos Aires", "America/Argentina/Buenos_Aires", "BUE"),
    ("São Paulo", "America/Sao_Paulo", "SAO"),
    ("London", "Europe/London", "LON"),
    ("Madrid", "Europe/Madrid", "MAD"),
    ("Paris", "Europe/Paris", "PAR"),
    ("Rome", "Europe/Rome", "ROM"),
    ("Berlin", "Europe/Berlin", "BER"),
    ("Dubai", "Asia/Dubai", "DXB"),
    ("Mumbai", "Asia/Kolkata", "BOM"),
    ("Singapore", "Asia/Singapore", "SIN"),
    ("Hong Kong", "Asia/Hong_Kong", "HKG"),
    ("Shanghai", "Asia/Shanghai", "SHA"),
    ("Seoul", "Asia/Seoul", "SEL"),
    ("Tokyo", "Asia/Tokyo", "TYO"),
    ("Sydney", "Australia/Sydney", "SYD"),
    ("Auckland", "Pacific/Auckland", "AKL"),
];

/// The first five, as shown before any choice: Miami, Los Angeles, London, Madrid, Tokyo.
pub const DEFAULT_CITIES: [usize; 5] = [0, 4, 10, 11, 21];
use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSDateFormatter, NSString, NSTimeZone};

pub struct Clocks {
    time: Vec<Retained<NSDateFormatter>>,
    date: Vec<Retained<NSDateFormatter>>,
}

fn formatter(zone: &str, pattern: &str) -> Retained<NSDateFormatter> {
    let f = NSDateFormatter::new();
    f.setDateFormat(Some(&NSString::from_str(pattern)));
    if let Some(tz) = NSTimeZone::timeZoneWithName(&NSString::from_str(zone)) {
        f.setTimeZone(Some(&tz));
    }
    f
}

impl Clocks {
    pub fn new(zones: &[(String, String, &'static str)]) -> Self {
        Self {
            time: zones.iter().map(|(_, z, _)| formatter(z, "h:mm a")).collect(),
            date: zones.iter().map(|(_, z, _)| formatter(z, "EEE d MMM")).collect(),
        }
    }

    pub fn time(&self, i: usize) -> String {
        self.time.get(i).map_or_else(String::new, |f| f.stringFromDate(&NSDate::now()).to_string())
    }

    pub fn date(&self, i: usize) -> String {
        self.date.get(i).map_or_else(String::new, |f| f.stringFromDate(&NSDate::now()).to_string())
    }
}
