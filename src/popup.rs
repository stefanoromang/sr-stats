//! The popup: one borderless panel reused for every module. Its view draws the open module from `State`.
use crate::modules::{Module, POPUP_W};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSResponder, NSScreen, NSView, NSWindowCollectionBehavior,
    NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{NSNotification, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::Cell;

pub struct ViewIvars {
    module: Cell<Option<Module>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewIvars]
    pub struct PopupView;

    impl PopupView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }


        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            let p = self.convertPoint_fromView(e.locationInWindow(), None);
            if let Some(m) = self.ivars().module.get() {
                crate::actions::popup_click(self, m, p.x, p.y, self.frame().size.height);
            }
        }
    }
);

impl PopupView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewIvars { module: Cell::new(None) });
        unsafe { msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(POPUP_W, 100.0))] }
    }
}

define_class!(
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct PopupDelegate;

    unsafe impl NSObjectProtocol for PopupDelegate {}

    unsafe impl NSWindowDelegate for PopupDelegate {
        #[unsafe(method(windowDidResignKey:))]
        fn did_resign_key(&self, _n: &NSNotification) {
            crate::app::with(|a| a.popup_resigned());
        }
    }
);

impl PopupDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

// A borderless panel that can still become key (so Escape and outside clicks close it).
define_class!(
    #[unsafe(super(objc2_app_kit::NSWindow, NSResponder, objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct PopupPanel;

    impl PopupPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(cancelOperation:))]
        fn cancel(&self, _sender: Option<&objc2::runtime::AnyObject>) {
            crate::app::with(|a| a.close_popup());
        }
    }
);

pub struct Popup {
    panel: Retained<PopupPanel>,
    view: Retained<PopupView>,
    _delegate: Retained<PopupDelegate>,
    /// Screen rect the open popup hangs from.
    anchor: std::cell::Cell<Option<NSRect>>,
}

impl Popup {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let style = NSWindowStyleMask::Borderless;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(POPUP_W, 100.0));
        let panel: Retained<PopupPanel> = unsafe {
            msg_send![super(PopupPanel::alloc(mtm).set_ivars(())), initWithContentRect: frame, styleMask: style, backing: NSBackingStoreType::Buffered, defer: true]
        };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setLevel(objc2_app_kit::NSPopUpMenuWindowLevel);
        panel.setHidesOnDeactivate(false);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Transient
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        unsafe { panel.setReleasedWhenClosed(false) };
        let view = PopupView::new(mtm);
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        let delegate = PopupDelegate::new(mtm);
        panel.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Self { panel, view, _delegate: delegate, anchor: std::cell::Cell::new(None) }
    }

    /// The module whose popup is on screen, if any.
    pub fn open_module(&self) -> Option<Module> {
        if self.panel.isVisible() { self.view.ivars().module.get() } else { None }
    }

    /// Opens under `anchor` (the status item's screen rect), clamped to the screen.
    /// Paints the open module into the view's layer (see canvas.rs for why it is not drawRect:).
    fn paint(&self, height: f64) {
        let Some(m) = self.view.ivars().module.get() else { return };
        let scale = self.panel.backingScaleFactor().max(1.0);
        let mut spoken = Vec::new();
        crate::canvas::paint(&self.view, NSSize::new(POPUP_W, height), scale, || {
            spoken = crate::state(|s| crate::modules::draw_with_speech(m, s)).unwrap_or_default();
        });
        let role = unsafe { objc2_app_kit::NSAccessibilityStaticTextRole };
        let items: Vec<_> = spoken
            .into_iter()
            .map(|(y, h, line)| (role, NSRect::new(NSPoint::new(0.0, y), NSSize::new(POPUP_W, h)), line))
            .collect();
        crate::a11y::set_children(&self.view, &items);
    }

    pub fn anchor(&self) -> Option<NSRect> {
        self.anchor.get()
    }

    pub fn show(&self, m: Module, anchor: NSRect, height: f64) {
        self.view.ivars().module.set(Some(m));
        self.anchor.set(Some(anchor));
        let screen = self.panel.screen().or_else(|| NSScreen::mainScreen(self.panel.mtm()));
        let vis = screen.map_or(anchor, |s| s.visibleFrame());
        let mut x = anchor.origin.x + anchor.size.width / 2.0 - POPUP_W / 2.0;
        x = x.clamp(vis.origin.x + 6.0, vis.origin.x + vis.size.width - POPUP_W - 6.0);
        let y = anchor.origin.y - height - 6.0;
        self.panel.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(POPUP_W, height)), false);
        self.paint(height);
        self.panel.makeKeyAndOrderFront(None);
    }

    /// Redraws in place; resizes (keeping the top edge) if the module's height changed.
    pub fn refresh(&self, height: f64) {
        let f = self.panel.frame();
        if (f.size.height - height).abs() > 0.5 {
            let top = f.origin.y + f.size.height;
            self.panel.setFrame_display(NSRect::new(NSPoint::new(f.origin.x, top - height), NSSize::new(POPUP_W, height)), false);
        }
        self.paint(height);
    }

    pub fn close(&self) {
        if self.view.ivars().module.take().is_some() {
            self.panel.orderOut(None);
            crate::trim_memory();
        }
    }
}
