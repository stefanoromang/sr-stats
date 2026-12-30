//! The menu-bar strip: one status item whose view draws every enabled module as a chip.
//! One item instead of one per module: each status item costs AppKit its own window (about 2 MB).
use crate::chip::{CHIP_H, Chip, GAP};
use crate::modules::Module;
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSAccessibility, NSAffineTransformNSAppKitAdditions, NSEvent, NSEventModifierFlags, NSResponder, NSStatusBar, NSStatusItem, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::cell::RefCell;

const PAD: f64 = 2.0;
pub struct BarIvars {
    /// (module, chip, x, width) in drawing order.
    chips: RefCell<Vec<(Module, Chip, f64, f64)>>,
    /// Enabled modules left out because the strip ran out of room.
    dropped: RefCell<Vec<Module>>,
    /// How many chips fit beside the notch (learned from the window's occlusion state).
    fit: std::cell::Cell<usize>,

}

define_class!(
    #[unsafe(super(NSView, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = BarIvars]
    pub struct BarView;

    impl BarView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            self.click(e, e.modifierFlags().contains(NSEventModifierFlags::Control));
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            self.click(e, true);
        }
    }
);

impl BarView {
    fn click(&self, e: &NSEvent, settings: bool) {
        // From the global mouse position: on macOS 27 a status item's event reports window coordinates
        // offset from where the view really is, which picked the wrong chip.
        let _ = e;
        let Some(win) = self.window() else { return };
        let on_screen = win.convertRectToScreen(self.convertRect_toView(self.bounds(), None));
        let x = objc2_app_kit::NSEvent::mouseLocation().x - on_screen.origin.x;
        let hit = {
            let chips = self.ivars().chips.borrow();
            chips.iter().find(|(_, _, cx, w)| x >= cx - GAP / 2.0 && x <= cx + w + GAP / 2.0).map(|c| (c.0, c.2, c.3))
        };
        let Some((m, cx, w)) = hit else { return };
        let anchor = self.window().map(|win| win.convertRectToScreen(self.convertRect_toView(NSRect::new(NSPoint::new(cx, 0.0), NSSize::new(w, self.bounds().size.height)), None)));
        let Some(anchor) = anchor else { return };
        if settings {
            crate::app::with(|a| a.close_popup());
            crate::actions::show_settings(self.mtm(), self, anchor);
        } else {
            let was_open = crate::app::take_open_at_press();
            crate::app::with(|a| a.toggle_popup(m, anchor, was_open));
        }
    }
}

/// VoiceOver pressed a chip: open (or close) its panel as a click would.
pub fn open_from_accessibility(m: Module) {
    crate::app::with(|a| {
        if let Some(anchor) = a.bar.anchor(Some(m)) {
            let open = a.popup.open_module();
            a.toggle_popup(m, anchor, open);
        }
    });
}

pub struct Bar {
    item: Retained<NSStatusItem>,
    pub view: Retained<BarView>,
}

