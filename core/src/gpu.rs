//! GPU from the IOAccelerator registry entry's "PerformanceStatistics" (the figures Activity Monitor's GPU history uses).
use crate::cf::*;

pub struct GpuReader {
    service: io_object_t,
    key: Cf,
    name: String,
    cores: u32,
}

impl Drop for GpuReader {
    fn drop(&mut self) {
        if self.service != 0 {
            unsafe { IOObjectRelease(self.service) };
        }
    }
}

impl GpuReader {
    pub fn new() -> Self {
        let mut r = Self { service: 0, key: cfstr("PerformanceStatistics"), name: String::new(), cores: 0 };
        r.find();
        r
    }

    fn find(&mut self) {
        if self.service != 0 {
            unsafe { IOObjectRelease(self.service) };
        }
        self.service = unsafe { IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching(c"IOAccelerator".as_ptr()) as _) };
        if self.service == 0 {
            return;
        }
        let prop = |k: &str| {
            let key = cfstr(k);
            Cf(unsafe { IORegistryEntryCreateCFProperty(self.service, key.0, kCFAllocatorDefault, 0) })
        };
        self.name = unsafe { to_string(prop("model").0) }.unwrap_or_else(|| "GPU".into());
        self.cores = unsafe { to_i64(prop("gpu-core-count").0) }.unwrap_or(0).max(0) as u32;
    }

    pub fn read(&mut self, out: &mut crate::Gpu) -> bool {
        for attempt in 0..2 {
            if self.service != 0 {
                let stats = Cf(unsafe { IORegistryEntryCreateCFProperty(self.service, self.key.0, kCFAllocatorDefault, 0) });
                if !stats.0.is_null() {
                    let pct = |k| unsafe { to_i64(dict_get(stats.0, k)) }.map(|v| v.clamp(0, 100) as f32 / 100.0);
                    let Some(util) = pct("Device Utilization %") else { return false };
                    out.utilization = util;
                    out.renderer = pct("Renderer Utilization %").unwrap_or(0.0);
                    out.tiler = pct("Tiler Utilization %").unwrap_or(0.0);
                    out.memory_used = unsafe { to_i64(dict_get(stats.0, "In use system memory")) }.unwrap_or(0).max(0) as u64;
                    if out.name.is_empty() {
                        out.name.clone_from(&self.name);
                        out.cores = self.cores;
                    }
                    return true;
                }
            }
            if attempt == 0 {
                self.find();
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut g = crate::Gpu::default();
        let ok = super::GpuReader::new().read(&mut g);
        println!("{ok} {g:?}");
        if ok {
            assert!((0.0..=1.0).contains(&g.utilization));
            assert!(!g.name.is_empty());
        }
    }
}
