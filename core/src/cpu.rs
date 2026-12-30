//! CPU usage from Mach per-core tick counters (host_processor_info), core kinds from sysctl hw.perflevelN.
use crate::util::{sysctl, sysctl_string};
use libc::{
    CPU_STATE_IDLE, CPU_STATE_NICE, CPU_STATE_SYSTEM, CPU_STATE_USER, PROCESSOR_CPU_LOAD_INFO, host_processor_info,
    mach_host_self, mach_task_self, natural_t, processor_info_array_t, vm_deallocate,
};

pub struct CpuReader {
    prev: Vec<[u32; 4]>,
    levels: Vec<(String, Vec<usize>)>,
}

/// (logical core number, cluster type letter) for every core, from the device tree.
fn core_clusters() -> Vec<(usize, u8)> {
    use crate::cf::*;
    let mut out = Vec::new();
    let mut it: io_iterator_t = 0;
    let m = unsafe { IOServiceMatching(c"IOPlatformDevice".as_ptr()) };
    if unsafe { IOServiceGetMatchingServices(kIOMainPortDefault, m as _, &mut it) } != 0 {
        return out;
    }
    let (kid, ktype) = (cfstr("logical-cpu-id"), cfstr("cluster-type"));
    loop {
        let s = unsafe { IOIteratorNext(it) };
        if s == 0 {
            break;
        }
        let id = Cf(unsafe { IORegistryEntryCreateCFProperty(s, kid.0, kCFAllocatorDefault, 0) });
        let ty = Cf(unsafe { IORegistryEntryCreateCFProperty(s, ktype.0, kCFAllocatorDefault, 0) });
        if let (Some(id), Some(t)) = (unsafe { to_i64(id.0) }, unsafe { first_byte(ty.0) }) {
            out.push((id as usize, t));
        }
        unsafe { IOObjectRelease(s) };
    }
    unsafe { IOObjectRelease(it) };
    out
}

/// Groups cores by kind, fastest first. sysctl gives each level's name and count (perflevel0 fastest);
/// the device tree gives each core's cluster letter. Levels are matched to letters by count, so it works
/// whatever the letters are and however the cores are numbered. Falls back to consecutive numbering.
fn group_cores(levels: &[(String, usize)], clusters: &[(usize, u8)]) -> Vec<(String, Vec<usize>)> {
    let mut letters: Vec<(u8, Vec<usize>)> = Vec::new();
    for &(id, t) in clusters {
        match letters.iter_mut().find(|l| l.0 == t) {
            Some(l) => l.1.push(id),
            None => letters.push((t, vec![id])),
        }
    }
    let mut used = vec![false; letters.len()];
    let mut next = 0;
    levels
        .iter()
        .map(|(name, n)| {
            let hit = letters.iter().enumerate().find(|(i, l)| !used[*i] && l.1.len() == *n).map(|(i, _)| i);
            let cores = match hit {
                Some(i) => {
                    used[i] = true;
                    let mut c = letters[i].1.clone();
                    c.sort_unstable();
                    c
                }
                None => (next..next + n).collect(),
            };
            next += n;
            (name.clone(), cores)
        })
        .collect()
}

impl CpuReader {
    pub fn new() -> Self {
        let n: i32 = sysctl("hw.nperflevels").unwrap_or(0);
        let counts: Vec<(String, usize)> = (0..n)
            .filter_map(|i| {
                let cores: i32 = sysctl(&format!("hw.perflevel{i}.logicalcpu"))?;
                let name = sysctl_string(&format!("hw.perflevel{i}.name")).unwrap_or_else(|| format!("Level {i}"));
                Some((name, cores as usize))
            })
            .collect();
        Self { prev: Vec::new(), levels: group_cores(&counts, &core_clusters()) }
    }

    pub fn read(&mut self, out: &mut crate::Cpu) {
        let mut count: natural_t = 0;
        let mut info: processor_info_array_t = std::ptr::null_mut();
        let mut info_len = 0;
        let kr = unsafe { host_processor_info(mach_host_self(), PROCESSOR_CPU_LOAD_INFO, &mut count, &mut info, &mut info_len) };
        if kr != 0 || info.is_null() {
            return;
        }
        let n = count as usize;
        let ticks = unsafe { std::slice::from_raw_parts(info as *const u32, n * 4) };
        out.per_core.resize(n, 0.0);
        if self.prev.len() != n {
            self.prev = vec![[0; 4]; n];
        }
        let (mut tu, mut ts, mut tt) = (0u64, 0u64, 0u64);
        for c in 0..n {
            let t = &ticks[c * 4..c * 4 + 4];
            let p = self.prev[c];
            // u32 tick counters wrap; wrapping_sub keeps the delta right across a wrap.
            let d = |s: usize| t[s].wrapping_sub(p[s]) as u64;
            let (user, sys, idle, nice) = (
                d(CPU_STATE_USER as usize),
                d(CPU_STATE_SYSTEM as usize),
                d(CPU_STATE_IDLE as usize),
                d(CPU_STATE_NICE as usize),
            );
            let total = user + sys + idle + nice;
            out.per_core[c] = if total == 0 { 0.0 } else { (user + sys + nice) as f32 / total as f32 };
            tu += user + nice;
            ts += sys;
            tt += total;
            self.prev[c].copy_from_slice(t);
        }
        unsafe { vm_deallocate(mach_task_self(), info as usize, info_len as usize * std::mem::size_of::<i32>()) };
        if tt > 0 {
            out.user = tu as f32 / tt as f32;
            out.system = ts as f32 / tt as f32;
            out.total = out.user + out.system;
        }
        if out.perf_levels.is_empty() {
            out.perf_levels = self.levels.clone();
        }
        let mut la = [0f64; 3];
        if unsafe { libc::getloadavg(la.as_mut_ptr(), 3) } == 3 {
            out.load_avg = la;
        }
        if let Some(boot) = sysctl::<libc::timeval>("kern.boottime") {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            out.uptime_secs = now.saturating_sub(boot.tv_sec as u64);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut r = super::CpuReader::new();
        let mut c = crate::Cpu::default();
        r.read(&mut c);
        std::thread::sleep(std::time::Duration::from_millis(200));
        r.read(&mut c);
        assert!(!c.per_core.is_empty());
        assert!((0.0..=1.0).contains(&c.total));
        assert!(c.per_core.iter().all(|v| (0.0..=1.0).contains(v)));
        assert_eq!(c.perf_levels.iter().map(|l| l.1.len()).sum::<usize>(), c.per_core.len());
        assert!(c.uptime_secs > 0);
        println!("{:?}", c.perf_levels);
    }

    #[test]
    fn groups_by_cluster_not_by_position() {
        // M5 Max: cores 0-11 are cluster M (12 Performance), 12-17 cluster P (6 Super, the fastest).
        let levels = vec![("Super".to_string(), 6), ("Performance".to_string(), 12)];
        let clusters: Vec<(usize, u8)> = (0..18).map(|i| (i, if i < 12 { b'M' } else { b'P' })).collect();
        let g = super::group_cores(&levels, &clusters);
        assert_eq!(g[0], ("Super".to_string(), (12..18).collect()));
        assert_eq!(g[1], ("Performance".to_string(), (0..12).collect()));
        // No device-tree data: consecutive fallback.
        let g = super::group_cores(&levels, &[]);
        assert_eq!(g[0].1, (0..6).collect::<Vec<_>>());
        assert_eq!(g[1].1, (6..18).collect::<Vec<_>>());
    }
}
