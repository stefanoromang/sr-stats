//! SR Stats: a menu-bar system monitor in Rust. `--selftest` prints one sample of every metric,
//! `--bench` times each reader; with no argument it runs the menu-bar app.
mod a11y;
mod actions;
mod app;
mod bar;
mod notify;
mod canvas;
mod chip;
mod clock;
mod extip;
mod modules;
mod popup;
mod prefs;
mod screenshots;
mod state;
mod theme;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use std::cell::RefCell;

thread_local! {
    /// UI objects. Borrowed mutably only by event handlers.
    pub static APP: RefCell<Option<app::App>> = const { RefCell::new(None) };
    /// Data and history, kept apart from APP so a view can draw (immutable borrow) while a handler holds APP.
    pub static STATE: RefCell<Option<state::State>> = const { RefCell::new(None) };
}

/// Runs `f` on the state mutably. Never call AppKit drawing inside `f`.
pub fn state_mut<R>(f: impl FnOnce(&mut state::State) -> R) -> Option<R> {
    STATE.with(|c| c.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

pub fn state<R>(f: impl FnOnce(&state::State) -> R) -> Option<R> {
    STATE.with(|c| c.try_borrow().ok().and_then(|s| s.as_ref().map(f)))
}

/// Returns freed malloc pages to the system. Startup and popup drawing leave many dirty-but-free pages
/// (fragmentation); handing them back keeps the footprint near the live heap.
pub fn trim_memory() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

/// Runs `f` on the main thread (from any thread) via the main dispatch queue.
pub fn on_main(f: impl FnOnce() + Send + 'static) {
    unsafe extern "C" {
        static _dispatch_main_q: std::ffi::c_void;
        fn dispatch_async_f(q: *const std::ffi::c_void, ctx: *mut std::ffi::c_void, work: extern "C" fn(*mut std::ffi::c_void));
    }
    extern "C" fn run(ctx: *mut std::ffi::c_void) {
        let f = unsafe { Box::from_raw(ctx as *mut Box<dyn FnOnce()>) };
        f();
    }
    let boxed: Box<Box<dyn FnOnce()>> = Box::new(Box::new(f));
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(boxed) as *mut _, run) };
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--selftest") => return selftest(),
        Some("--bench") => return bench(),
        Some("--version") => return println!("SR Stats {}", env!("CARGO_PKG_VERSION")),
        Some("--screenshots") => {
            let dir = std::env::args().nth(2).unwrap_or_else(|| "docs/screenshots".into());
            let _mtm = MainThreadMarker::new().expect("main thread");
            match screenshots::run(std::path::Path::new(&dir)) {
                Ok(()) => return println!("Screenshots written to {dir}"),
                Err(e) => {
                    eprintln!("Screenshots failed: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {}
    }
    let mtm = MainThreadMarker::new().expect("must start on the main thread");
    let ns = NSApplication::sharedApplication(mtm);
    ns.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    STATE.with(|s| *s.borrow_mut() = Some(state::State::new()));
    APP.with(|a| *a.borrow_mut() = Some(app::App::new(mtm)));
    app::with(|a| a.tick());
    if std::env::var_os("SRSTATS_STARTUP").is_some() {
        // Startup timing: from process start to the first figures drawn in the menu bar.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        unsafe { libc::proc_pidinfo(std::process::id() as i32, libc::PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut _, size) };
        let started = info.pbi_start_tvsec as f64 + info.pbi_start_tvusec as f64 / 1e6;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        eprintln!("startup: {:.0} ms to first figures", (now - started) * 1000.0);
    }
    // Test hook: SRSTATS_TEST_ALERT=1 posts one sample alert two seconds after launch.
    if std::env::var_os("SRSTATS_TEST_ALERT").is_some() {
        let b = block2::RcBlock::new(|_t: std::ptr::NonNull<objc2_foundation::NSTimer>| {
            notify::post("srstats.test", "SR Stats test alert", "Alerts reach Notification Center.");
        });
        unsafe { objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(2.0, false, &b) };
    }
    let block = block2::RcBlock::new(|_t: std::ptr::NonNull<objc2_foundation::NSTimer>| trim_memory());
    unsafe { objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(3.0, false, &block) };
    ns.run();
}

fn selftest() {
    use srstats_core::util::{bytes, speed};
    let mut s = srstats_core::Sampler::new();
    s.update_cpu();
    s.update_disk();
    s.update_network(true);
    s.update_processes(5);
    std::thread::sleep(std::time::Duration::from_millis(1000));
    s.update_cpu();
    s.update_gpu();
    s.update_memory();
    s.update_disk();
    s.update_network(true);
    s.update_battery();
    s.update_sensors();
    s.update_bluetooth();
    s.update_processes(5);
    let c = &s.cpu;
    println!("CPU      {:.1}% (user {:.1}%, system {:.1}%), {} cores {:?}", c.total * 100.0, c.user * 100.0, c.system * 100.0, c.per_core.len(), c.perf_levels);
    println!("         load {:.2} {:.2} {:.2}, uptime {} s", c.load_avg[0], c.load_avg[1], c.load_avg[2], c.uptime_secs);
    let g = &s.gpu;
    println!("GPU      ok={} {} {} cores: {:.0}% (renderer {:.0}%, tiler {:.0}%), memory {}", s.gpu_ok, g.name, g.cores, g.utilization * 100.0, g.renderer * 100.0, g.tiler * 100.0, bytes(g.memory_used));
    let m = &s.mem;
    println!("Memory   used {} (app {}, wired {}, compressed {}), cached {}, swap {} of {}, pressure {:?}", bytes(m.used), bytes(m.app), bytes(m.wired), bytes(m.compressed), bytes(m.cached), bytes(m.swap_used), bytes(m.swap_total), m.pressure);
    let d = &s.disk;
    println!("Disk     {}: {} used of {} ({} free), read {}, write {}", d.name, bytes(d.used), bytes(d.total), bytes(d.free), speed(d.read_bps), speed(d.write_bps));
    for v in &d.others {
        println!("         + {} at {}: {} free of {}", v.name, v.mount, bytes(v.free), bytes(v.total));
    }
    let n = &s.net;
    println!("Network  {} ({}) down {} up {}, v4 {:?} v6 {:?}, router {:?}, dns {:?}", n.interface, n.kind, speed(n.down_bps), speed(n.up_bps), n.local_ipv4, n.local_ipv6, n.gateway, n.dns);
    let b = &s.bat;
    println!("Battery  present={} {:.0}% charging={} plugged={} left={:?} min, cycles {}, health {:.0}%, {:+.1} W, adapter {:?} W, temp {:?}", b.present, b.level * 100.0, b.charging, b.plugged, b.minutes_left, b.cycles, b.health * 100.0, b.power_w, b.adapter_w, b.temp_c);
    let t = &s.sensors;
    println!("Sensors  cpu {:?} °C, gpu {:?} °C, battery {:?} °C, system {:?} W, fans {:?}", t.cpu_c, t.gpu_c, t.battery_c, t.system_w, t.fans.iter().map(|f| f.rpm).collect::<Vec<_>>());
    println!("BT       {:?}", s.bt.iter().map(|d| format!("{} {}%", d.name, d.battery)).collect::<Vec<_>>());
    println!("Top CPU  {:?}", s.top_cpu.iter().map(|p| format!("{} {:.0}%", p.name, p.cpu * 100.0)).collect::<Vec<_>>());
    println!("Top RAM  {:?}", s.top_mem.iter().map(|p| format!("{} {}", p.name, bytes(p.mem))).collect::<Vec<_>>());
}

fn bench() {
    let mut s = srstats_core::Sampler::new();
    let t = std::time::Instant::now();
    let mut s2 = srstats_core::Sampler::new();
    s2.update_sensors();
    println!("startup: Sampler::new {:?} (+ first SMC scan)", t.elapsed());
    s.update_cpu();
    s.update_disk();
    s.update_network(false);
    s.update_sensors();
    s.update_processes(5);
    let n = 200u32;
    let time = |name: &str, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        for _ in 0..n {
            f();
        }
        println!("{name:<16} {:>8.1} µs per read", t.elapsed().as_secs_f64() * 1e6 / n as f64);
    };
    time("cpu", &mut || s.update_cpu());
    time("memory", &mut || s.update_memory());
    time("gpu", &mut || s.update_gpu());
    time("disk", &mut || s.update_disk());
    time("network", &mut || s.update_network(false));
    time("network+details", &mut || s.update_network(true));
    time("battery", &mut || s.update_battery());
    time("sensors", &mut || s.update_sensors());
    time("bluetooth", &mut || s.update_bluetooth());
    time("processes", &mut || s.update_processes(5));
}
