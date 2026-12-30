//! App: status items, the sampling timer and the popup. Data lives in `crate::STATE`, so views can
//! draw while a handler holds the app; state is only borrowed briefly and never across AppKit calls.
use crate::actions::Target;
use crate::bar::Bar;
use crate::modules::{ALL, Module};
use crate::popup::Popup;
use crate::{APP, prefs, state, state_mut};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSDate, NSDateFormatter, NSRect, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use std::time::{Duration, Instant};

const SENSORS_EVERY: Duration = Duration::from_secs(10);
const BT_EVERY: Duration = Duration::from_secs(30);
pub const IP_EVERY: Duration = Duration::from_secs(300);
const FIT_RETRY: Duration = Duration::from_secs(300);
/// Longest a press on a chip takes to reach the chip after it took focus from the popup.
const PRESS_WINDOW: Duration = Duration::from_millis(150);

pub struct App {
    pub mtm: MainThreadMarker,
    pub bar: Bar,
    pub popup: Popup,
    pub target: Retained<Target>,
    timer: Option<Retained<NSTimer>>,
    pub interval: f64,
    pub enabled: [bool; ALL.len()],
    sensors_at: Option<Instant>,
    bt_at: Option<Instant>,
    pub ip_at: Option<Instant>,
    fit_reset_at: Option<Instant>,
    _press_monitor: Option<Retained<objc2::runtime::AnyObject>>,
    outside_monitor: Option<Retained<objc2::runtime::AnyObject>>,
    /// The popup that lost focus to a press on the strip. That same press reaches the chip afterwards
    /// (while the button is still down, or as its mouse-up): on that popup's chip it means "close".
    closed_by_press: Option<(Module, Instant)>,
    alerts: srstats_core::alerts::Alerts,
    _screen_observer: Option<Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>>,
    pub alerts_on: bool,
    time_fmt: Retained<NSDateFormatter>,
}

thread_local! {
    /// Which popup was open when the last mouse press began, recorded by an event monitor before the
    /// press moves focus (which closes the popup).
    static OPEN_AT_PRESS: std::cell::Cell<Option<Module>> = const { std::cell::Cell::new(None) };
}

pub fn take_open_at_press() -> Option<Module> {
    OPEN_AT_PRESS.with(|c| c.take())
}

/// Sees this app's mouse presses and keys before AppKit routes them: records the open popup on a press
/// (see OPEN_AT_PRESS) and closes the popup on Escape (the popup is not always the key window).
fn watch_presses() -> Option<Retained<objc2::runtime::AnyObject>> {
    use objc2_app_kit::{NSEventMask, NSEventType};
    let block = block2::RcBlock::new(|e: std::ptr::NonNull<objc2_app_kit::NSEvent>| -> *mut objc2_app_kit::NSEvent {
        let ev = unsafe { e.as_ref() };
        if ev.r#type() == NSEventType::KeyDown {
            const ESCAPE: u16 = 53;
            if ev.keyCode() == ESCAPE && with(|a| a.popup.open_module()).flatten().is_some() {
                with(|a| a.close_popup());
                return std::ptr::null_mut();
            }
            return e.as_ptr();
        }
        let open = with(|a| a.popup.open_module()).flatten();
        OPEN_AT_PRESS.with(|c| c.set(open));
        if open.is_some() {
            // The popup is still open at this press, so it was not closed by it.
            with(|a| a.closed_by_press = None);
        }
        e.as_ptr()
    });
    unsafe {
        objc2_app_kit::NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::KeyDown,
            &block,
        )
    }
}

