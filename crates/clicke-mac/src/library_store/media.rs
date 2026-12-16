//! What the history needs from its files (`LibraryMedia`): thumbnails, sizes and durations,
//! read through ImageIO without decoding a full-resolution bitmap it doesn't need. Blocking: run
//! off the UI thread.

use std::path::Path;

use clicke_core::image::Bitmap;
use clicke_core::library::{ItemKind, Size};
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::NSString;
use objc2_image_io::{
    CGImageDestination, CGImageSource, kCGImageDestinationLossyCompressionQuality, kCGImagePropertyDPIHeight, kCGImagePropertyDPIWidth,
    kCGImagePropertyGIFDelayTime, kCGImagePropertyGIFDictionary, kCGImagePropertyGIFUnclampedDelayTime, kCGImagePropertyOrientation,
    kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth, kCGImageSourceCreateThumbnailFromImageAlways,
    kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCache, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize,
};
use objc2_uniform_type_identifiers::{UTType, UTTypeGIF, UTTypeImage, UTTypeMovie, UTTypeVideo};

use crate::imageio;

/// Longest side of a thumbnail, in pixels (a 300 pt card on Retina).
pub const THUMBNAIL_MAX_PIXEL_SIZE: u32 = 640;
/// Images longer than this ratio (scrolling captures) get a thumbnail of their beginning,
/// `THUMBNAIL_CROPPED_SHORT_SIDE` pixels wide, instead of a thin strip.
pub const THUMBNAIL_MAX_ASPECT_RATIO: f64 = 2.4;
pub const THUMBNAIL_CROPPED_SHORT_SIDE: u32 = 480;

fn dict(pairs: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<&CFString> = pairs.iter().map(|(k, _)| *k).collect();
    let values: Vec<&CFType> = pairs.iter().map(|(_, v)| *v).collect();
    CFDictionary::from_slices(&keys, &values)
}

fn source(bytes: &[u8]) -> Option<CFRetained<CGImageSource>> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: a valid static key and value.
    let options = dict(&[(unsafe { kCGImageSourceShouldCache }, CFBoolean::new(false))]);
    // SAFETY: valid CFData and options dictionary.
    let source = unsafe { CGImageSource::with_data(&data, Some(options.as_ref())) }?;
    // SAFETY: `source` is a valid image source.
    (unsafe { source.count() } > 0).then_some(source)
}

/// The properties of the image at `index`, as a dictionary of CF values.
fn properties(source: &CGImageSource, index: usize) -> Option<CFRetained<CFDictionary<CFString, CFType>>> {
    // SAFETY: valid source; an index past the end returns `None`.
    let props = unsafe { source.properties_at_index(index, None) }?;
    // SAFETY: ImageIO's property dictionaries have CFString keys and CF values.
    Some(unsafe { CFRetained::cast_unchecked(props) })
}

fn number(props: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<f64> {
    props.get(key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_f64()))
}

/// The pixel size written in the image's header (a quarter-turned orientation swaps it).
fn pixel_size_of(source: &CGImageSource) -> Option<Size> {
    let props = properties(source, 0)?;
    // SAFETY: valid static keys.
    let (width, height) = unsafe { (number(&props, kCGImagePropertyPixelWidth)?, number(&props, kCGImagePropertyPixelHeight)?) };
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    // SAFETY: valid static key.
    let orientation = unsafe { number(&props, kCGImagePropertyOrientation) }.unwrap_or(1.0);
    Some(if orientation >= 5.0 { Size::new(height, width) } else { Size::new(width, height) })
}

/// The pixel size written in an image's header.
pub fn pixel_size_of_data(bytes: &[u8]) -> Option<Size> {
    let source = source(bytes)?;
    pixel_size_of(&source)
}

/// What an image file says about itself: pixel size, point size (from its DPI) and, for an
/// animated GIF, its duration. Nothing is decoded.
pub fn image_info(path: &Path) -> Option<(Size, Size, Option<f64>)> {
    let bytes = std::fs::read(path).ok()?;
    let source = source(&bytes)?;
    let props = properties(&source, 0)?;
    let pixel_size = pixel_size_of(&source)?;
    // SAFETY: valid static keys.
    let dpi = |key| number(&props, key).filter(|d| *d > 0.0).unwrap_or(72.0);
    let (dpi_x, dpi_y) = unsafe { (dpi(kCGImagePropertyDPIWidth), dpi(kCGImagePropertyDPIHeight)) };
    let point_size = Size::new(pixel_size.width * 72.0 / dpi_x, pixel_size.height * 72.0 / dpi_y);
    // SAFETY: valid source.
    let frames = unsafe { source.count() };
    if frames <= 1 {
        return Some((pixel_size, point_size, None));
    }
    let mut duration = 0.0;
    for index in 0..frames {
        let gif = properties(&source, index).and_then(|frame| {
            // SAFETY: valid static key.
            let gif = frame.get(unsafe { kCGImagePropertyGIFDictionary })?.downcast::<CFDictionary>().ok()?;
            // SAFETY: the GIF properties are a dictionary of CFString keys and CF values too.
            Some(unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(gif) })
        });
        // SAFETY: valid static keys.
        let delay = gif.as_ref().and_then(|g| unsafe {
            number(g, kCGImagePropertyGIFUnclampedDelayTime).filter(|d| *d > 0.0).or_else(|| number(g, kCGImagePropertyGIFDelayTime))
        });
        duration += delay.unwrap_or(0.1);
    }
    Some((pixel_size, point_size, Some(duration)))
}

