//! Offscreen drawing. On macOS 27 a window whose view overrides `drawRect:` makes AppKit allocate about
//! 185 MB of GPU drawing buffers while it is on screen. Drawing into our own bitmap and handing the image
//! to a plain layer-backed view costs only the bitmap (300 × 600 pt at 2× ≈ 2.9 MB).
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSView};
use objc2_foundation::NSSize;

/// Draws with `f` into a fresh bitmap of `size` points at `scale`, in flipped coordinates (y grows down),
/// and sets it as `view`'s layer contents.
pub fn paint(view: &NSView, size: NSSize, scale: f64, f: impl FnOnce()) {
    let (pw, ph) = ((size.width * scale).ceil() as isize, (size.height * scale).ceil() as isize);
    if pw <= 0 || ph <= 0 {
        return;
    }
    let Some(rep) = (unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            pw,
            ph,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }) else {
        return;
    };
    rep.setSize(size);
    let Some(bitmap) = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep) else { return };
    // Same CGContext, flipped (top-left origin, as in a flipped view; text is drawn upright).
    let cg = bitmap.CGContext();
    objc2_core_graphics::CGContext::translate_ctm(Some(&cg), 0.0, size.height);
    objc2_core_graphics::CGContext::scale_ctm(Some(&cg), 1.0, -1.0);
    let ctx = NSGraphicsContext::graphicsContextWithCGContext_flipped(&cg, true);
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    f();
    ctx.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    if let (Some(layer), Some(img)) = (view.layer(), rep.CGImage()) {
        layer.setContentsScale(scale);
        unsafe { layer.setContents(Some(&*(Retained::as_ptr(&img) as *const AnyObject))) };
    }
}
