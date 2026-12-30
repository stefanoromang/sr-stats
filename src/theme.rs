//! Color themes, fonts and drawing helpers (JARVIS look: corner brackets, thin rules).
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSBezierPath, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSStringDrawing};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use std::cell::Cell;

/// Color roles. Drawing code passes a role; `rgb` turns it into the current theme's color.
/// Real colors are at most 0xffffff, so the ROLE bit tells the two apart.
const ROLE: u32 = 0x8000_0000;
/// Popup and chip plate.
pub const BG: u32 = ROLE;
/// Graph background.
pub const CARD: u32 = ROLE | 1;
/// Body text.
pub const TEXT: u32 = ROLE | 2;
/// Frames, rules, tracks and the second graph line.
pub const FRAME: u32 = ROLE | 3;
/// Small labels.
pub const LABEL: u32 = ROLE | 4;
/// Figures, the lead graph line and bars.
pub const FIGURE: u32 = ROLE | 5;
/// Popup titles.
pub const TITLE: u32 = ROLE | 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Dark,
    Light,
    /// The SR colors: neon red and neon yellow on black.
    Sr,
}

impl Theme {
    /// Menu order, as he listed them.
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::Sr];

    pub fn title(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
            Theme::Sr => "SR colors",
        }
    }

    /// [BG, CARD, TEXT, FRAME, LABEL, FIGURE, TITLE]. Dark and Light use the design standard's neutrals and
    /// one blue; every text color passes 4.5:1 on BG and on CARD, every frame 3:1 (tested below).
    fn colors(self) -> [u32; 7] {
        match self {
            Theme::Dark => [0x121217, 0x1b1b21, 0xf0f0f3, 0x717178, 0xaaaab1, 0x0a84ff, 0xaaaab1],
            Theme::Light => [0xffffff, 0xf5f5f9, 0x15151f, 0x7f7f87, 0x51515c, 0x0062cc, 0x51515c],
            Theme::Sr => [0x000000, 0x0a0b10, 0xf2f5ff, 0xff1a1a, 0xff5c5c, 0xfff200, 0xff1a1a],
        }
    }
}

thread_local! {
    static THEME: Cell<Theme> = const { Cell::new(Theme::Sr) };
}

#[cfg(test)]
mod tests {
    use super::Theme;

    fn lum(hex: u32) -> f64 {
        let ch = |s: u32| {
            let c = ((hex >> s) & 0xff) as f64 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// WCAG: text 4.5:1 on the plate and on graph cards; frames and graph lines 3:1.
    #[test]
    fn every_theme_passes_contrast() {
        for t in Theme::ALL {
            let [bg, card, text, frame, label, figure, title] = t.colors();
            for (name, fg) in [("text", text), ("label", label), ("figure", figure), ("title", title)] {
                for (surface, s) in [("bg", bg), ("card", card)] {
                    let c = contrast(fg, s);
                    assert!(c >= 4.5, "{t:?} {name} on {surface}: {c:.2}");
                }
            }
            for (surface, s) in [("bg", bg), ("card", card)] {
                let c = contrast(frame, s);
                assert!(c >= 3.0, "{t:?} frame on {surface}: {c:.2}");
            }
        }
    }
}

pub fn theme() -> Theme {
    THEME.with(Cell::get)
}

pub fn set_theme(t: Theme) {
    THEME.with(|c| c.set(t));
}

fn resolve(c: u32) -> u32 {
    if c & ROLE == 0 { c } else { theme().colors()[(c & 0xff) as usize % 7] }
}

pub fn rgb(color: u32, a: f64) -> Retained<NSColor> {
    let hex = resolve(color);
    let c = |s: u32| ((hex >> s) & 0xff) as f64 / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(c(16), c(8), c(0), a)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// Orbitron Bold: headings and big figures.
    Display,
    /// Exo 2: text.
    Text,
    TextBold,
    /// IBM Plex Mono: labels.
    Mono,
}

pub fn font(face: Face, size: f64) -> Retained<NSFont> {
    let name = match face {
        Face::Display => "Orbitron-Bold",
        Face::Text => "Exo2-Regular",
        Face::TextBold => "Exo2-SemiBold",
        Face::Mono => "IBMPlexMono-Medium",
    };
    NSFont::fontWithName_size(&NSString::from_str(name), size)
        .unwrap_or_else(|| NSFont::monospacedDigitSystemFontOfSize_weight(size, 0.0))
}

type Attrs = Retained<NSDictionary<NSString, AnyObject>>;

thread_local! {
    /// Text attributes by (face, size, color, alpha): a dozen styles, built once instead of on every string.
    static ATTRS: std::cell::RefCell<Vec<((u8, u32, u32, u32), Attrs)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn attrs(face: Face, size: f64, color: u32, alpha: f64) -> Attrs {
    // Keyed by the resolved color, so a theme switch never reuses another theme's text color.
    let key = (face as u8, (size * 100.0) as u32, resolve(color), (alpha * 1000.0) as u32);
    ATTRS.with(|cache| {
        if let Some((_, a)) = cache.borrow().iter().find(|(k, _)| *k == key) {
            return a.clone();
        }
        let f = font(face, size);
        let c = rgb(color, alpha);
        let (fk, ck) = unsafe { (NSFontAttributeName, NSForegroundColorAttributeName) };
        let a = NSDictionary::from_slices(&[fk, ck], &[f.as_ref() as &AnyObject, c.as_ref() as &AnyObject]);
        cache.borrow_mut().push((key, a.clone()));
        a
    })
}

pub fn text_width(s: &str, face: Face, size: f64) -> f64 {
    let a = attrs(face, size, TEXT, 1.0);
    unsafe { NSString::from_str(s).sizeWithAttributes(Some(&a)) }.width
}

/// Draws `s` with its left edge at x and its baseline area starting at y (flipped view: y grows down).
pub fn text(s: &str, x: f64, y: f64, face: Face, size: f64, color: u32) {
    text_a(s, x, y, face, size, color, 1.0)
}

pub fn text_a(s: &str, x: f64, y: f64, face: Face, size: f64, color: u32, alpha: f64) {
    let a = attrs(face, size, color, alpha);
    unsafe { NSString::from_str(s).drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&a)) };
}

/// Right-aligned at `right`.
pub fn text_r(s: &str, right: f64, y: f64, face: Face, size: f64, color: u32) {
    let w = text_width(s, face, size);
    text(s, right - w, y, face, size, color);
}

pub fn fill(r: NSRect, color: u32, alpha: f64) {
    rgb(color, alpha).setFill();
    NSBezierPath::fillRect(r);
}

pub fn fill_round(r: NSRect, radius: f64, color: u32, alpha: f64) {
    rgb(color, alpha).setFill();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius).fill();
}

