//! What a capture shows that's personal, hidden (`SensitiveBlur` in `ScreenshotTemplates.swift`):
//! blurred, or a solid bar for a key or a card number (a blur could be read back). The blur is
//! Redact's (`ImageRedactor.blurRadius` at strength 0.9); the bar is its black fill.

use super::rect::Rect;
use super::sheet::CaptureSheet;
use crate::image::Bitmap;
use crate::raster::gaussian_blur;

const STRENGTH: f64 = 0.9;

/// The blur's sigma for a region (pixels) of an image of `pixels_per_point`.
pub fn blur_radius(rect: Rect, pixels_per_point: f64) -> f64 {
    let minimum = (4.0 + 9.0 * STRENGTH) * pixels_per_point;
    let relative = rect.w.min(rect.h) * (0.04 + 0.08 * STRENGTH);
    let maximum = 150.0 * pixels_per_point;
    minimum.max(relative).min(maximum).max(1.0)
}

/// The regions to hide (pixels of the full image, whole pixels) and whether each is a solid bar:
/// the sheet's sensitive parts (0…1 of the `visible` pixels), a little larger.
pub fn regions(sheet: &CaptureSheet, visible: Rect, image_size: [f64; 2]) -> Vec<(Rect, bool)> {
    let bounds = Rect::new(0.0, 0.0, image_size[0], image_size[1]);
    sheet
        .sensitive
        .iter()
        .enumerate()
        .filter_map(|(index, rect)| {
            let pixels = rect.within(&visible).inset(-3.0, -2.0);
            // Integral (grown outward), inside the image.
            let (x0, y0) = (pixels.min_x().floor(), pixels.min_y().floor());
            let integral = Rect::new(x0, y0, pixels.max_x().ceil() - x0, pixels.max_y().ceil() - y0);
            let clamped = integral.intersection(&bounds)?;
            (clamped.w > 1.0 && clamped.h > 1.0).then(|| (clamped, sheet.solid.get(index).copied().unwrap_or(false)))
        })
        .collect()
}

/// `image` with `sheet`'s sensitive parts hidden, or `None` when there are none. `visible` is the
/// layer's crop (pixels); `point_width` its full width in points.
pub fn hidden(image: &Bitmap, sheet: &CaptureSheet, visible: Rect, point_width: f64) -> Option<Bitmap> {
    let regions = regions(sheet, visible, [image.width as f64, image.height as f64]);
    if regions.is_empty() {
        return None;
    }
    let pixels_per_point = image.width as f64 / point_width.max(1.0);
    let width = image.width as usize;
    let mut rgba = image.rgba.to_vec();
    for (rect, solid) in regions {
        let (x0, y0, w, h) = (rect.x as usize, rect.y as usize, rect.w as usize, rect.h as usize);
        if solid {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    let o = (y * width + x) * 4;
                    rgba[o..o + 3].copy_from_slice(&[0, 0, 0]);
                    rgba[o + 3] = 255;
                }
            }
            continue;
        }
        // Only the region's pixels are blurred (edges extended), so nothing outside leaks in.
        let mut patch = Vec::with_capacity(w * h * 4);
        for y in y0..y0 + h {
            patch.extend_from_slice(&rgba[(y * width + x0) * 4..(y * width + x0 + w) * 4]);
        }
        gaussian_blur(&mut patch, w, h, blur_radius(rect, pixels_per_point));
        for (row, y) in (y0..y0 + h).enumerate() {
            rgba[(y * width + x0) * 4..(y * width + x0 + w) * 4].copy_from_slice(&patch[row * w * 4..(row + 1) * w * 4]);
        }
    }
    Bitmap::new(image.width, image.height, image.scale, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::sheet::Kind;

    #[test]
    fn sensitive_parts_are_blurred_or_barred_and_nothing_else_changes() {
        let (w, h) = (100u32, 40u32);
        let rgba: Vec<u8> = (0..w * h).flat_map(|i| if (i % w) % 2 == 0 { [255, 255, 255, 255] } else { [0, 0, 0, 255] }).collect();
        let image = Bitmap::new(w, h, 2.0, rgba).unwrap();
        let mut sheet = CaptureSheet::new(Kind::Form, Vec::new(), vec![Rect::new(0.1, 0.25, 0.3, 0.25), Rect::new(0.6, 0.25, 0.3, 0.25)]);
        sheet.solid = vec![false, true];
        let hidden = hidden(&image, &sheet, Rect::new(0.0, 0.0, 100.0, 40.0), 50.0).unwrap();
        // The blurred stripes are gray, the bar black, the rest as it was.
        let gray = hidden.pixel(20, 15);
        assert!(gray[0] > 60 && gray[0] < 200, "{gray:?}");
        assert_eq!(hidden.pixel(75, 15), [0, 0, 0, 255]);
        assert_eq!(hidden.pixel(2, 35), image.pixel(2, 35));
        assert!(super::hidden(&image, &CaptureSheet::new(Kind::Form, Vec::new(), Vec::new()), Rect::new(0.0, 0.0, 100.0, 40.0), 50.0).is_none());
    }
}
