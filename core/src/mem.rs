//! Memory from host_statistics64 (HOST_VM_INFO64), swap from vm.swapusage, pressure from kern.memorystatus_vm_pressure_level.
use crate::Pressure;
use crate::util::sysctl;
use libc::{HOST_VM_INFO64, HOST_VM_INFO64_COUNT, host_statistics64, mach_host_self, vm_statistics64, xsw_usage};

pub struct MemReader {
    page: u64,
    total: u64,
}

impl MemReader {
    pub fn new() -> Self {
        let page = sysctl::<u64>("hw.pagesize").or_else(|| sysctl::<i32>("hw.pagesize").map(|p| p as u64)).unwrap_or(16384);
        Self { page, total: sysctl::<u64>("hw.memsize").unwrap_or(0) }
    }

    pub fn read(&mut self, out: &mut crate::Memory) {
        let mut vm: vm_statistics64 = unsafe { std::mem::zeroed() };
        let mut count = HOST_VM_INFO64_COUNT;
        let kr = unsafe { host_statistics64(mach_host_self(), HOST_VM_INFO64, &mut vm as *mut _ as *mut i32, &mut count) };
        if kr != 0 {
            return;
        }
        let pg = |n: u64| n * self.page;
        // Activity Monitor: App Memory = internal - purgeable; Cached Files = external + purgeable.
        let app = pg((vm.internal_page_count as u64).saturating_sub(vm.purgeable_count as u64));
        out.wired = pg(vm.wire_count as u64);
        out.compressed = pg(vm.compressor_page_count as u64);
        out.app = app;
        out.used = app + out.wired + out.compressed;
        out.cached = pg(vm.external_page_count as u64 + vm.purgeable_count as u64);
        out.free = pg((vm.free_count as u64).saturating_sub(vm.speculative_count as u64));
        out.total = self.total;
        if let Some(sw) = sysctl::<xsw_usage>("vm.swapusage") {
            out.swap_used = sw.xsu_used;
            out.swap_total = sw.xsu_total;
        }
        out.pressure = match sysctl::<i32>("kern.memorystatus_vm_pressure_level").unwrap_or(1) {
            4 => Pressure::Critical,
            2 => Pressure::Warning,
            _ => Pressure::Normal,
        };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut m = crate::Memory::default();
        super::MemReader::new().read(&mut m);
        assert!(m.total > 0 && m.used > 0 && m.used < m.total);
        assert_eq!(m.used, m.app + m.wired + m.compressed);
    }
}