/// Closes the popup on any click in another app. A menu-bar app is usually not the active app, so its
/// popup never becomes key and never hears that it lost focus; a global monitor sees those clicks
/// (it needs no permission for mouse clicks). Installed while a popup is open, removed when it closes.
fn watch_outside_clicks() -> Option<Retained<objc2::runtime::AnyObject>> {
    let block = block2::RcBlock::new(|_e: std::ptr::NonNull<objc2_app_kit::NSEvent>| {
        // A press on our own strip also arrives here (the status bar is another window server context);
        // the strip's click handler toggles the popup itself, so leave it alone.
        let at = objc2_app_kit::NSEvent::mouseLocation();
        let on_strip = with(|a| a.bar.anchor(None)).flatten().is_some_and(|r| {
            at.x >= r.origin.x && at.x <= r.origin.x + r.size.width && at.y >= r.origin.y && at.y <= r.origin.y + r.size.height
        });
        if !on_strip {
            with(|a| a.close_popup());
        }
    });
    objc2_app_kit::NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        objc2_app_kit::NSEventMask::LeftMouseDown | objc2_app_kit::NSEventMask::RightMouseDown,
        &block,
    )
}

/// A display plugged in, removed or changed: the room beside the notch may differ, so all chips get
/// another chance at once instead of at the next 5-minute retry.
fn watch_screens() -> Option<Retained<objc2::runtime::ProtocolObject<dyn objc2_foundation::NSObjectProtocol>>> {
    let block = block2::RcBlock::new(|_n: std::ptr::NonNull<objc2_foundation::NSNotification>| {
        with(|a| {
            a.close_popup();
            a.bar.reset_fit();
            a.tick();
        });
    });
    let center = objc2_foundation::NSNotificationCenter::defaultCenter();
    Some(unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(objc2_app_kit::NSApplicationDidChangeScreenParametersNotification),
            None,
            Some(&objc2_foundation::NSOperationQueue::mainQueue()),
            &block,
        )
    })
}

/// Runs `f` on the app unless it is already borrowed (re-entrant AppKit callbacks are skipped).
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn height(m: Module) -> f64 {
    state(|s| m.height(s)).unwrap_or(320.0)
}

impl App {
    pub fn new(mtm: MainThreadMarker) -> Self {
        crate::theme::set_theme(prefs::theme());
        let time_fmt = NSDateFormatter::new();
        time_fmt.setDateFormat(Some(&NSString::from_str("h:mm:ss a")));
        let mut a = Self {
            mtm,
            bar: Bar::new(mtm),
            popup: Popup::new(mtm),
            target: Target::new(mtm),
            timer: None,
            interval: prefs::interval(),
            enabled: ALL.map(prefs::enabled),
            sensors_at: None,
            bt_at: None,
            ip_at: None,
            fit_reset_at: None,
            _press_monitor: watch_presses(),
            outside_monitor: None,
            closed_by_press: None,
            alerts: srstats_core::alerts::Alerts::new(&srstats_core::alerts::DEFAULT_RULES),
            _screen_observer: watch_screens(),
            alerts_on: prefs::alerts(),
            time_fmt,
        };
        a.bar.set_press_action(&a.target);
        if a.alerts_on {
            crate::notify::request_permission();
        }
        a.start_timer();
        a
    }

    fn is_on(&self, m: Module) -> bool {
        ALL.iter().position(|&x| x == m).is_some_and(|i| self.enabled[i])
    }

