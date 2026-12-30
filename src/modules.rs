//! The modules: what each shows in the menu bar and in its popup. Pure drawing over `State`; no AppKit objects kept.
use crate::chip::Chip;
use crate::state::State;
use crate::theme::*;
use srstats_core::util::{bytes, duration, speed, speed_short};
use srstats_core::{Pressure, Proc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Module {
    Cpu,
    Gpu,
    Memory,
    Disk,
    Network,
    Battery,
    Sensors,
    Bluetooth,
    Clock,
    /// How to use: opened from the footer or the settings menu; never a menu-bar item.
    Help,
}

pub const ALL: [Module; 9] = [
    Module::Cpu,
    Module::Gpu,
    Module::Memory,
    Module::Disk,
    Module::Network,
    Module::Battery,
    Module::Sensors,
    Module::Bluetooth,
    Module::Clock,
];

pub const POPUP_W: f64 = 300.0;
const PAD: f64 = 16.0;
const INNER: f64 = POPUP_W - 2.0 * PAD;
/// Layout steps, shared by `draw` and `height`.
const HEAD: f64 = PAD + 36.0;
const HERO: f64 = 64.0;
const GRAPH: f64 = 92.0;
const ROW: f64 = 22.0;
const CORE_ROW: f64 = 46.0;

impl Module {
    pub fn title(self) -> &'static str {
        match self {
            Module::Cpu => "CPU",
            Module::Gpu => "GPU",
            Module::Memory => "Memory",
            Module::Disk => "Disk",
            Module::Network => "Network",
            Module::Battery => "Battery",
            Module::Sensors => "Sensors",
            Module::Bluetooth => "Bluetooth",
            Module::Clock => "Clock",
            Module::Help => "How to use",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Module::Cpu => "cpu",
            Module::Gpu => "gpu",
            Module::Memory => "ram",
            Module::Disk => "disk",
            Module::Network => "net",
            Module::Battery => "bat",
            Module::Sensors => "sensors",
            Module::Bluetooth => "bt",
            Module::Clock => "clock",
            Module::Help => "help",
        }
    }

    /// The widest value the chip normally shows; sets its fixed width.
    pub fn widest(self) -> &'static str {
        match self {
            Module::Memory => "888.8G",
            Module::Network => "↓ 888M",
            Module::Sensors => "188°",
            Module::Clock => "12:88 PM",
            _ => "100%",
        }
    }

    /// Shown on first launch. Battery is off because macOS already shows it; Bluetooth and Clock are opt-in, as in Stats.
    pub fn default_on(self) -> bool {
        !matches!(self, Module::Battery | Module::Bluetooth | Module::Clock | Module::Help)
    }

    /// The menu-bar chip. None hides the item (e.g. no battery on a desktop Mac).
    pub fn chip(self, s: &State) -> Option<Chip> {
        let d = &s.data;
        let l = |label, v: String| Some(Chip::Labeled(label, v));
        match self {
            Module::Cpu => l("CPU", pct(d.cpu.total)),
            Module::Gpu => d.gpu_ok.then(|| Chip::Labeled("GPU", pct(d.gpu.utilization))),
            Module::Memory => l("RAM", gb(d.mem.used)),
            Module::Disk => l("SSD", pct(frac(d.disk.used, d.disk.total))),
            Module::Network => Some(Chip::Pair(
                format!("↓ {}", speed_short(d.net.down_bps)),
                format!("↑ {}", speed_short(d.net.up_bps)),
            )),
            Module::Battery => d.bat.present.then(|| Chip::Labeled("BAT", pct(d.bat.level))),
            Module::Sensors => l("CPU °C", d.sensors.cpu_c.map_or("--".into(), |t| format!("{t:.0}°"))),
            Module::Bluetooth => l("BT", d.bt.iter().map(|b| b.battery).min().map_or("--".into(), |b| format!("{b}%"))),
            Module::Clock => s.zones.get(s.chip_zone).map(|z| Chip::Labeled(z.2, s.clock_line(s.chip_zone))),
            Module::Help => None,
        }
    }

    /// Popup height for the current data. Mirrors the layout in `draw` (same constants, same order).
    pub fn height(self, s: &State) -> f64 {
        let d = &s.data;
        let top = HEAD + HERO + GRAPH;
        let body = match self {
            Module::Cpu => top + d.cpu.perf_levels.len() as f64 * CORE_ROW + 3.0 * ROW + 6.0 + procs_h(5),
            Module::Gpu => top + 4.0 * ROW + 8.0,
            Module::Memory => top + 6.0 * ROW + 6.0 + procs_h(5),
            Module::Disk => {
                let others = d.disk.others.len();
                let drives = if others > 0 { 26.0 + others as f64 * 34.0 } else { 0.0 };
                let apps = if d.top_disk.is_empty() { 0.0 } else { procs_h(d.top_disk.len().min(5)) + 6.0 };
                top + 24.0 + 3.0 * ROW + 8.0 + drives + apps
            }
            Module::Network => top + 8.0 * ROW + 20.0,
            Module::Battery => top + 7.0 * ROW + 8.0,
            Module::Sensors => top + (3 + d.sensors.fans.len()) as f64 * ROW + 8.0,
            Module::Bluetooth => HEAD + d.bt.len().max(1) as f64 * 40.0 + 8.0,
            Module::Clock => HEAD + s.zones.len() as f64 * 52.0 + 8.0,
            Module::Help => HEAD + help_lines().len() as f64 * HELP_LINE + 12.0,
        };
        body + FOOTER_H
    }

    pub fn draw(self, s: &State) {
        let d = &s.data;
        let h = self.height(s);
        fill_round(rect(0.0, 0.0, POPUP_W, h), 12.0, BG, 0.96);
        brackets(rect(4.0, 4.0, POPUP_W - 8.0, h - 8.0), 12.0, FRAME, 0.9);
        let mut y = PAD;
        say(y, 20.0, format!("{} panel", self.title()));
        text(&self.title().to_uppercase(), PAD, y, Face::Display, 13.0, TITLE);
        text_r(&s.updated, POPUP_W - PAD, y + 2.0, Face::Mono, 9.0, LABEL);
        y += 26.0;
        line(PAD, y, POPUP_W - PAD, y, FRAME, 0.35, 1.0);
        y += 10.0;
        match self {
            Module::Cpu => {
                y = hero(y, &pct(d.cpu.total), "OF ALL CORES", &format!("{} cores", d.cpu.per_core.len()));
                y = graph_at(y, s.hist.cpu.iter(), s.hist.cpu.capacity(), 1.0);
                for (name, cores) in &d.cpu.perf_levels {
                    let n = cores.len();
                    let load = |c: &usize| d.cpu.per_core.get(*c).copied().unwrap_or(0.0);
                    let busy = cores.iter().filter(|c| load(c) > 0.05).count();
                    say(y, CORE_ROW, format!("{name} cores: {n}, {busy} busy"));
                    text(&format!("{} · {n}", name.to_uppercase()), PAD, y, Face::Mono, 9.0, LABEL);
                    text_r(&format!("{busy} busy"), POPUP_W - PAD, y, Face::Mono, 9.0, FIGURE);
                    let w = (INNER - (n as f64 - 1.0) * 2.0) / n.max(1) as f64;
                    for (i, c) in cores.iter().enumerate() {
                        let x = PAD + i as f64 * (w + 2.0);
                        fill(rect(x, y + 16.0, w, 22.0), FRAME, 0.14);
                        let bh = 22.0 * load(c).clamp(0.0, 1.0) as f64;
                        fill(rect(x, y + 38.0 - bh, w, bh), FIGURE, 0.95);
                    }
                    y += CORE_ROW;
                }
                y = row(y, "User / System", &format!("{} / {}", pct(d.cpu.user), pct(d.cpu.system)));
                let la = d.cpu.load_avg;
                y = row(y, "Load 1 · 5 · 15", &format!("{:.2} · {:.2} · {:.2}", la[0], la[1], la[2]));
                y = row(y, "Uptime", &duration(d.cpu.uptime_secs));
                procs(y + 6.0, "TOP CPU · 100% = ONE CORE", &d.top_cpu, |p| format!("{:.0}%", p.cpu * 100.0));
            }
            Module::Gpu => {
                y = hero(y, &pct(d.gpu.utilization), "IN USE", &format!("{} · {} cores", d.gpu.name, d.gpu.cores));
                y = graph_at(y, s.hist.gpu.iter(), s.hist.gpu.capacity(), 1.0);
                y = row(y, "Renderer", &pct(d.gpu.renderer));
                y = row(y, "Tiler", &pct(d.gpu.tiler));
                y = row(y, "Memory in use", &bytes(d.gpu.memory_used));
                row(y, "Temperature", &temp(d.sensors.gpu_c));
            }
            Module::Memory => {
                let p = match d.mem.pressure {
                    Pressure::Normal => "Normal",
                    Pressure::Warning => "Warning",
                    Pressure::Critical => "Critical",
                };
                y = hero(y, &bytes(d.mem.used), "IN USE", &format!("Pressure {p}"));
                y = graph_at(y, s.hist.mem.iter(), s.hist.mem.capacity(), (d.mem.total as f64 / 1e9) as f32);
                y = row(y, "App", &bytes(d.mem.app));
                y = row(y, "Wired", &bytes(d.mem.wired));
                y = row(y, "Compressed", &bytes(d.mem.compressed));
                y = row(y, "Cached files", &bytes(d.mem.cached));
                y = row(y, "Swap used", &bytes(d.mem.swap_used));
                y = row(y, "Pressure", p);
                procs(y + 6.0, "TOP MEMORY", &d.top_mem, |p| bytes(p.mem));
            }
            Module::Disk => {
                let f = frac(d.disk.used, d.disk.total);
                y = hero(y, &bytes(d.disk.used), "USED", &format!("{} full", pct(f)));
                bar(rect(PAD, y, INNER, 6.0), f, FIGURE);
                y += 24.0;
                let cap = s.hist.disk_r.capacity();
                let max = s.hist.disk_r.max().max(s.hist.disk_w.max()).max(1.0);
                graph(rect(PAD, y, INNER, 76.0), s.hist.disk_r.iter(), cap, max, FIGURE);
                graph_overlay(rect(PAD, y, INNER, 76.0), s.hist.disk_w.iter(), cap, max, FRAME);
                y += 92.0;
                y = row(y, &format!("Total · {}", d.disk.name), &bytes(d.disk.total));
                y = row(y, "Read", &speed(d.disk.read_bps));
                y = row(y, "Write", &speed(d.disk.write_bps));
                if !d.disk.others.is_empty() {
                    y += 8.0;
                    text("OTHER DRIVES", PAD, y, Face::Mono, 9.0, LABEL);
                    y += 18.0;
                    for v in &d.disk.others {
                        let used = v.total.saturating_sub(v.free);
                        y = row(y, &v.name, &format!("{} of {}", bytes(used), bytes(v.total)));
                        bar(rect(PAD, y - 2.0, INNER, 3.0), frac(used, v.total), FIGURE);
                        y += 12.0;
                    }
                }
                if !d.top_disk.is_empty() {
                    procs(y + 6.0, "APPS USING THE DISK", &d.top_disk, |p| speed(p.disk_bps));
                }
            }
            Module::Network => {
                let n = &d.net;
                y = hero(y, &speed(n.down_bps), "DOWNLOAD", &format!("↑ {}", speed(n.up_bps)));
                let cap = s.hist.down.capacity();
                let max = s.hist.down.max().max(s.hist.up.max()).max(1.0);
                graph(rect(PAD, y, INNER, 76.0), s.hist.down.iter(), cap, max, FIGURE);
                graph_overlay(rect(PAD, y, INNER, 76.0), s.hist.up.iter(), cap, max, FRAME);
                y += 92.0;
                let kind = if n.kind.is_empty() { "Offline".to_string() } else { format!("{} · {}", n.kind, n.interface) };
                y = row(y, "Interface", &kind);
                y = row_copy(y, "Local IP", n.local_ipv4.as_deref(), s, 0);
                y = row_copy(y, "IPv6", n.local_ipv6.as_deref(), s, 1);
                y = row_copy(y, "Router", n.gateway.as_deref(), s, 2);
                let dns = n.dns.first().map(|f| if n.dns.len() > 1 { format!("{f} +{}", n.dns.len() - 1) } else { f.clone() });
                y = row_copy(y, "DNS", dns.as_deref(), s, 3);
                y = row_copy(y, "External IP", s.external_ip.as_deref().or(Some("Checking…")), s, 4);
                y = row(y, "Received", &bytes(n.rx_total));
                row(y, "Sent", &bytes(n.tx_total));
                text("External IP comes from an outside lookup (api.ipify.org).", PAD, y + 22.0, Face::Text, 9.0, LABEL);
            }
            Module::Battery => {
                let b = &d.bat;
                // "Charging" from the battery while it actually drains means the Mac needs more than the adapter gives.
                let state = match (b.plugged, b.charging, b.power_w < -0.5) {
                    (true, _, true) => "Plugged in, draining",
                    (true, true, false) => "Charging",
                    (true, false, false) => "On power, not charging",
                    (false, ..) => "On battery",
                };
                y = hero(y, &pct(b.level), "CHARGE", state);
                y = graph_at(y, s.hist.bat.iter(), s.hist.bat.capacity(), 1.0);
                let left = b.minutes_left.map_or("Calculating…".into(), |m| format!("{}h {:02}m", m / 60, m % 60));
                y = row(y, if b.charging { "Time to full" } else { "Time left" }, if b.plugged && !b.charging { "—" } else { &left });
                let flow = if b.power_w.abs() < 0.05 {
                    "0 W".to_string()
                } else if b.power_w > 0.0 {
                    format!("{:.1} W in", b.power_w)
                } else {
                    format!("{:.1} W out", -b.power_w)
                };
                y = row(y, "Battery power", &flow);
                y = row(y, "Adapter", &b.adapter_w.map_or("—".into(), |w| format!("{w} W")));
                y = row(y, "Health", &pct(b.health));
                y = row(y, "Cycles", &b.cycles.to_string());
                y = row(y, "Temperature", &temp(b.temp_c.or(d.sensors.battery_c)));
                row(y, "System power", &d.sensors.system_w.map_or("—".into(), |w| format!("{w:.1} W")));
            }
            Module::Sensors => {
                let t = &d.sensors;
                y = hero(y, &temp(t.cpu_c), "CPU", &format!("GPU {}", temp(t.gpu_c)));
                y = graph_at(y, s.hist.temp.iter(), s.hist.temp.capacity(), 110.0);
                y = row(y, "CPU", &temp(t.cpu_c));
                y = row(y, "GPU", &temp(t.gpu_c));
                y = row(y, "System power", &t.system_w.map_or("—".into(), |w| format!("{w:.1} W")));
                for (i, f) in t.fans.iter().enumerate() {
                    y = row(y, &format!("Fan {}", i + 1), &format!("{:.0} rpm", f.rpm));
                }
            }
            Module::Bluetooth => {
                if d.bt.is_empty() {
                    text("No connected device reports a battery.", PAD, y + 8.0, Face::Text, 12.0, TEXT);
                }
                for b in &d.bt {
                    text(&b.name, PAD, y, Face::Text, 12.0, TEXT);
                    text_r(&format!("{}%", b.battery), POPUP_W - PAD, y, Face::Display, 12.0, FIGURE);
                    bar(rect(PAD, y + 20.0, INNER, 4.0), b.battery as f32 / 100.0, FIGURE);
                    y += 40.0;
                }
            }
            Module::Help => {
                for (line, kind) in help_lines() {
                    match kind {
                        Line::Step(n) => {
                            text(&format!("{n}"), PAD, y, Face::Display, 11.0, FIGURE);
                            text(&line, PAD + 18.0, y, Face::Text, 11.5, TEXT);
                        }
                        Line::More => text(&line, PAD + 18.0, y, Face::Text, 11.5, TEXT),
                        Line::Gap => {}
                        Line::Notice => text(&line, PAD, y, Face::Mono, 8.5, LABEL),
                    }
                    y += HELP_LINE;
                }
            }
            Module::Clock => {
                for (i, (city, _, _)) in s.zones.iter().enumerate() {
                    text(&city.to_uppercase(), PAD, y, Face::Mono, 9.0, LABEL);
                    text(&s.clock_line(i), PAD, y + 14.0, Face::Display, 20.0, FIGURE);
                    text_r(&s.clock_date(i), POPUP_W - PAD, y + 20.0, Face::Text, 11.0, TEXT);
                    y += 52.0;
                }
            }
        }
        footer(h);
    }
}

