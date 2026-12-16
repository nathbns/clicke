//! Image files ↔ [`Bitmap`] through ImageIO: every format macOS reads (PNG, JPEG, HEIC, TIFF,
//! WebP, GIF…), EXIF orientation applied, Retina DPI kept (a 144-DPI PNG is a 2× bitmap).

use std::ffi::c_void;

use clicke_core::image::Bitmap;
use clicke_core::style::ExportFormat;
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGDataProvider, CGImage, CGImageAlphaInfo, CGBitmapInfo, CGColorRenderingIntent, kCGColorSpaceSRGB};
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality, kCGImagePropertyDPIHeight, kCGImagePropertyDPIWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize,
};

/// The largest side a decoded image may have (bigger images are scaled down, as the Swift
/// editor bounded them).
pub const MAX_PIXEL_SIZE: u32 = 16_384;

/// Why an image couldn't be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// Not an image ImageIO can read.
    NotAnImage,
    /// Decoding or encoding failed.
    Failed,
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ImageError::NotAnImage => "not an image",
            ImageError::Failed => "image processing failed",
        })
    }
}

impl std::error::Error for ImageError {}

fn dict(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<&CFString> = pairs.iter().map(|(k, _)| *k).collect();
    let values: Vec<&CFType> = pairs.iter().map(|(_, v)| *v).collect();
    CFDictionary::from_slices(&keys, &values)
}

/// Whether the bytes are an image ImageIO can read (type and header only).
pub fn is_image_data(bytes: &[u8]) -> bool {
    let data = CFData::from_bytes(bytes);
    // SAFETY: valid CFData, no options.
    unsafe { CGImageSource::with_data(&data, None).is_some_and(|s| s.r#type().is_some() && s.count() > 0) }
}

/// Decodes an image file's bytes.
pub fn decode(bytes: &[u8]) -> Result<Bitmap, ImageError> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: valid CFData, no options.
    let source = unsafe { CGImageSource::with_data(&data, None) }.ok_or(ImageError::NotAnImage)?;
    // SAFETY: `source` is a valid image source.
    if unsafe { source.count() } == 0 {
        return Err(ImageError::NotAnImage);
    }
    // SAFETY: `source` is valid and has an image at its primary index.
    let index = unsafe { source.primary_image_index() };
    let scale = dpi_scale(&source, index);
    let max = CFNumber::new_i64(MAX_PIXEL_SIZE as i64);
    // The "thumbnail" path applies the EXIF orientation and bounds the size in one go.
    let options = dict(&[
        // SAFETY: ImageIO's constant keys are valid statics.
        (unsafe { kCGImageSourceCreateThumbnailFromImageAlways }, CFBoolean::new(true)),
        (unsafe { kCGImageSourceCreateThumbnailWithTransform }, CFBoolean::new(true)),
        (unsafe { kCGImageSourceShouldCacheImmediately }, CFBoolean::new(true)),
        (unsafe { kCGImageSourceThumbnailMaxPixelSize }, &max),
    ]);
    // SAFETY: valid source and options dictionary.
    let image = unsafe { source.thumbnail_at_index(index, Some(options.as_ref())) }.ok_or(ImageError::Failed)?;
    from_cg_image(&image, scale).ok_or(ImageError::Failed)
}

/// Decodes the image file at `path`.
pub fn decode_file(path: &std::path::Path) -> Result<Bitmap, ImageError> {
    let bytes = std::fs::read(path).map_err(|_| ImageError::NotAnImage)?;
    decode(&bytes)
}

fn dpi_scale(source: &CGImageSource, index: usize) -> f64 {
    // SAFETY: valid source and index.
    let Some(props) = (unsafe { source.properties_at_index(index, None) }) else { return 1.0 };
    // SAFETY: the dictionary's keys are CFStrings and values CF objects.
    let props: &CFDictionary<CFString, CFType> = unsafe { props.cast_unchecked() };
    // SAFETY: valid static key.
    let dpi = props.get(unsafe { kCGImagePropertyDPIWidth }).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_f64()));
    match dpi {
        Some(d) if d >= 72.0 => (d / 72.0).round().clamp(1.0, 4.0),
        _ => 1.0,
    }
}

/// Draws a CGImage into straight-alpha sRGB RGBA bytes.
pub fn from_cg_image(image: &CGImage, scale: f64) -> Option<Bitmap> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if w == 0 || h == 0 {
        return None;
    }
    let mut pixels = vec![0u8; w * h * 4];
    // SAFETY: valid static name.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: `pixels` holds w*h*4 bytes, outlives the context, rows are w*4 bytes.
    let ctx: CFRetained<CGContext> = unsafe { CGBitmapContextCreate(pixels.as_mut_ptr().cast::<c_void>(), w, h, 8, w * 4, Some(&space), info) }?;
    CGContext::draw_image(Some(&ctx), CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } }, Some(image));
    drop(ctx);
    unpremultiply(&mut pixels);
    Bitmap::new(w as u32, h as u32, scale, pixels)
}

