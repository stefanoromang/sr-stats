//! Objective-C target for clicks, menu items and the timer, plus the settings menu and popup clicks.
use crate::app::with;
use crate::modules::{ALL, FOOTER, FOOTER_H, Module};
use crate::theme::Theme;
use crate::{state, state_mut};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem, NSPasteboard, NSPasteboardTypeString,
    NSView, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSString, NSURL};

define_class!(
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct Target;

    impl Target {
        #[unsafe(method(stripPressed:))]
        fn strip_pressed(&self, _s: Option<&AnyObject>) {
            // VoiceOver's press on the whole strip: open the first chip's panel, or close the open one.
            let first = with(|a| a.first_chip()).flatten();
            if let Some(m) = first {
                crate::bar::open_from_accessibility(m);
            }
        }

        #[unsafe(method(toggleModule:))]
        fn toggle_module(&self, sender: &NSMenuItem) {
            if let Some(&m) = ALL.get(sender.tag() as usize) {
                with(|a| a.toggle(m));
            }
        }

        #[unsafe(method(setTheme:))]
        fn set_theme(&self, sender: &NSMenuItem) {
            if let Some(&t) = Theme::ALL.get(sender.tag() as usize) {
                with(|a| a.set_theme(t));
            }
        }

        #[unsafe(method(toggleCity:))]
        fn toggle_city(&self, sender: &NSMenuItem) {
            let i = sender.tag() as usize;
            let mut picks = crate::prefs::cities();
            if let Some(pos) = picks.iter().position(|&p| p == i) {
                // Keep at least one city.
                if picks.len() > 1 {
                    picks.remove(pos);
                }
            } else if picks.len() < 8 {
                picks.push(i);
            }
            crate::prefs::set_cities(&picks);
            state_mut(|s| s.set_cities(&picks));
            with(|a| a.tick());
        }

        #[unsafe(method(toggleAlerts:))]
        fn toggle_alerts(&self, _s: Option<&AnyObject>) {
            with(|a| a.set_alerts(!a.alerts_on));
        }

        #[unsafe(method(setInterval:))]
        fn set_interval(&self, sender: &NSMenuItem) {
            with(|a| a.set_interval(sender.tag() as f64));
        }

        #[unsafe(method(showHelp:))]
        fn show_help(&self, _s: Option<&AnyObject>) {
            with(|a| a.show_module(Module::Help, None));
        }

        #[unsafe(method(openActivityMonitor:))]
        fn open_am(&self, _s: Option<&AnyObject>) {
            open_activity_monitor();
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _s: Option<&AnyObject>) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _t: Option<&AnyObject>) {
            with(|a| a.tick());
        }
    }
);

