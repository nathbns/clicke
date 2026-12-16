//! The pointer over the selection overlays: Clické's thin crosshair (white on a soft dark line,
//! open in the middle so the pixel under it stays visible), hands to move, arrows to resize.

use std::sync::OnceLock;

use clicke_core::image::Bitmap;
use clicke_core::selection::Handle;
use clicke_core::selection::overlay::PointerLook;
use clicke_core::style::ExportFormat;
use rune::{Cursor, CursorImage};

/// Half the crosshair's size, in points.
const RADIUS: f32 = 12.0;
/// The open middle.
const GAP: f32 = 3.0;
/// The image's side, in points (room for the dark line's round caps).
const SIDE: f32 = 26.0;
/// Pixels per point of the image (cursors are drawn at 2x).
const SCALE: f32 = 2.0;

pub(super) fn cursor(look: PointerLook) -> Cursor {
    match look {
        PointerLook::Crosshair => crosshair().map_or(Cursor::Crosshair, Cursor::Image),
        PointerLook::OpenHand => Cursor::Grab,
        PointerLook::ClosedHand => Cursor::Grabbing,
        PointerLook::Resize(handle) => match handle {
            Handle::TopLeft | Handle::BottomRight => Cursor::ResizeNwse,
            Handle::TopRight | Handle::BottomLeft => Cursor::ResizeNesw,
            Handle::Left | Handle::Right => Cursor::ResizeEw,
            Handle::Top | Handle::Bottom => Cursor::ResizeNs,
        },
    }
}

/// The crosshair, drawn once (`None` if it couldn't be encoded: the system's then).
fn crosshair() -> Option<CursorImage> {
    static IMAGE: OnceLock<Option<CursorImage>> = OnceLock::new();
    *IMAGE.get_or_init(|| {
        let png = clicke_mac::imageio::encode(&crosshair_bitmap(), ExportFormat::Png, 1.0).ok()?;
        let bytes: &'static [u8] = Box::leak(png.into_boxed_slice());
        Some(CursorImage::png(bytes, [SIDE / 2.0, SIDE / 2.0]))
    })
}

/// The crosshair's pixels: a 1-point white line over a 3-point black (55 %) one, round caps,
/// from the gap to 1.5 points short of the radius on each side.
fn crosshair_bitmap() -> Bitmap {
    let pixels = (SIDE * SCALE) as u32;
    let center = SIDE / 2.0;
    let reach = RADIUS - 1.5;
    let segments = [
        ([center - reach, center], [center - GAP, center]),
        ([center + GAP, center], [center + reach, center]),
        ([center, center - reach], [center, center - GAP]),
        ([center, center + GAP], [center, center + reach]),
    ];
    let mut rgba = vec![0u8; (pixels * pixels * 4) as usize];
    for y in 0..pixels {
        for x in 0..pixels {
            let p = [(x as f32 + 0.5) / SCALE, (y as f32 + 0.5) / SCALE];
            let distance = segments.iter().map(|(a, b)| distance_to_segment(p, *a, *b)).fold(f32::MAX, f32::min);
            let white = coverage(distance, 0.5);
            let dark = coverage(distance, 1.5) * 0.55;
            // White over the dark line.
            let alpha = white + dark * (1.0 - white);
            if alpha <= 0.0 {
                continue;
            }
            let value = (white / alpha * 255.0).round() as u8;
            let i = ((y * pixels + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[value, value, value, (alpha * 255.0).round() as u8]);
        }
    }
    Bitmap::new(pixels, pixels, SCALE as f64, rgba).unwrap_or_else(|| unreachable!("the buffer has the bitmap's size"))
}

/// How much of a pixel (half a point wide at 2x) a line `half_width` points from its middle
/// covers, `distance` points away.
fn coverage(distance: f32, half_width: f32) -> f32 {
    ((half_width - distance) * SCALE + 0.5).clamp(0.0, 1.0)
}

fn distance_to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cy) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crosshair_is_open_in_the_middle() {
        let bitmap = crosshair_bitmap();
        let middle = (SIDE * SCALE / 2.0) as u32;
        assert_eq!(bitmap.pixel(middle, middle)[3], 0);
        // On the line, past the gap: white and opaque.
        let on_line = bitmap.pixel(middle + 12, middle);
        assert!(on_line[3] > 200 && on_line[0] > 200, "{on_line:?}");
    }
}
