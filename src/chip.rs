//! Menu-bar chips: small black plates with a thin red frame and two stacked lines (red label over a yellow
//! figure, or two figures for network). Every enabled module is one chip inside a single status item.
use crate::theme::*;

pub const CHIP_H: f64 = 20.0;
/// Space between chips.
pub const GAP: f64 = 3.0;
const LABEL_PT: f64 = 7.0;
const VALUE_PT: f64 = 9.0;
const PAIR_PT: f64 = 7.5;

#[derive(Clone, Debug, PartialEq)]
pub enum Chip {
    /// Small label over a figure: ("CPU", "12%").
    Labeled(&'static str, String),
    /// Two figures stacked: ("↓ 89K", "↑ 36K").
    Pair(String, String),
}

impl Chip {
    /// Width for this chip, never narrower than its widest likely value (`widest`), so the strip does not
    /// jump as figures change and the menu bar is not re-laid out on every tick.
    pub fn width(&self, widest: &str) -> f64 {
        let w = match self {
            Chip::Labeled(l, v) => text_width(l, Face::Mono, LABEL_PT)
                .max(text_width(v, Face::Display, VALUE_PT))
                .max(text_width(widest, Face::Display, VALUE_PT)),
            Chip::Pair(a, b) => text_width(a, Face::Display, PAIR_PT)
                .max(text_width(b, Face::Display, PAIR_PT))
                .max(text_width(widest, Face::Display, PAIR_PT)),
        };
        (w + 8.0).ceil()
    }

    pub fn spoken(&self, title: &str) -> String {
        match self {
            Chip::Labeled(_, v) => format!("{title} {v}"),
            Chip::Pair(a, b) => format!("{title} down {}, up {}", a.trim_start_matches("↓ "), b.trim_start_matches("↑ ")),
        }
    }

    /// Draws the chip with its left edge at `x` (flipped context).
    pub fn draw(&self, x: f64, w: f64) {
        let r = rect(x + 0.5, 0.5, w - 1.0, CHIP_H - 1.0);
        fill_round(r, 4.0, BG, 0.92);
        stroke_round(r, 4.0, FRAME, 0.85);
        let center = |s: &str, face, pt, y, color| text(s, x + ((w - text_width(s, face, pt)) / 2.0).round(), y, face, pt, color);
        match self {
            Chip::Labeled(l, v) => {
                center(l, Face::Mono, LABEL_PT, 0.5, LABEL);
                center(v, Face::Display, VALUE_PT, 7.5, FIGURE);
            }
            Chip::Pair(a, b) => {
                center(a, Face::Display, PAIR_PT, 0.5, FIGURE);
                center(b, Face::Display, PAIR_PT, 9.5, FIGURE);
            }
        }
    }
}