pub const FOOTER_H: f64 = 40.0;
/// Footer buttons: (label, x, width). Hit-tested by the popup view.
pub const FOOTER: [(&str, f64, f64); 4] =
    [("Activity Monitor", PAD, 110.0), ("Settings", 132.0, 62.0), ("Help", 200.0, 40.0), ("Quit", 246.0, 38.0)];

const HELP_LINE: f64 = 17.0;
const HELP: [&str; 7] = [
    "Each menu-bar item shows one live figure: CPU, GPU, memory, disk, network and temperature.",
    "Click an item for its panel: the figures now, a 4-minute graph and details. Click again, press Escape or click elsewhere to close it.",
    "Right-click any item, or press Settings, to choose which items show (Battery, Bluetooth and Clock start hidden), how often figures update, the Clock cities, and the colors: Dark, Light or SR colors.",
    "The CPU and Memory panels list the five busiest apps. Activity Monitor, in the footer, is where you quit them.",
    "In the Network panel, click an address to copy it. The external IP is the only value fetched from the internet, and only while that panel is open.",
    "With Alerts on, macOS notifies you when CPU stays above 90% for a minute, memory passes 90%, the disk is 95% full, the battery is down to 10% unplugged, or the CPU passes 100 °C.",
    "SR Stats opens at login. Quit it from the footer or the settings menu.",
];

