//! Images of text drawn with Core Text: what Vision is tested on, and the demo image of
//! `--tool-demo` (no screen capture needed).

use std::ffi::c_void;

use clicke_core::image::Bitmap;
use objc2_core_foundation::{CFAttributedString, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, kCGColorSpaceSRGB};
use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName};

/// A white image with black Helvetica runs (`text`, x, y from the top, point size), 1 px per
/// point. `None` if Core Graphics refuses the size.
pub fn render(size: (usize, usize), runs: &[(&str, f64, f64, f64)]) -> Option<Bitmap> {
    let (w, h) = size;
    let mut pixels = vec![255u8; w.checked_mul(h)?.checked_mul(4)?];
    // SAFETY: valid static name.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: `pixels` holds w*h*4 bytes, outlives the context, rows are w*4 bytes.
    let ctx: CFRetained<CGContext> =
        unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast::<c_void>(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
    for (text, x, y, points) in runs {
        // SAFETY: a valid font name, no matrix.
        let font = unsafe { CTFont::with_name(&CFString::from_str("Helvetica"), *points, std::ptr::null()) };
        // SAFETY: valid static attribute name.
        let key: &CFString = unsafe { kCTFontAttributeName };
        let font_value: &CFType = font.as_ref();
        let attributes = CFDictionary::<CFString, CFType>::from_slices(&[key], &[font_value]);
        // SAFETY: a CFString and a dictionary of Core Text attributes.
        let string = unsafe { CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(attributes.as_opaque())) }?;
        // SAFETY: a valid attributed string.
        let line = unsafe { CTLine::with_attributed_string(&string) };
        // Core Graphics counts y from the bottom; the baseline sits about 0.8 em under the top.
        CGContext::set_text_position(Some(&ctx), *x, h as f64 - y - points * 0.8);
        // SAFETY: drawing into a live bitmap context.
        unsafe { line.draw(&ctx) };
    }
    drop(ctx);
    Bitmap::new(w as u32, h as u32, 1.0, pixels)
}