/// The kind of item a file is, from its extension; `None` for files the history doesn't hold.
pub fn kind_of_file(path: &Path) -> Option<ItemKind> {
    let extension = path.extension()?.to_str()?.to_lowercase();
    let Some(uti) = UTType::typeWithFilenameExtension(&NSString::from_str(&extension)) else { return ItemKind::of_extension(&extension) };
    // SAFETY: valid statics exported by UniformTypeIdentifiers.
    let (gif, movie, video, image) = unsafe { (UTTypeGIF, UTTypeMovie, UTTypeVideo, UTTypeImage) };
    if uti.conformsToType(gif) {
        Some(ItemKind::Gif)
    } else if uti.conformsToType(movie) || uti.conformsToType(video) {
        Some(ItemKind::Recording)
    } else if uti.conformsToType(image) {
        Some(ItemKind::Screenshot)
    } else {
        None
    }
}

// MARK: - Thumbnails

/// The part of a `width` × `height` image a thumbnail keeps when it's too elongated: its top (or
/// left) part, no longer than `THUMBNAIL_MAX_ASPECT_RATIO` (`[x, y, w, h]`); `None` to keep it all.
pub fn beginning_crop(width: u32, height: u32) -> Option<[u32; 4]> {
    let (w, h) = (f64::from(width), f64::from(height));
    if h > w * THUMBNAIL_MAX_ASPECT_RATIO {
        Some([0, 0, width, (w * THUMBNAIL_MAX_ASPECT_RATIO).round() as u32])
    } else if w > h * THUMBNAIL_MAX_ASPECT_RATIO {
        Some([0, 0, (h * THUMBNAIL_MAX_ASPECT_RATIO).round() as u32, height])
    } else {
        None
    }
}

/// The beginning of an elongated image, as a bitmap of its own.
pub fn cropped_to_beginning(bitmap: &Bitmap) -> Bitmap {
    beginning_crop(bitmap.width, bitmap.height).and_then(|rect| bitmap.cropped(rect)).unwrap_or_else(|| bitmap.clone())
}

/// Whether an image of this size gets a cropped thumbnail.
pub fn is_elongated(size: Size) -> bool {
    let short = size.width.min(size.height);
    short > 0.0 && size.width.max(size.height) / short > THUMBNAIL_MAX_ASPECT_RATIO
}

/// A thumbnail (≈ 640 px on its longest side; the beginning of a very long capture) of encoded
/// image data (the first frame of a GIF).
pub fn thumbnail_of_data(bytes: &[u8]) -> Option<Bitmap> {
    let source = source(bytes)?;
    let size = pixel_size_of(&source).unwrap_or_default();
    let (longest, shortest) = (size.width.max(size.height), size.width.min(size.height));
    let elongated = is_elongated(size);
    // An elongated image is scaled so its short side fits the crop, then cut.
    let mut max_pixel_size = f64::from(THUMBNAIL_MAX_PIXEL_SIZE);
    if elongated {
        let scale = (f64::from(THUMBNAIL_CROPPED_SHORT_SIDE) / shortest).min(1.0);
        max_pixel_size = (longest * scale).ceil();
    }
    let max = CFNumber::new_i64(max_pixel_size.max(1.0) as i64);
    let options = dict(&[
        // SAFETY: ImageIO's constant keys are valid statics.
        (unsafe { kCGImageSourceCreateThumbnailFromImageAlways }, CFBoolean::new(true)),
        (unsafe { kCGImageSourceThumbnailMaxPixelSize }, &max),
        (unsafe { kCGImageSourceCreateThumbnailWithTransform }, CFBoolean::new(true)),
        (unsafe { kCGImageSourceShouldCacheImmediately }, CFBoolean::new(true)),
    ]);
    // SAFETY: valid source and options dictionary.
    let image = unsafe { source.thumbnail_at_index(0, Some(options.as_ref())) }?;
    let bitmap = imageio::from_cg_image(&image, 1.0)?;
    Some(if elongated { cropped_to_beginning(&bitmap) } else { bitmap })
}

/// A thumbnail of an image file.
pub fn thumbnail_of_file(path: &Path) -> Option<Bitmap> { thumbnail_of_data(&std::fs::read(path).ok()?) }