    pub fn start_timer(&mut self) {
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
        let t = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(self.interval, &self.target, sel!(tick:), None, true)
        };
        // Tolerance lets macOS batch this wake-up with others: fewer CPU wake-ups, same data.
        t.setTolerance(self.interval * 0.2);
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
        self.timer = Some(t);
    }

    /// One sample: reads what is on screen (menu-bar chips and the open popup), then redraws what changed.
    pub fn tick(&mut self) {
        let open = self.popup.open_module();
        let now = Instant::now();
        let on = |m: Module| self.is_on(m) || open == Some(m);
        let (gpu, disk, bat) = (on(Module::Gpu), on(Module::Disk), on(Module::Battery));
        let sensors = (self.sensors_at.is_none_or(|t| now - t >= SENSORS_EVERY) && (on(Module::Sensors) || on(Module::Battery)))
            || matches!(open, Some(Module::Sensors | Module::Gpu | Module::Battery));
        let bt = on(Module::Bluetooth) && (self.bt_at.is_none_or(|t| now - t >= BT_EVERY) || open == Some(Module::Bluetooth));
        let ip = open == Some(Module::Network) && self.ip_at.is_none_or(|t| now - t >= IP_EVERY);
        let updated = self.time_fmt.stringFromDate(&NSDate::now()).to_string();
        state_mut(|s| {
            let d = &mut s.data;
            // CPU, memory and network feed graphs and are cheap, so they are always read.
            d.update_cpu();
            d.update_memory();
            d.update_network(open == Some(Module::Network));
            if gpu {
                d.update_gpu();
            }
            if disk {
                d.update_disk();
            }
            if bat {
                d.update_battery();
            }
            if sensors {
                d.update_sensors();
            }
            if bt {
                d.update_bluetooth();
            }
            if matches!(open, Some(Module::Cpu | Module::Memory | Module::Disk)) {
                d.update_processes(5);
            }
            s.record();
            s.copied = None;
            s.updated = updated;
        });
        if sensors {
            self.sensors_at = Some(now);
        }
        self.check_alerts(disk, bat, sensors);
        if bt {
            self.bt_at = Some(now);
        }
        if ip {
            self.ip_at = Some(now);
            crate::extip::fetch();
        }
        self.redraw_items();
        // The strip's window reports whether macOS hid it for lack of room only after it is placed,
        // so the check runs on the next tick; every 5 minutes all chips get another chance.
        if self.fit_reset_at.is_none_or(|t| now - t >= FIT_RETRY) {
            self.fit_reset_at = Some(now);
            self.bar.reset_fit();
            self.redraw_items();
        } else if self.bar.check_fit() {
            self.redraw_items();
        }
        if let Some(m) = open {
            self.popup.refresh(height(m));
        }
    }

    fn redraw_items(&mut self) {
        let enabled = self.enabled;
        let chips = state(|s| {
            ALL.iter().enumerate().filter(|(i, _)| enabled[*i]).filter_map(|(_, &m)| m.chip(s).map(|c| (m, c))).collect()
        });
        self.bar.set(chips.unwrap_or_default());
    }

    /// Opens `m`'s popup under the item for `near` (Help has no item of its own).
    pub fn show_module(&mut self, m: Module, near: Option<NSRect>) {
        self.popup.close();
        let Some(anchor) = near.or_else(|| self.bar.anchor(None)) else { return };
        self.open_popup(m, anchor);
    }

    /// `was_open`: which popup was open when the mouse went down on the strip. Pressing the strip takes
    /// focus from the popup, which closes it before this runs; without this a click meant to close it
    /// would reopen it.
    pub fn toggle_popup(&mut self, m: Module, anchor: NSRect, was_open: Option<Module>) {
        // Only the press that closed it counts, and only for a short moment: a later, separate click on
        // the same chip must reopen it.
        let closed_by_this_press = self.closed_by_press.take().is_some_and(|(cm, t)| cm == m && t.elapsed() < PRESS_WINDOW);
        if was_open == Some(m) || closed_by_this_press {
            self.close_popup();
            return;
        }
        let ip = m == Module::Network && self.ip_at.is_none_or(|t| t.elapsed() >= IP_EVERY);
        // Fresh numbers for what the popup shows, before it appears.
        state_mut(|s| match m {
            Module::Cpu | Module::Memory | Module::Disk => s.data.update_processes(5),
            Module::Network => s.data.update_network(true),
            Module::Sensors => s.data.update_sensors(),
            Module::Bluetooth => s.data.update_bluetooth(),
            Module::Gpu => s.data.update_gpu(),
            Module::Battery => {
                s.data.update_battery();
                s.data.update_sensors();
            }
            _ => {}
        });
        if ip {
            self.ip_at = Some(Instant::now());
            crate::extip::fetch();
        }
        self.open_popup(m, anchor);
    }

    /// The popup lost focus (a click elsewhere): close it. Remember which one, because when that click
    /// was on the popup's own chip it means "close", and it reaches the chip only after this.
    pub fn popup_resigned(&mut self) {
        if let Some(m) = self.popup.open_module()
            && self.mouse_on_strip()
        {
            self.closed_by_press = Some((m, Instant::now()));
        }
        self.close_popup();
    }

    /// Whether the pointer is over the strip and a mouse button is down: a press on a chip, as opposed
    /// to Escape, the keyboard or a click elsewhere.
    fn mouse_on_strip(&self) -> bool {
        let pressed = objc2_app_kit::NSEvent::pressedMouseButtons() != 0;
        let at = objc2_app_kit::NSEvent::mouseLocation();
        pressed
            && self.bar.anchor(None).is_some_and(|r| {
                at.x >= r.origin.x && at.x <= r.origin.x + r.size.width && at.y >= r.origin.y && at.y <= r.origin.y + r.size.height
            })
    }

    pub fn close_popup(&mut self) {
        self.popup.close();
        if let Some(m) = self.outside_monitor.take() {
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&m) };
        }
    }

    fn open_popup(&mut self, m: Module, anchor: NSRect) {
        // `activate()` is only a request on macOS 14+, and the system refuses it for a click in the menu
        // bar; the older call still brings an accessory app forward, which Escape needs.
        #[allow(deprecated)]
        NSApplication::sharedApplication(self.mtm).activateIgnoringOtherApps(true);
        self.popup.show(m, anchor, height(m));
        if self.outside_monitor.is_none() {
            self.outside_monitor = watch_outside_clicks();
        }
    }

    pub fn toggle(&mut self, m: Module) {
        let Some(i) = ALL.iter().position(|&x| x == m) else { return };
        self.enabled[i] = !self.enabled[i];
        if !self.enabled.iter().any(|&e| e) {
            // Never leave zero items: the settings menu lives on them.
            self.enabled[0] = true;
        }
        for (j, &x) in ALL.iter().enumerate() {
            prefs::set_enabled(x, self.enabled[j]);
        }
        self.close_popup();
        self.bar.reset_fit();
        self.tick();
    }

    pub fn set_interval(&mut self, secs: f64) {
        if [1.0, 2.0, 5.0].contains(&secs) {
            self.interval = secs;
            prefs::set_interval(secs);
            self.start_timer();
        }
    }

    pub fn set_theme(&mut self, t: crate::theme::Theme) {
        crate::theme::set_theme(t);
        prefs::set_theme(t);
        self.bar.paint();
        self.refresh_popup();
    }

    /// Feeds this sample to the alert rules. Disk, battery and temperature count only when they were read
    /// on this tick, so a figure that was not refreshed never trips or clears a rule.
    fn check_alerts(&mut self, disk: bool, bat: bool, sensors: bool) {
        if !self.alerts_on {
            return;
        }
        let reading = state(|s| {
            let d = &s.data;
            srstats_core::alerts::Reading {
                cpu: d.cpu.total,
                memory: if d.mem.total > 0 { d.mem.used as f32 / d.mem.total as f32 } else { 0.0 },
                disk: if disk && d.disk.total > 0 { d.disk.used as f32 / d.disk.total as f32 } else { 0.0 },
                battery: (bat && d.bat.present).then_some((d.bat.level, d.bat.plugged)),
                cpu_c: if sensors { d.sensors.cpu_c } else { None },
            }
        });
        let Some(reading) = reading else { return };
        for kind in self.alerts.check(&reading) {
            let (title, body) = srstats_core::alerts::message(kind, &reading);
            crate::notify::post(&format!("srstats.{kind:?}"), title, &body);
        }
    }

    pub fn set_alerts(&mut self, on: bool) {
        self.alerts_on = on;
        prefs::set_alerts(on);
        if on {
            crate::notify::request_permission();
        }
    }

    pub fn first_chip(&self) -> Option<Module> {
        self.popup.open_module().or_else(|| ALL.iter().zip(self.enabled).find(|(_, on)| *on).map(|(m, _)| *m))
    }

    pub fn refresh_popup(&self) {
        if let Some(m) = self.popup.open_module() {
            self.popup.refresh(height(m));
        }
    }
}
