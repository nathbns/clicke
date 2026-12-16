//! Turns image files and image data into layer bitmaps without ever decoding an unbounded image
//! (`ImageImport.swift`): the pixel size and DPI are read first (headers), then the image is
//! decoded at most `bounded_longest_side` pixels wide, and absurd sizes are refused.
//!
//! Not ported yet: vector images (PDF, SVG, EPS), which the Swift app rasterized through
//! `NSImage` at 2× (at most 4096 px): ImageIO doesn't read them, so they're refused as unreadable.

use std::path::Path;

use clicke_core::document::import::{ImportError, bounded_longest_side, check_source_size, clamped_density, fitted_density};
use clicke_core::image::Bitmap;
use clicke_core::raster;
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFString, CFType};
use objc2_image_io::{
    CGImageSource, kCGImagePropertyDPIWidth, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize,
};

use crate::imageio;

/// Decodes encoded image data (PNG, JPEG, HEIC, TIFF…) as a layer. Synchronous: off the UI thread.
pub fn load(bytes: &[u8]) -> Result<Bitmap, ImportError> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: valid CFData, no options.
    let source = unsafe { CGImageSource::with_data(&data, None) }.ok_or(ImportError::Unreadable)?;
    // SAFETY: valid source.
    if unsafe { source.count() } == 0 {
        return Err(ImportError::Unreadable);
    }
    // SAFETY: valid source; ImageIO returns None for a missing index.
    let props = unsafe { source.properties_at_index(0, None) }.ok_or(ImportError::Unreadable)?;
    // SAFETY: the properties dictionary's keys are CFStrings and its values CF objects.
    let props: &CFDictionary<CFString, CFType> = unsafe { props.cast_unchecked() };
    let number = |key: &CFString| props.get(key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_f64()));
    // SAFETY: ImageIO's constant keys are valid statics.
    let (width, height, orientation, dpi) = unsafe {
        (number(kCGImagePropertyPixelWidth), number(kCGImagePropertyPixelHeight), number(kCGImagePropertyOrientation), number(kCGImagePropertyDPIWidth))
    };
    let (Some(width), Some(height)) = (width, height) else { return Err(ImportError::Unreadable) };
    if width < 1.0 || height < 1.0 {
        return Err(ImportError::Unreadable);
    }
    let (width, height) = (width as u32, height as u32);
    check_source_size(width, height)?;
    // Orientations 5–8 swap width and height (the decoded image is rotated upright).
    let pixels = if orientation.unwrap_or(1.0) >= 5.0 { [height, width] } else { [width, height] };
    let density = clamped_density(dpi.unwrap_or(72.0) / 72.0);
    let point_size = [pixels[0] as f64 / density, pixels[1] as f64 / density];
    let max = CFNumber::new_i64(bounded_longest_side(pixels[0], pixels[1]) as i64);
    // The thumbnail API decodes straight to the bounded size and applies the EXIF orientation.
    // SAFETY: ImageIO's constant keys are valid statics.
    let options = unsafe {
        thumbnail_options(&[
            (kCGImageSourceThumbnailMaxPixelSize, &max),
            (kCGImageSourceCreateThumbnailFromImageAlways, CFBoolean::new(true)),
            (kCGImageSourceCreateThumbnailWithTransform, CFBoolean::new(true)),
            (kCGImageSourceShouldCacheImmediately, CFBoolean::new(true)),
        ])
    };
    // SAFETY: valid source, index 0 exists, valid options.
    let image = unsafe { source.thumbnail_at_index(0, Some(options.as_ref())) }.ok_or(ImportError::Unreadable)?;
    let decoded = imageio::from_cg_image(&image, 1.0).ok_or(ImportError::Unreadable)?;
    let scale = fitted_density(point_size, [decoded.width, decoded.height]);
    Bitmap::new(decoded.width, decoded.height, scale, decoded.rgba).ok_or(ImportError::Unreadable)
}

/// A thumbnail options dictionary.
pub(crate) fn thumbnail_options(pairs: &[(&CFString, &CFType)]) -> objc2_core_foundation::CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<&CFString> = pairs.iter().map(|(k, _)| *k).collect();
    let values: Vec<&CFType> = pairs.iter().map(|(_, v)| *v).collect();
    CFDictionary::from_slices(&keys, &values)
}

/// Decodes an image file as a layer. Synchronous: off the UI thread.
pub fn load_file(path: &Path) -> Result<Bitmap, ImportError> {
    let bytes = std::fs::read(path).map_err(|_| ImportError::Unreadable)?;
    load(&bytes)
}

/// A bitmap already in memory (a capture, the clipboard's image) within the layer limits:
/// downsampled if it's above them, keeping its point size. Synchronous for large images.
pub fn prepare(bitmap: Bitmap) -> Result<Bitmap, ImportError> {
    check_source_size(bitmap.width, bitmap.height)?;
    let limit = bounded_longest_side(bitmap.width, bitmap.height);
    if limit >= bitmap.width.max(bitmap.height) {
        return Ok(bitmap);
    }
    let point_size = bitmap.point_size();
    let small = raster::downsample(&bitmap, limit).ok_or(ImportError::Unreadable)?;
    let scale = fitted_density(point_size, [small.width, small.height]);
    Bitmap::new(small.width, small.height, scale, small.rgba).ok_or(ImportError::Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clicke_core::style::ExportFormat;

    #[test]
    fn loads_with_density_from_dpi() {
        let mut px = Vec::new();
        for i in 0..(40 * 20) {
            px.extend_from_slice(&[(i % 255) as u8, 10, 20, 255]);
        }
        let bitmap = Bitmap::new(40, 20, 2.0, px).unwrap();
        let png = imageio::encode(&bitmap, ExportFormat::Png, 1.0).unwrap();
        let layer = load(&png).unwrap();
        assert_eq!((layer.width, layer.height), (40, 20));
        assert_eq!(layer.scale, 2.0);
        assert_eq!(layer.point_size(), [20.0, 10.0]);
        assert_eq!(load(b"nope"), Err(ImportError::Unreadable));
    }

    #[test]
    fn prepare_keeps_small_bitmaps() {
        let bitmap = Bitmap::new(4, 4, 2.0, vec![1u8; 64]).unwrap();
        assert_eq!(prepare(bitmap.clone()).unwrap(), bitmap);
    }
}