/// A thumbnail of a capture already in memory: scaled down to 640 px (elongated captures cropped
/// to their beginning first).
pub fn thumbnail_of_bitmap(bitmap: &Bitmap) -> Option<Bitmap> {
    let size = Size::new(f64::from(bitmap.width), f64::from(bitmap.height));
    if is_elongated(size) {
        let shortest = size.width.min(size.height);
        let scale = (f64::from(THUMBNAIL_CROPPED_SHORT_SIDE) / shortest).min(1.0);
        let scaled = crate::capture::thumbnail(bitmap, (size.width.max(size.height) * scale).ceil() as u32)?;
        return Some(cropped_to_beginning(&scaled));
    }
    crate::capture::thumbnail(bitmap, THUMBNAIL_MAX_PIXEL_SIZE)
}

/// The thumbnail encoded for the disk cache: HEIC (keeps transparency), else PNG.
pub fn encode_thumbnail(bitmap: &Bitmap) -> Option<Vec<u8>> { encode(bitmap, "public.heic", Some(0.72)).or_else(|| encode(bitmap, "public.png", None)) }

fn encode(bitmap: &Bitmap, uti: &str, quality: Option<f64>) -> Option<Vec<u8>> {
    let image = imageio::to_cg_image(bitmap)?;
    let out = CFMutableData::new(None, 0)?;
    // SAFETY: valid data, type and count.
    let destination = unsafe { CGImageDestination::with_data(&out, &CFString::from_str(uti), 1, None) }?;
    let q = CFNumber::new_f64(quality.unwrap_or(1.0));
    // SAFETY: valid static key.
    let props = quality.map(|_| dict(&[(unsafe { kCGImageDestinationLossyCompressionQuality }, &q)]));
    // SAFETY: valid destination, image and properties.
    let ok = unsafe {
        destination.add_image(&image, props.as_deref().map(|p| p.as_ref()));
        destination.finalize()
    };
    let bytes = out.to_vec();
    (ok && !bytes.is_empty()).then_some(bytes)
}

/// A cached thumbnail, decoded now (drawing it never decodes on the UI thread).
pub fn decode_thumbnail(path: &Path) -> Option<Bitmap> {
    let bytes = std::fs::read(path).ok()?;
    let source = source(&bytes)?;
    // SAFETY: valid static key and value.
    let options = dict(&[(unsafe { kCGImageSourceShouldCacheImmediately }, CFBoolean::new(true))]);
    // SAFETY: valid source with at least one image.
    let image = unsafe { source.image_at_index(0, Some(options.as_ref())) }?;
    imageio::from_cg_image(&image, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> Bitmap {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 128, 255]);
            }
        }
        Bitmap::new(width, height, 2.0, rgba).unwrap()
    }

    #[test]
    fn elongated_images_keep_their_beginning() {
        assert_eq!(beginning_crop(200, 4000), Some([0, 0, 200, 480]));
        assert_eq!(beginning_crop(3000, 100), Some([0, 0, 240, 100]));
        assert_eq!(beginning_crop(1600, 1000), None);
        let cropped = cropped_to_beginning(&gradient(20, 400));
        assert_eq!((cropped.width, cropped.height), (20, 48));
    }

    #[test]
    fn thumbnails_of_png_data() {
        let png = imageio::encode(&gradient(1600, 1000), clicke_core::style::ExportFormat::Png, 1.0).unwrap();
        assert_eq!(pixel_size_of_data(&png), Some(Size::new(1600.0, 1000.0)));
        let thumbnail = thumbnail_of_data(&png).unwrap();
        assert_eq!((thumbnail.width, thumbnail.height), (640, 400));
        let long = imageio::encode(&gradient(300, 3000), clicke_core::style::ExportFormat::Png, 1.0).unwrap();
        let thumbnail = thumbnail_of_data(&long).unwrap();
        assert_eq!(thumbnail.width, 300);
        assert_eq!(thumbnail.height, 720);
        let from_bitmap = thumbnail_of_bitmap(&gradient(1600, 1000)).unwrap();
        assert_eq!((from_bitmap.width, from_bitmap.height), (640, 400));
    }

    #[test]
    fn thumbnails_survive_the_disk_cache() {
        let thumbnail = gradient(64, 40);
        let encoded = encode_thumbnail(&thumbnail).unwrap();
        let dir = std::env::temp_dir().join(format!("clicke-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.thumbnail");
        std::fs::write(&path, &encoded).unwrap();
        let decoded = decode_thumbnail(&path).unwrap();
        assert_eq!((decoded.width, decoded.height), (64, 40));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn retina_files_know_their_point_size() {
        let dir = std::env::temp_dir().join(format!("clicke-media-info-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.png");
        std::fs::write(&path, imageio::encode(&gradient(200, 100), clicke_core::style::ExportFormat::Png, 1.0).unwrap()).unwrap();
        let (pixels, points, duration) = image_info(&path).unwrap();
        assert_eq!(pixels, Size::new(200.0, 100.0));
        assert_eq!(points, Size::new(100.0, 50.0));
        assert_eq!(duration, None);
        assert_eq!(kind_of_file(&path), Some(ItemKind::Screenshot));
        assert_eq!(kind_of_file(&dir.join("clip.mov")), Some(ItemKind::Recording));
        assert_eq!(kind_of_file(&dir.join("loop.gif")), Some(ItemKind::Gif));
        assert_eq!(kind_of_file(&dir.join("notes.txt")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
