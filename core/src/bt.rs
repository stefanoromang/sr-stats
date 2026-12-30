//! Bluetooth device batteries from the IORegistry (no IOBluetooth framework, so no Bluetooth permission prompt).
//! Keyboards, mice and trackpads publish "BatteryPercent" on AppleDeviceManagementHIDEventService.
use crate::BtDevice;
use crate::cf::*;

pub struct BtReader {
    product: Cf,
    battery: Cf,
}

impl BtReader {
    pub fn new() -> Self {
        Self { product: cfstr("Product"), battery: cfstr("BatteryPercent") }
    }

    pub fn read(&mut self, out: &mut Vec<BtDevice>) {
        out.clear();
        let mut it: io_iterator_t = 0;
        let m = unsafe { IOServiceMatching(c"AppleDeviceManagementHIDEventService".as_ptr()) };
        if unsafe { IOServiceGetMatchingServices(kIOMainPortDefault, m as _, &mut it) } != 0 {
            return;
        }
        loop {
            let s = unsafe { IOIteratorNext(it) };
            if s == 0 {
                break;
            }
            let pct = Cf(unsafe { IORegistryEntryCreateCFProperty(s, self.battery.0, kCFAllocatorDefault, 0) });
            if let Some(p) = unsafe { to_i64(pct.0) } {
                let name = Cf(unsafe { IORegistryEntryCreateCFProperty(s, self.product.0, kCFAllocatorDefault, 0) });
                let name = unsafe { to_string(name.0) }.unwrap_or_else(|| "Bluetooth device".into());
                if !out.iter().any(|d| d.name == name) {
                    out.push(BtDevice { name, battery: p.clamp(0, 100) as u8 });
                }
            }
            unsafe { IOObjectRelease(s) };
        }
        unsafe { IOObjectRelease(it) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut v = Vec::new();
        super::BtReader::new().read(&mut v);
        println!("{v:?}");
        assert!(v.iter().all(|d| d.battery <= 100));
    }
}