pub fn stroke_round(r: NSRect, radius: f64, color: u32, alpha: f64) {
    let p = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius);
    p.setLineWidth(1.0);
    rgb(color, alpha).setStroke();
    p.stroke();
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

pub fn line(x1: f64, y1: f64, x2: f64, y2: f64, color: u32, alpha: f64, width: f64) {
    let p = NSBezierPath::bezierPath();
    p.moveToPoint(NSPoint::new(x1, y1));
    p.lineToPoint(NSPoint::new(x2, y2));
    p.setLineWidth(width);
    rgb(color, alpha).setStroke();
    p.stroke();
}

/// Corner brackets around `r`: the approved JARVIS frame.
pub fn brackets(r: NSRect, len: f64, color: u32, alpha: f64) {
    let (x0, y0) = (r.origin.x + 0.5, r.origin.y + 0.5);
    let (x1, y1) = (x0 + r.size.width - 1.0, y0 + r.size.height - 1.0);
    let p = NSBezierPath::bezierPath();
    for (cx, cy, dx, dy) in [(x0, y0, 1.0, 1.0), (x1, y0, -1.0, 1.0), (x0, y1, 1.0, -1.0), (x1, y1, -1.0, -1.0)] {
        p.moveToPoint(NSPoint::new(cx + dx * len, cy));
        p.lineToPoint(NSPoint::new(cx, cy));
        p.lineToPoint(NSPoint::new(cx, cy + dy * len));
    }
    p.setLineWidth(1.0);
    rgb(color, alpha).setStroke();
    p.stroke();
}

/// Horizontal bar: track plus a fill of `frac` (0..1).
pub fn bar(r: NSRect, frac: f32, color: u32) {
    fill(r, FRAME, 0.16);
    let w = r.size.width * frac.clamp(0.0, 1.0) as f64;
    if w > 0.0 {
        fill(rect(r.origin.x, r.origin.y, w, r.size.height), color, 1.0);
    }
}

/// Line graph of `vals` (oldest first) scaled to `max`, over a faint grid, in a flipped view.
pub fn graph(r: NSRect, vals: impl Iterator<Item = f32>, cap: usize, max: f32, color: u32) {
    fill(r, CARD, 1.0);
    for i in 1..4 {
        let y = r.origin.y + r.size.height * i as f64 / 4.0;
        line(r.origin.x, y, r.origin.x + r.size.width, y, FRAME, 0.12, 1.0);
    }
    let max = if max > 0.0 { max } else { 1.0 };
    let step = r.size.width / (cap.max(2) - 1) as f64;
    let bottom = r.origin.y + r.size.height;
    let path = NSBezierPath::bezierPath();
    let area = NSBezierPath::bezierPath();
    let vals: Vec<f32> = vals.collect();
    let start = cap.saturating_sub(vals.len());
    for (i, v) in vals.iter().enumerate() {
        let x = r.origin.x + (start + i) as f64 * step;
        let y = bottom - (r.size.height - 2.0) * (*v / max).clamp(0.0, 1.0) as f64 - 1.0;
        if i == 0 {
            path.moveToPoint(NSPoint::new(x, y));
            area.moveToPoint(NSPoint::new(x, bottom));
        } else {
            path.lineToPoint(NSPoint::new(x, y));
        }
        area.lineToPoint(NSPoint::new(x, y));
    }
    if vals.len() > 1 {
        area.lineToPoint(NSPoint::new(r.origin.x + (start + vals.len() - 1) as f64 * step, bottom));
        area.closePath();
        rgb(color, 0.14).setFill();
        area.fill();
        path.setLineWidth(1.25);
        rgb(color, 0.95).setStroke();
        path.stroke();
    }
    brackets(r, 6.0, FRAME, 0.7);
}