/// A CGImage of the bitmap (straight alpha, sRGB).
pub fn to_cg_image(bitmap: &Bitmap) -> Option<CFRetained<CGImage>> {
    let data = CFData::from_bytes(&bitmap.rgba);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    // SAFETY: valid static name.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let opaque = bitmap.rgba.chunks_exact(4).all(|p| p[3] == 255);
    let alpha = if opaque { CGImageAlphaInfo::NoneSkipLast } else { CGImageAlphaInfo::Last };
    let info = CGBitmapInfo(alpha.0);
    let (w, h) = (bitmap.width as usize, bitmap.height as usize);
    // SAFETY: the provider holds w*h*4 bytes laid out as described.
    unsafe { CGImage::new(w, h, 8, 32, w * 4, Some(&space), info, Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault) }
}

/// Encodes PNG (with alpha) or JPEG (flattened on white) at `quality` 0…1, writing the Retina
/// DPI (72 × scale) so the file opens at its point size.
pub fn encode(bitmap: &Bitmap, format: ExportFormat, quality: f64) -> Result<Vec<u8>, ImageError> {
    let flattened;
    let source = if format == ExportFormat::Jpeg && bitmap.rgba.chunks_exact(4).any(|p| p[3] != 255) {
        flattened = flatten_on_white(bitmap);
        &flattened
    } else {
        bitmap
    };
    let image = to_cg_image(source).ok_or(ImageError::Failed)?;
    let out = CFMutableData::new(None, 0).ok_or(ImageError::Failed)?;
    let uti = CFString::from_str(match format {
        ExportFormat::Png => "public.png",
        ExportFormat::Jpeg => "public.jpeg",
    });
    // SAFETY: valid data, type and count.
    let dest = unsafe { CGImageDestination::with_data(&out, &uti, 1, None) }.ok_or(ImageError::Failed)?;
    let dpi = CFNumber::new_f64(72.0 * bitmap.scale);
    let q = CFNumber::new_f64(quality.clamp(0.0, 1.0));
    // SAFETY: valid static keys.
    let mut pairs: Vec<(&CFString, &CFType)> = vec![(unsafe { kCGImagePropertyDPIWidth }, &dpi), (unsafe { kCGImagePropertyDPIHeight }, &dpi)];
    if format == ExportFormat::Jpeg {
        // SAFETY: valid static key.
        pairs.push((unsafe { kCGImageDestinationLossyCompressionQuality }, &q));
    }
    let props = dict(&pairs);
    // SAFETY: valid destination, image and properties.
    let ok = unsafe {
        dest.add_image(&image, Some(props.as_ref()));
        dest.finalize()
    };
    if !ok {
        return Err(ImageError::Failed);
    }
    Ok(out.to_vec())
}

/// TIFF bytes for the clipboard (apps that don't read PNG), `None` if encoding failed.
pub fn to_tiff(bitmap: &Bitmap) -> Option<Vec<u8>> {
    let image = to_cg_image(bitmap)?;
    let out = CFMutableData::new(None, 0)?;
    // SAFETY: valid data, type and count.
    let dest = unsafe { CGImageDestination::with_data(&out, &CFString::from_str("public.tiff"), 1, None) }?;
    // SAFETY: valid destination and image.
    let ok = unsafe {
        dest.add_image(&image, None);
        dest.finalize()
    };
    ok.then(|| out.to_vec())
}

/// Encodes and writes atomically (temporary file, then rename).
pub fn write(bitmap: &Bitmap, format: ExportFormat, quality: f64, path: &std::path::Path) -> std::io::Result<()> {
    let bytes = encode(bitmap, format, quality).map_err(std::io::Error::other)?;
    let tmp = path.with_extension(format!("{}.tmp", format.extension()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn unpremultiply(px: &mut [u8]) {
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

fn flatten_on_white(bitmap: &Bitmap) -> Bitmap {
    let mut out = bitmap.rgba.to_vec();
    for p in out.chunks_exact_mut(4) {
        let a = p[3] as u32;
        for c in &mut p[..3] {
            *c = ((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
    Bitmap { rgba: out.into(), ..bitmap.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bitmap {
        let mut px = Vec::new();
        for y in 0..6u8 {
            for x in 0..8u8 {
                px.extend_from_slice(&[x * 30, y * 40, 200, if x == 0 { 128 } else { 255 }]);
            }
        }
        Bitmap::new(8, 6, 2.0, px).unwrap()
    }

    #[test]
    fn png_round_trip_keeps_pixels_and_scale() {
        let b = sample();
        let png = encode(&b, ExportFormat::Png, 1.0).unwrap();
        assert!(is_image_data(&png));
        let back = decode(&png).unwrap();
        assert_eq!((back.width, back.height, back.scale), (8, 6, 2.0));
        let (a, z) = (b.pixel(3, 2), back.pixel(3, 2));
        assert!(a.iter().zip(z).all(|(p, q)| p.abs_diff(q) <= 1), "{a:?} vs {z:?}");
        assert_eq!(back.pixel(0, 0)[3], 128);
    }

    #[test]
    fn jpeg_is_opaque() {
        let jpg = encode(&sample(), ExportFormat::Jpeg, 0.9).unwrap();
        let back = decode(&jpg).unwrap();
        assert_eq!(back.pixel(0, 0)[3], 255);
    }

    #[test]
    fn rejects_non_images() {
        assert!(!is_image_data(b"hello"));
        assert_eq!(decode(b"hello"), Err(ImageError::NotAnImage));
    }
}
