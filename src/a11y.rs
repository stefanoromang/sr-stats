//! VoiceOver for views drawn as pictures: one accessibility element per chip or line, placed over its
//! rectangle in the view, so VoiceOver can read each figure and press each chip.
use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSAccessibility, NSAccessibilityElement, NSAccessibilityRole, NSView};
use objc2_foundation::{NSArray, NSRect, NSString};

/// Replaces `view`'s accessibility children with one element per (role, frame in view points, label).
/// Frames are in the view's own coordinates, top-left origin (the views are drawn flipped).
pub fn set_children(view: &NSView, items: &[(&NSAccessibilityRole, NSRect, String)]) {
    let h = view.bounds().size.height;
    let parent: &AnyObject = view.as_ref();
    let elements: Vec<Retained<AnyObject>> = items
        .iter()
        .map(|(role, r, label)| {
            // NSAccessibilityElement frames are bottom-left, in the parent's space.
            let frame = NSRect::new(objc2_foundation::NSPoint::new(r.origin.x, h - r.origin.y - r.size.height), r.size);
            unsafe {
                NSAccessibilityElement::accessibilityElementWithRole_frame_label_parent(
                    role,
                    frame,
                    Some(&NSString::from_str(label)),
                    Some(parent),
                )
            }
        })
        .collect();
    let refs: Vec<&AnyObject> = elements.iter().map(|e| &**e).collect();
    let array = NSArray::from_slice(&refs);
    unsafe { view.setAccessibilityChildren(Some(&array)) };
}

/// A chip as VoiceOver sees it: a button labelled with its figure; pressing it opens the chip's panel.
pub struct ChipIvars {
    module: crate::modules::Module,
}

objc2::define_class!(
    #[unsafe(super(NSAccessibilityElement, objc2_foundation::NSObject))]
    #[thread_kind = objc2::MainThreadOnly]
    #[ivars = ChipIvars]
    pub struct ChipElement;

    impl ChipElement {
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            crate::bar::open_from_accessibility(self.ivars().module);
            true
        }

        #[unsafe(method(isAccessibilityElement))]
        fn is_element(&self) -> bool {
            true
        }
    }
);

impl ChipElement {
    /// `frame`: the chip's rect in `view` (top-left origin points).
    pub fn new(view: &NSView, module: crate::modules::Module, frame: NSRect, label: &str) -> Retained<Self> {
        use objc2::MainThreadOnly;
        let mtm = objc2::MainThreadMarker::from(view);
        let this = Self::alloc(mtm).set_ivars(ChipIvars { module });
        let e: Retained<Self> = unsafe { objc2::msg_send![super(this), init] };
        let h = view.bounds().size.height;
        e.setAccessibilityFrameInParentSpace(NSRect::new(
            objc2_foundation::NSPoint::new(frame.origin.x, h - frame.origin.y - frame.size.height),
            frame.size,
        ));
        e.setAccessibilityRole(Some(unsafe { objc2_app_kit::NSAccessibilityButtonRole }));
        e.setAccessibilityLabel(Some(&NSString::from_str(label)));
        unsafe { e.setAccessibilityParent(Some(view.as_ref())) };
        e
    }
}

/// Sets the chip buttons as `view`'s accessibility children.
pub fn set_chips(view: &NSView, chips: &[(crate::modules::Module, NSRect, String)]) {
    let elements: Vec<Retained<ChipElement>> = chips.iter().map(|(m, r, l)| ChipElement::new(view, *m, *r, l)).collect();
    let refs: Vec<&AnyObject> = elements.iter().map(|e| e.as_ref() as &AnyObject).collect();
    unsafe { view.setAccessibilityChildren(Some(&NSArray::from_slice(&refs))) };
}
