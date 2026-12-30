//! Offscreen drawing. On macOS 27 a window whose view overrides `drawRect:` makes AppKit allocate about
//! 185 MB of GPU drawing buffers while it is on screen. Drawing into our own bitmap and handing the image
//! to a plain layer-backed view costs only the bitmap (300 × 600 pt at 2× ≈ 2.9 MB).
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSView};
use objc2_foundation::NSSize;

/// Draws with `f` into a bitmap of `size` points at `scale` (flipped, as `paint`) and writes it as PNG.
/// Used by `--screenshots` to render panels for the README without capturing the screen.
pub fn render_png(path: &std::path::Path, size: NSSize, scale: f64, f: impl FnOnce()) -> bool {
    let Some(rep) = bitmap(size, scale, f) else { return false };
    let props = objc2_foundation::NSDictionary::new();
    let png = unsafe { rep.representationUsingType_properties(objc2_app_kit::NSBitmapImageFileType::PNG, &props) };
    png.is_some_and(|d| std::fs::write(path, d.to_vec()).is_ok())
}

fn bitmap(size: NSSize, scale: f64, f: impl FnOnce()) -> Option<Retained<NSBitmapImageRep>> {
    let (pw, ph) = ((size.width * scale).ceil() as isize, (size.height * scale).ceil() as isize);
    if pw <= 0 || ph <= 0 {
        return None;
    }
    let rep = unsafe {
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
    }?;
    rep.setSize(size);
    let bitmap = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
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
    Some(rep)
}

/// Draws with `f` into a fresh bitmap of `size` points at `scale`, in flipped coordinates (y grows down),
/// and sets it as `view`'s layer contents.
pub fn paint(view: &NSView, size: NSSize, scale: f64, f: impl FnOnce()) {
    let Some(rep) = bitmap(size, scale, f) else { return };
    if let (Some(layer), Some(img)) = (view.layer(), rep.CGImage()) {
        layer.setContentsScale(scale);
        unsafe { layer.setContents(Some(&*(Retained::as_ptr(&img) as *const AnyObject))) };
    }
}
