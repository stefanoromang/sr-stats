//! Top processes: proc_listallpids + proc_pid_rusage (CPU time and physical footprint, as Activity Monitor).
//! Only called while a CPU or RAM popup is open.
use crate::Proc;
use crate::util::Clock;
use std::collections::HashMap;
use std::ffi::c_void;

#[derive(Clone, Copy)]
struct Row {
    pid: i32,
    cpu: f32,
    mem: u64,
    disk: f64,
}

pub struct ProcReader {
    pids: Vec<i32>,
    /// pid -> (cpu time in mach ticks, disk bytes read + written) at the previous read.
    prev: HashMap<i32, (u64, u64)>,
    next: HashMap<i32, (u64, u64)>,
    rows: Vec<Row>,
    /// ns per mach tick (Apple Silicon: 125/3).
    tick_ns: f64,
    clock: Clock,
}

impl ProcReader {
    pub fn new() -> Self {
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        unsafe { libc::mach_timebase_info(&mut tb) };
        let tick_ns = if tb.denom == 0 { 1.0 } else { tb.numer as f64 / tb.denom as f64 };
        Self { pids: Vec::new(), prev: HashMap::new(), next: HashMap::new(), rows: Vec::new(), tick_ns, clock: Clock::new() }
    }

    pub fn read(&mut self, n: usize, top_cpu: &mut Vec<Proc>, top_mem: &mut Vec<Proc>, top_disk: &mut Vec<Proc>) {
        // Under a second, the window is too short: work done in it (such as drawing the popup that asked)
        // would read as a large share of a core. Keep the last lists until a full second has passed.
        if !top_cpu.is_empty() && self.clock.elapsed().is_some_and(|e| e < 1.0) {
            return;
        }
        let want = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if want <= 0 {
            return;
        }
        self.pids.resize(want as usize + 64, 0);
        let got = unsafe {
            libc::proc_listallpids(self.pids.as_mut_ptr() as *mut c_void, (self.pids.len() * 4) as i32)
        };
        if got <= 0 {
            return;
        }
        let dt = self.clock.tick();
        self.rows.clear();
        self.next.clear();
        for &pid in &self.pids[..got as usize] {
            if pid <= 0 {
                continue;
            }
            let mut ru: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
            let r = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, &mut ru as *mut _ as *mut libc::rusage_info_t) };
            if r != 0 {
                continue;
            }
            let t = ru.ri_user_time + ru.ri_system_time;
            let io = ru.ri_diskio_bytesread + ru.ri_diskio_byteswritten;
            let (cpu, disk) = match self.prev.get(&pid) {
                Some(&(pt, pio)) if dt > 0.0 => (
                    if t >= pt { ((t - pt) as f64 * self.tick_ns / 1e9 / dt) as f32 } else { 0.0 },
                    crate::util::rate(pio, io, dt),
                ),
                _ => (0.0, 0.0),
            };
            self.next.insert(pid, (t, io));
            self.rows.push(Row { pid, cpu, mem: ru.ri_phys_footprint, disk });
        }
        std::mem::swap(&mut self.prev, &mut self.next);
        let n = n.min(self.rows.len());
        top_cpu.clear();
        top_mem.clear();
        top_disk.clear();
        if n == 0 {
            return;
        }
        top(&mut self.rows, n, top_cpu, |a, b| b.cpu.total_cmp(&a.cpu));
        top(&mut self.rows, n, top_mem, |a, b| b.mem.cmp(&a.mem));
        top(&mut self.rows, n, top_disk, |a, b| b.disk.total_cmp(&a.disk));
        // Only apps actually reading or writing (more than 1 KB/s) belong in the disk list.
        top_disk.retain(|p| p.disk_bps > 1e3);
    }
}

/// The `n` first rows by `cmp`, in order, into `out` (names looked up only for those).
fn top(rows: &mut [Row], n: usize, out: &mut Vec<Proc>, cmp: impl Fn(&Row, &Row) -> std::cmp::Ordering) {
    rows.select_nth_unstable_by(n - 1, &cmp);
    let head = &mut rows[..n];
    head.sort_unstable_by(&cmp);
    out.extend(head.iter().map(|r| Proc { pid: r.pid, name: name_of(r.pid), cpu: r.cpu, mem: r.mem, disk_bps: r.disk }));
}

/// Short process name; for app bundles the bundle name (as Activity Monitor shows it).
fn name_of(pid: i32) -> String {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr() as *mut c_void, path.len() as u32) };
    if n > 0 {
        let p = String::from_utf8_lossy(&path[..n as usize]);
        if let Some(i) = p.find(".app/") {
            let app = &p[..i];
            return app.rsplit('/').next().unwrap_or(app).to_string();
        }
        if let Some(last) = p.rsplit('/').next() {
            return last.to_string();
        }
    }
    let mut buf = [0u8; 64];
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
    if n > 0 { String::from_utf8_lossy(&buf[..n as usize]).into_owned() } else { format!("pid {pid}") }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_live() {
        let mut r = super::ProcReader::new();
        let (mut c, mut m, mut d) = (Vec::new(), Vec::new(), Vec::new());
        r.read(5, &mut c, &mut m, &mut d);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        r.read(5, &mut c, &mut m, &mut d);
        assert!(d.windows(2).all(|w| w[0].disk_bps >= w[1].disk_bps));
        assert_eq!(m.len(), 5);
        assert!(m.windows(2).all(|w| w[0].mem >= w[1].mem));
        assert!(c.windows(2).all(|w| w[0].cpu >= w[1].cpu));
        println!("cpu {c:?}\nmem {m:?}");
    }
}