impl Bar {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(40.0);
        item.setAutosaveName(Some(&NSString::from_str("srstats")));
        let view: Retained<BarView> = {
            let this = BarView::alloc(mtm).set_ivars(BarIvars {
                chips: RefCell::default(),
                dropped: RefCell::default(),
                fit: std::cell::Cell::new(usize::MAX),
            });
            unsafe { msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 22.0))] }
        };
        view.setWantsLayer(true);
        view.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityGroupRole }));
        view.setAccessibilityLabel(Some(&NSString::from_str("SR Stats")));
        view.setToolTip(Some(&NSString::from_str("SR Stats · click a figure for details, right-click for settings")));
        view.setAutoresizingMask(objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable);
        if let Some(b) = item.button(mtm) {
            b.addSubview(&view);
        }
        Self { item, view }
    }

    /// The press VoiceOver sends to the status item (mouse clicks go to the view instead).
    pub fn set_press_action(&self, target: &objc2::runtime::AnyObject) {
        if let Some(b) = self.item.button(self.view.mtm()) {
            unsafe {
                b.setTarget(Some(target));
                b.setAction(Some(objc2::sel!(stripPressed:)));
            }
        }
    }

    /// Replaces the chips. Redraws only if a figure changed; resizes the status item only if the set of
    /// chips (or a width) changed, because every resize re-lays out the whole menu bar.
    pub fn set(&self, chips: Vec<(Module, Chip)>) {
        {
            let cur = self.view.ivars().chips.borrow();
            if cur.len() == chips.len() && cur.iter().zip(&chips).all(|(a, b)| a.0 == b.0 && a.1 == b.1) {
                return;
            }
        }
        // At most `fit` chips: when the strip is wider than the room beside the notch, macOS hides it whole,
        // so the last chips wait (listed in the settings menu) until there is room. See `check_fit`.
        let fit = self.view.ivars().fit.get();
        let mut x = PAD;
        let mut laid = Vec::with_capacity(chips.len());
        let mut dropped = Vec::new();
        for (m, c) in chips {
            if laid.len() >= fit {
                dropped.push(m);
                continue;
            }
            let w = c.width(m.widest());
            laid.push((m, c, x, w));
            x += w + GAP;
        }
        *self.view.ivars().dropped.borrow_mut() = dropped;
        let total = (x - GAP + PAD).max(PAD * 2.0);
        let spoken: Vec<String> = laid.iter().map(|(m, c, _, _)| c.spoken(m.title())).collect();
        *self.view.ivars().chips.borrow_mut() = laid;
        if (self.item.length() - total).abs() > 0.5 {
            self.item.setLength(total);
            // The button has no height until the menu bar lays it out; fall back to the bar's thickness.
            let h = self.item.button(self.view.mtm()).map(|b| b.bounds().size.height).filter(|h| *h > 1.0);
            let h = h.unwrap_or_else(|| NSStatusBar::systemStatusBar().thickness());
            self.view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(total, h)));
        }
        unsafe { self.view.setAccessibilityValue(Some(&NSString::from_str(&spoken.join(", ")))) };
        let h = self.view.bounds().size.height;
        let a11y: Vec<_> = self.view.ivars().chips.borrow().iter().zip(&spoken)
            .map(|((m, _, x, w), label)| (*m, NSRect::new(NSPoint::new(*x, 0.0), NSSize::new(*w, h)), format!("{label}. Press to open")))
            .collect();
        // On macOS 27 VoiceOver reaches a status item only as one element (its children are not
        // exposed), so the item reads every figure; its press opens the first panel (see stripPressed),
        // and each panel reads line by line.
        if let Some(button) = self.item.button(self.view.mtm()) {
            button.setAccessibilityLabel(Some(&NSString::from_str(&format!("SR Stats: {}", spoken.join(", ")))));
        }
        crate::a11y::set_chips(&self.view, &a11y);
        self.paint();
    }

    /// With SRSTATS_LAYOUT=<file>, writes each chip's module and screen centre (top-left origin points)
    /// for the UI tests. Off in normal use.
    fn write_layout(&self) {
        let Some(path) = std::env::var_os("SRSTATS_LAYOUT") else { return };
        let Some(win) = self.view.window() else { return };
        let r = win.convertRectToScreen(self.view.convertRect_toView(self.view.bounds(), None));
        let screen_h = win.screen().map_or(0.0, |s| s.frame().size.height);
        let y = screen_h - (r.origin.y + r.size.height / 2.0);
        let lines: Vec<String> = self.view.ivars().chips.borrow().iter()
            .map(|(m, _, x, w)| format!("{:?} {:.0} {:.0}", m, r.origin.x + x + w / 2.0, y))
            .collect();
        let _ = std::fs::write(path, lines.join("\n"));
    }

    /// Draws the chips into the view's layer (offscreen, like the popup: see canvas.rs).
    pub fn paint(&self) {
        let size = self.view.bounds().size;
        let scale = self.view.window().map_or(2.0, |w| w.backingScaleFactor());
        let chips = self.view.ivars().chips.borrow();
        // Centre vertically in whatever height the menu bar gives (taller on notched screens).
        let dy = ((size.height - CHIP_H) / 2.0).round();
        crate::canvas::paint(&self.view, size, scale, || {
            let t = objc2_foundation::NSAffineTransform::transform();
            t.translateXBy_yBy(0.0, dy);
            t.concat();
            for (_, chip, x, w) in chips.iter() {
                chip.draw(*x, *w);
            }
        });
    }

    /// Called a moment after each layout change: if macOS hid the strip for lack of room, show one chip
    /// fewer; if a chip waits and the strip is visible, try one more (re-checked the same way).
    /// Returns true when the layout changed and needs a redraw from fresh data.
    pub fn check_fit(&self) -> bool {
        // Written every tick: the window moves after a resize, so positions written at layout time go stale.
        self.write_layout();
        let Some(win) = self.view.window() else { return false };
        let shown = self.view.ivars().chips.borrow().len();
        let visible = win.occlusionState().contains(objc2_app_kit::NSWindowOcclusionState::Visible);
        let fit = &self.view.ivars().fit;
        if !visible && shown > 1 {
            fit.set(shown - 1);
            self.force_layout();
            return true;
        }
        false
    }

    /// Clears the cached chips so the next `set` lays out again.
    fn force_layout(&self) {
        self.view.ivars().chips.borrow_mut().clear();
    }

    /// Room may have grown (an app quit, a display changed): try all chips again.
    pub fn reset_fit(&self) {
        self.view.ivars().fit.set(usize::MAX);
        self.force_layout();
    }

    pub fn dropped(&self) -> Vec<Module> {
        self.view.ivars().dropped.borrow().clone()
    }

    /// Screen rect of the chip for `m` (or of the whole strip).
    pub fn anchor(&self, m: Option<Module>) -> Option<NSRect> {
        let win = self.view.window()?;
        let h = self.view.bounds().size.height;
        let r = m
            .and_then(|m| self.view.ivars().chips.borrow().iter().find(|c| c.0 == m).map(|c| NSRect::new(NSPoint::new(c.2, 0.0), NSSize::new(c.3, h))))
            .unwrap_or(self.view.bounds());
        Some(win.convertRectToScreen(self.view.convertRect_toView(r, None)))
    }
}
