//! Battery from the AppleSmartBattery registry entry. One property call per value (cheaper than copying
//! the whole entry, which carries large telemetry blobs).
use crate::cf::*;

pub struct BatteryReader {
    service: io_object_t,
}

impl Drop for BatteryReader {
    fn drop(&mut self) {
        if self.service != 0 {
            unsafe { IOObjectRelease(self.service) };
        }
    }
}

impl BatteryReader {
    pub fn new() -> Self {
        let service =
            unsafe { IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching(c"AppleSmartBattery".as_ptr()) as _) };
        Self { service }
    }

    fn prop(&self, key: &str) -> Cf {
        let k = cfstr(key);
        Cf(unsafe { IORegistryEntryCreateCFProperty(self.service, k.0, kCFAllocatorDefault, 0) })
    }

    fn int(&self, key: &str) -> Option<i64> {
        unsafe { to_i64(self.prop(key).0) }
    }

    pub fn read(&mut self, out: &mut crate::Battery) {
        let (Some(cur), Some(max)) = (self.int("CurrentCapacity"), self.int("MaxCapacity")) else {
            *out = crate::Battery::default();
            return;
        };
        out.present = true;
        out.level = if max > 0 { (cur as f32 / max as f32).clamp(0.0, 1.0) } else { 0.0 };
        out.charging = unsafe { to_bool(self.prop("IsCharging").0) }.unwrap_or(false);
        out.plugged = unsafe { to_bool(self.prop("ExternalConnected").0) }.unwrap_or(false);
        // 65535 is the registry's "still estimating".
        let minutes = |k| self.int(k).filter(|&m| m > 0 && m < 65535).map(|m| m as u32);
        out.minutes_left = if out.charging { minutes("AvgTimeToFull") } else if out.plugged { None } else { minutes("TimeRemaining").or_else(|| minutes("AvgTimeToEmpty")) };
        out.cycles = self.int("CycleCount").unwrap_or(0).max(0) as u32;
        // Amperage is stored as a signed 64-bit number (negative = draining); Voltage in mV.
        let (amps, volts) = (self.int("Amperage").unwrap_or(0), self.int("Voltage").unwrap_or(0));
        out.power_w = (amps as f64 * volts as f64 / 1e6) as f32;
        let data = self.prop("BatteryData");
        let design = unsafe { to_i64(dict_get(data.0, "DesignCapacity")) }.unwrap_or(0);
        let full = unsafe { to_i64(dict_get(data.0, "NominalChargeCapacity")).or_else(|| to_i64(dict_get(data.0, "AppleRawMaxCapacity"))) };
        // Same figure as System Settings' "Maximum Capacity" (it caps at 100%).
        out.health = match full {
            Some(f) if design > 0 => (f as f32 / design as f32).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let temp = self.int("Temperature").or_else(|| self.int("VirtualTemperature"));
        out.temp_c = temp.filter(|&t| t > 0).map(|t| t as f32 / 100.0);
        let adapter = self.prop("AdapterDetails");
        out.adapter_w = if out.plugged { unsafe { to_i64(dict_get(adapter.0, "Watts")) }.filter(|&w| w > 0).map(|w| w as u32) } else { None };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut b = crate::Battery::default();
        super::BatteryReader::new().read(&mut b);
        println!("{b:?}");
        if b.present {
            assert!((0.0..=1.0).contains(&b.level) && (0.0..=1.0).contains(&b.health));
        }
    }
}
