//! The limits of images that become layers (`ImageImport.swift`): images are decoded at most
//! [`MAX_PIXEL_SIZE`] pixels wide and [`MAX_PIXEL_COUNT`] pixels, and absurd sizes are refused.

/// Longest side of a layer bitmap, in pixels. Larger images are downsampled while decoding.
pub const MAX_PIXEL_SIZE: u32 = 16_384;
/// Area limit of a layer bitmap (≈ 800 MB of RGBA pixels).
pub const MAX_PIXEL_COUNT: u64 = 200_000_000;
/// Images larger than this are refused: even a downsampled decode would take seconds and gigabytes.
pub const MAX_SOURCE_PIXEL_COUNT: u64 = 500_000_000;
pub const MAX_SOURCE_PIXEL_SIZE: u32 = 100_000;
/// Pixels per point taken from the image's DPI: below 72 DPI counts as 72, above 288 as 288.
pub const DENSITY_RANGE: (f64, f64) = (1.0, 4.0);

/// Why an image can't become a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// "This image is too large to edit."
    TooLarge,
    /// "The file isn’t an image Clické can open."
    Unreadable,
}

/// Refuses sources too large to decode at all.
pub fn check_source_size(width: u32, height: u32) -> Result<(), ImportError> {
    if width.max(height) <= MAX_SOURCE_PIXEL_SIZE && width as u64 * height as u64 <= MAX_SOURCE_PIXEL_COUNT {
        Ok(())
    } else {
        Err(ImportError::TooLarge)
    }
}

/// The longest side to decode an image of `width × height` pixels at, within the limits.
pub fn bounded_longest_side(width: u32, height: u32) -> u32 {
    let longest = width.max(height) as f64;
    let area = (width as f64 * height as f64).max(1.0);
    let area_factor = (MAX_PIXEL_COUNT as f64 / area).sqrt().min(1.0);
    (longest * area_factor).min(MAX_PIXEL_SIZE as f64).floor().max(1.0) as u32
}

/// The longest side to downsample a `width × height` bitmap to so it can be a layer, or `None`
/// if it already fits.
pub fn layer_downsampling_size(width: u32, height: u32) -> Option<u32> {
    let limit = bounded_longest_side(width, height);
    (limit < width.max(height)).then_some(limit)
}

/// Pixels per point for a density read from the image (DPI / 72), clamped to [`DENSITY_RANGE`].
pub fn clamped_density(density: f64) -> f64 {
    if !density.is_finite() {
        return 1.0;
    }
    density.clamp(DENSITY_RANGE.0, DENSITY_RANGE.1)
}

/// The density of a possibly downsampled decode (`pixels`) of an image of `point_size` points:
/// it keeps that size unless the density would fall below 1 pixel per point.
pub fn fitted_density(point_size: [f64; 2], pixels: [u32; 2]) -> f64 {
    let longest_pixels = pixels[0].max(pixels[1]) as f64;
    clamped_density(longest_pixels / point_size[0].max(point_size[1]).max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits() {
        assert_eq!(check_source_size(100_001, 10), Err(ImportError::TooLarge));
        assert_eq!(check_source_size(30_000, 30_000), Err(ImportError::TooLarge));
        assert_eq!(check_source_size(5120, 2880), Ok(()));
        assert_eq!(bounded_longest_side(5120, 2880), 5120);
        assert_eq!(layer_downsampling_size(5120, 2880), None);
        assert_eq!(layer_downsampling_size(20_000, 100), Some(16_384));
        // 20000 × 20000 = 400 MP: the area limit wins (√(200/400) × 20000 ≈ 14142).
        assert_eq!(bounded_longest_side(20_000, 20_000), 14_142);
        assert_eq!(clamped_density(0.5), 1.0);
        assert_eq!(clamped_density(f64::NAN), 1.0);
        assert_eq!(fitted_density([1000.0, 500.0], [2000, 1000]), 2.0);
        assert_eq!(fitted_density([1000.0, 500.0], [500, 250]), 1.0);
    }
}
