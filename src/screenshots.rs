//! `sr-stats --screenshots <dir>`: renders the menu-bar strip and every panel, in every color theme,
//! from live readings, straight to PNG (no screen capture, so nothing else on screen can appear).
use crate::chip::{CHIP_H, GAP};
use crate::modules::{ALL, Module, POPUP_W};
use crate::theme::{self, Theme};
use objc2_foundation::NSSize;
use std::path::Path;

pub fn run(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut s = crate::state::State::new();
    // About a minute of history so graphs have a shape. Processes are read at the start and again at the
    // end (their CPU and disk rates need a window of more than a second); sensors every few samples.
    s.data.update_processes(5);
    for i in 0..60 {
        let d = &mut s.data;
        d.update_cpu();
        d.update_memory();
        d.update_network(i == 59);
        d.update_gpu();
        d.update_disk();
        d.update_battery();
        if i % 10 == 0 || i == 59 {
            d.update_sensors();
        }
        s.record();
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    s.data.update_bluetooth();
    s.data.update_processes(5);
    // Sample app names instead of the ones running on this Mac.
    let names = |list: &mut Vec<srstats_core::Proc>, sample: [&str; 5]| {
        for (p, n) in list.iter_mut().zip(sample) {
            p.name = n.into();
        }
    };
    names(&mut s.data.top_cpu, ["Xcode", "Safari", "Final Cut Pro", "Music", "Mail"]);
    names(&mut s.data.top_mem, ["Xcode", "Final Cut Pro", "Safari", "Photos", "Music"]);
    names(&mut s.data.top_disk, ["Photos", "Safari", "Spotlight", "Mail", "Music"]);
    s.external_ip = Some("203.0.113.7".into());
    // Example addresses (documentation ranges) instead of this Mac's real ones.
    s.data.net.local_ipv4 = Some("192.0.2.24".into());
    s.data.net.gateway = Some("192.0.2.1".into());
    s.data.net.dns = vec!["198.51.100.53".into()];
    s.data.net.local_ipv6 = None;
    s.updated = "10:42:07 AM".into();
    let scale = 2.0;
    for t in Theme::ALL {
        theme::set_theme(t);
        let name = match t {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::Sr => "sr",
        };
        // The strip: the default chips plus Battery, as on a laptop.
        let chips: Vec<_> = ALL
            .iter()
            .filter(|m| !matches!(m, Module::Bluetooth | Module::Clock | Module::Help))
            .filter_map(|&m| m.chip(&s).map(|c| (m, c)))
            .collect();
        let widths: Vec<f64> = chips.iter().map(|(m, c)| c.width(m.widest())).collect();
        let total = widths.iter().sum::<f64>() + GAP * (chips.len().saturating_sub(1)) as f64 + 16.0;
        let h = 28.0;
        crate::canvas::render_png(&dir.join(format!("{name}-menubar.png")), NSSize::new(total, h), scale, || {
            theme::fill(theme::rect(0.0, 0.0, total, h), if t == Theme::Light { 0xe8e8ec } else { 0x1c1c1e }, 1.0);
            let t2 = objc2_foundation::NSAffineTransform::transform();
            t2.translateXBy_yBy(0.0, ((h - CHIP_H) / 2.0).round());
            objc2_app_kit::NSAffineTransformNSAppKitAdditions::concat(&*t2);
            let mut x = 8.0;
            for ((_, c), w) in chips.iter().zip(&widths) {
                c.draw(x, *w);
                x += w + GAP;
            }
        });
        for &m in ALL.iter().chain([Module::Help].iter()) {
            if m == Module::Gpu && !s.data.gpu_ok || m == Module::Battery && !s.data.bat.present {
                continue;
            }
            let h = m.height(&s);
            let file = dir.join(format!("{name}-{}.png", m.key()));
            if !crate::canvas::render_png(&file, NSSize::new(POPUP_W, h), scale, || m.draw(&s)) {
                return Err(format!("could not write {}", file.display()));
            }
        }
    }
    Ok(())
}