enum Line {
    Step(usize),
    More,
    Gap,
    Notice,
}

/// The How to use text, word-wrapped to the popup width.
fn help_lines() -> Vec<(String, Line)> {
    let mut out = Vec::new();
    for (i, step) in HELP.iter().enumerate() {
        for (j, l) in wrap(step, INNER - 18.0, Face::Text, 11.5).into_iter().enumerate() {
            out.push((l, if j == 0 { Line::Step(i + 1) } else { Line::More }));
        }
        out.push((String::new(), Line::Gap));
    }
    out.push(("© 2026 Stefano Roman Gunness · MIT License".into(), Line::Notice));
    out
}

/// Greedy word wrap by rendered width.
pub fn wrap(s: &str, max: f64, face: Face, size: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if !cur.is_empty() && text_width(&next, face, size) > max {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        } else {
            cur = next;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn footer(h: f64) {
    let y = h - FOOTER_H + 6.0;
    for (label, _, _) in FOOTER {
        say(y, 22.0, format!("{label} button"));
    }
    line(PAD, y - 6.0, POPUP_W - PAD, y - 6.0, FRAME, 0.35, 1.0);
    for (label, x, w) in FOOTER {
        brackets(rect(x, y + 2.0, w, 22.0), 5.0, FRAME, 0.8);
        let tw = text_width(label, Face::Mono, 9.5);
        text(label, x + (w - tw) / 2.0, y + 6.0, Face::Mono, 9.5, TEXT);
    }
}

/// Which Network copy row (0 Local IP … 4 External IP) a click at `y` hits. Mirrors the Network layout.
pub fn copy_row_at(y: f64) -> Option<usize> {
    let first = HEAD + HERO + GRAPH + ROW;
    let i = ((y - first) / ROW).floor();
    (y >= first && i < 5.0).then_some(i as usize)
}

thread_local! {
    /// Lines VoiceOver reads for the panel being drawn: (top y, height, text). Filled by the helpers below.
    static SPOKEN: std::cell::RefCell<Vec<(f64, f64, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn say(y: f64, h: f64, line: String) {
    SPOKEN.with(|v| v.borrow_mut().push((y, h, line)));
}

/// Draws the panel and returns what VoiceOver should read, line by line.
pub fn draw_with_speech(m: Module, s: &State) -> Vec<(f64, f64, String)> {
    SPOKEN.with(|v| v.borrow_mut().clear());
    m.draw(s);
    SPOKEN.with(|v| std::mem::take(&mut *v.borrow_mut()))
}

fn hero(y: f64, big: &str, label: &str, sub: &str) -> f64 {
    say(y, 56.0, format!("{big} {}, {sub}", label.to_lowercase()));
    text(big, PAD, y, Face::Display, 30.0, FIGURE);
    text(label, PAD, y + 40.0, Face::Mono, 9.0, LABEL);
    text_r(sub, POPUP_W - PAD, y + 40.0, Face::Text, 11.0, TEXT);
    y + 64.0
}

fn graph_at(y: f64, vals: impl Iterator<Item = f32>, cap: usize, max: f32) -> f64 {
    graph(rect(PAD, y, INNER, 76.0), vals, cap, max, FIGURE);
    y + 92.0
}

/// Second series over an existing graph (no background, no frame).
fn graph_overlay(r: objc2_foundation::NSRect, vals: impl Iterator<Item = f32>, cap: usize, max: f32, color: u32) {
    let step = r.size.width / (cap.max(2) - 1) as f64;
    let bottom = r.origin.y + r.size.height;
    let vals: Vec<f32> = vals.collect();
    let start = cap.saturating_sub(vals.len());
    let mut prev: Option<(f64, f64)> = None;
    for (i, v) in vals.iter().enumerate() {
        let x = r.origin.x + (start + i) as f64 * step;
        let yy = bottom - (r.size.height - 2.0) * (*v / max).clamp(0.0, 1.0) as f64 - 1.0;
        if let Some((px, py)) = prev {
            line(px, py, x, yy, color, 0.9, 1.25);
        }
        prev = Some((x, yy));
    }
}

fn row(y: f64, label: &str, value: &str) -> f64 {
    say(y, ROW, format!("{label}: {value}"));
    text(label, PAD, y, Face::Text, 12.0, TEXT);
    text_r(value, POPUP_W - PAD, y, Face::TextBold, 12.0, FIGURE);
    y + 22.0
}

/// Row with a copy mark; the mark turns into "Copied" right after a click.
fn row_copy(y: f64, label: &str, value: Option<&str>, s: &State, idx: usize) -> f64 {
    let v = value.unwrap_or("—");
    say(y, ROW, if value.is_some() { format!("{label}: {v}. Click to copy") } else { format!("{label}: none") });
    text(label, PAD, y, Face::Text, 12.0, TEXT);
    let copied = s.copied == Some(idx);
    let mark = if copied { "COPIED" } else { "COPY" };
    let mw = text_width(mark, Face::Mono, 8.0);
    if value.is_some() {
        text(mark, POPUP_W - PAD - mw, y + 3.0, Face::Mono, 8.0, if copied { FIGURE } else { LABEL });
    }
    text_r(v, POPUP_W - PAD - mw - 8.0, y, Face::TextBold, 12.0, FIGURE);
    y + 22.0
}

fn procs_h(n: usize) -> f64 {
    20.0 + n as f64 * 20.0 + 18.0
}

fn procs(y: f64, title: &str, list: &[Proc], value: impl Fn(&Proc) -> String) -> f64 {
    text(title, PAD, y, Face::Mono, 9.0, LABEL);
    let mut y = y + 20.0;
    for p in list.iter().take(5) {
        say(y, 20.0, format!("{}: {}", p.name, value(p)));
        let mut name = p.name.clone();
        while text_width(&name, Face::Text, 11.5) > INNER - 80.0 && name.len() > 4 {
            name.pop();
            name.pop();
            name.push('…');
        }
        text(&name, PAD, y, Face::Text, 11.5, TEXT);
        text_r(&value(p), POPUP_W - PAD, y, Face::TextBold, 11.5, FIGURE);
        y += 20.0;
    }
    y + 18.0
}

pub fn pct(f: f32) -> String {
    format!("{:.0}%", (f * 100.0).clamp(0.0, 100.0))
}

fn gb(b: u64) -> String {
    format!("{:.1}G", b as f64 / 1e9)
}

fn frac(a: u64, b: u64) -> f32 {
    if b == 0 { 0.0 } else { a as f32 / b as f32 }
}

fn temp(t: Option<f32>) -> String {
    t.map_or("—".into(), |t| format!("{t:.0} °C"))
}