impl Target {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

pub fn open_activity_monitor() {
    let url = NSURL::fileURLWithPath(&NSString::from_str("/System/Applications/Utilities/Activity Monitor.app"));
    NSWorkspace::sharedWorkspace().openURL(&url);
}

/// Settings menu at `anchor` (screen rect, inside `view`'s window): modules, interval, How to use, Activity Monitor, Quit.
pub fn show_settings(mtm: MainThreadMarker, view: &NSView, anchor: NSRect) {
    let Some((target, interval, enabled, dropped, alerts_on)) =
        with(|a| (a.target.clone(), a.interval, a.enabled, a.bar.dropped(), a.alerts_on))
    else {
        return;
    };
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    let add = |title: &str, action: Option<Sel>, tag: isize, on: bool| {
        let it = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), action, &NSString::new())
        };
        unsafe { it.setTarget(Some(&target)) };
        it.setTag(tag);
        it.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        it.setEnabled(action.is_some());
        menu.addItem(&it);
    };
    add(&format!("SR Stats {}", env!("CARGO_PKG_VERSION")), None, 0, false);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for (i, &m) in ALL.iter().enumerate() {
        let title = if dropped.contains(&m) { format!("{} (no room beside the notch)", m.title()) } else { m.title().to_string() };
        add(&title, Some(sel!(toggleModule:)), i as isize, enabled[i]);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for s in [1, 2, 5] {
        add(&format!("Update every {s} s"), Some(sel!(setInterval:)), s, interval == s as f64);
    }
    // World-clock cities in a submenu (up to 8).
    let picks = crate::prefs::cities();
    let cities = NSMenu::new(mtm);
    for (i, (city, _, _)) in crate::clock::CITIES.iter().enumerate() {
        let it = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(city), Some(sel!(toggleCity:)), &NSString::new())
        };
        unsafe { it.setTarget(Some(&target)) };
        it.setTag(i as isize);
        it.setState(if picks.contains(&i) { NSControlStateValueOn } else { NSControlStateValueOff });
        cities.addItem(&it);
    }
    let clock_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str("Clock cities"), None, &NSString::new())
    };
    clock_item.setSubmenu(Some(&cities));
    menu.addItem(&clock_item);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add("Alerts (CPU, memory, disk, battery, heat)", Some(sel!(toggleAlerts:)), 0, alerts_on);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add("Colors", None, 0, false);
    let current = crate::theme::theme();
    for (i, &t) in Theme::ALL.iter().enumerate() {
        add(t.title(), Some(sel!(setTheme:)), i as isize, current == t);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add("How to use SR Stats", Some(sel!(showHelp:)), 0, false);
    add("Open Activity Monitor", Some(sel!(openActivityMonitor:)), 0, false);
    add("Quit SR Stats", Some(sel!(quit:)), 0, false);
    // Runs its own event loop; no app or state borrow is held here.
    let Some(win) = view.window() else { return };
    let local = view.convertRect_fromView(win.convertRectFromScreen(anchor), None);
    let y = if view.isFlipped() { local.origin.y + local.size.height + 5.0 } else { local.origin.y - 5.0 };
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(local.origin.x, y), Some(view));
}

/// A click inside the popup at (x, y), flipped coordinates, popup height h.
pub fn popup_click(view: &NSView, m: Module, x: f64, y: f64, h: f64) {
    let mtm = MainThreadMarker::new().expect("main thread");
    if y >= h - FOOTER_H {
        let hit = FOOTER.iter().position(|(_, bx, bw)| x >= *bx && x <= bx + bw);
        match hit {
            Some(0) => {
                with(|a| a.close_popup());
                open_activity_monitor();
            }
            Some(1) => {
                let bounds = view.bounds();
                let at = view.window().map(|w| w.convertRectToScreen(view.convertRect_toView(bounds, None)));
                if let Some(at) = at {
                    // The menu opens over the popup's footer; the popup closes once it is dismissed.
                    let at = NSRect::new(NSPoint::new(at.origin.x + 132.0, at.origin.y), objc2_foundation::NSSize::new(62.0, FOOTER_H));
                    show_settings(mtm, view, at);
                }
                with(|a| a.close_popup());
            }
            Some(2) => {
                let near = with(|a| a.popup.anchor()).flatten();
                with(|a| a.show_module(Module::Help, near));
            }
            Some(_) => NSApplication::sharedApplication(mtm).terminate(None),
            None => {}
        }
        return;
    }
    if m == Module::Network
        && let Some(row) = crate::modules::copy_row_at(y)
    {
        copy_row(row);
    }
}

fn copy_row(row: usize) {
    let value = state(|s| {
        let n = &s.data.net;
        match row {
            0 => n.local_ipv4.clone(),
            1 => n.local_ipv6.clone(),
            2 => n.gateway.clone(),
            3 => (!n.dns.is_empty()).then(|| n.dns.join(", ")),
            _ => s.external_ip.clone().filter(|v| v.parse::<std::net::IpAddr>().is_ok()),
        }
    })
    .flatten();
    if let Some(v) = value {
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        pb.setString_forType(&NSString::from_str(&v), unsafe { NSPasteboardTypeString });
        state_mut(|s| s.copied = Some(row));
        with(|a| a.refresh_popup());
    }
}
