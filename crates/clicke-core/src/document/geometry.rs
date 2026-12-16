//! Layout of the canvas, shared by the live canvas and the export so both are laid out
//! identically (`CanvasGeometry.swift`).
//!
//! Units:
//! - *Canvas points*: the canvas coordinate system (offsets, padding, blur radius…).
//! - *Layer points*: a layer's own points (its image's point size, corner radius, frame, shadow).
//!   A layer is drawn at [`CanvasGeometry::layer_scale`] canvas points per layer point.
//!
//! Export resolution:
//! - **Auto** (no preset): the canvas wraps the largest layer plus padding, and is exported at the
//!   highest native pixel density among the layers (2× for a Retina capture, at most 4×), so
//!   nothing gets downsampled.
//! - **Preset**: the canvas is `width × height` canvas points exported at 1×, i.e. exactly the
//!   preset's pixel size; layers are scaled to fit inside the padding.
//!
//! Exports are limited to [`MAX_EXPORT_PIXEL_SIDE`] pixels per side and
//! [`MAX_EXPORT_PIXEL_COUNT`] pixels: an automatic canvas lowers its density (never below 1×) to
//! fit, and Copy and Save refuse a canvas that still doesn't
//! ([`CanvasGeometry::is_within_export_limits`]).

use crate::style::{CanvasPreset, CanvasStyle};

use super::CanvasItem;

pub const MAX_EXPORT_PIXEL_SIDE: f64 = 16_384.0;
pub const MAX_EXPORT_PIXEL_COUNT: f64 = 200_000_000.0;

/// Canvas used when there is no layer at all.
const EMPTY_CANVAS_SIZE: [f64; 2] = [1200.0, 800.0];

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasGeometry {
    /// Canvas size, in canvas points.
    pub canvas_size: [f64; 2],
    /// Export pixels per canvas point.
    pub pixel_scale: f64,
    /// Exported image size, in whole pixels.
    pub pixel_size: [f64; 2],
    preset: Option<CanvasPreset>,
    padding: f64,
}

impl CanvasGeometry {
    pub fn new(config: &CanvasStyle, items: &[CanvasItem]) -> CanvasGeometry {
        let padding = config.padding.max(0.0);
        let preset = config.canvas_preset();
        let (size, scale) = if let Some(p) = &preset {
            ([p.width as f64, p.height as f64], 1.0)
        } else if let Some(reference) = reference_item(items) {
            let framed = rotated_bounds(reference.framed_size(), reference.rotation);
            let size = [framed[0] + padding * 2.0, framed[1] + padding * 2.0];
            // The sharpest layer sets the density, so no layer gets downsampled.
            let density = items.iter().map(|i| i.image.pixel_density()).fold(1.0_f64, f64::max).clamp(1.0, 4.0);
            (size, density.min(largest_scale(size)).max(1.0))
        } else {
            (EMPTY_CANVAS_SIZE, 1.0)
        };
        // Snap to whole pixels so the export size is exact and deterministic.
        let pixels = [(size[0] * scale).round().max(1.0), (size[1] * scale).round().max(1.0)];
        CanvasGeometry { canvas_size: [pixels[0] / scale, pixels[1] / scale], pixel_scale: scale, pixel_size: pixels, preset, padding }
    }

    /// Whether the export stays within the size limits.
    pub fn is_within_export_limits(&self) -> bool {
        let [w, h] = self.pixel_size;
        w <= MAX_EXPORT_PIXEL_SIDE && h <= MAX_EXPORT_PIXEL_SIDE && w * h <= MAX_EXPORT_PIXEL_COUNT
    }

    /// Canvas points per layer point.
    pub fn layer_scale(&self, item: &CanvasItem) -> f64 {
        let user = item.scale.max(1.0) / 100.0;
        let Some(preset) = &self.preset else { return user };
        let framed = rotated_bounds(item.framed_size(), item.rotation);
        if framed[0] <= 0.0 || framed[1] <= 0.0 {
            return user;
        }
        let available = [(preset.width as f64 - self.padding * 2.0).max(1.0), (preset.height as f64 - self.padding * 2.0).max(1.0)];
        (available[0] / framed[0]).min(available[1] / framed[1]).max(0.01) * user
    }

    /// Size of the framed layer (before rotation), in canvas points.
    pub fn layer_size(&self, item: &CanvasItem) -> [f64; 2] {
        let s = self.layer_scale(item);
        let f = item.framed_size();
        [f[0] * s, f[1] * s]
    }

    /// Center of a layer in a view that draws the canvas at `scale` view points per canvas point.
    pub fn center(&self, item: &CanvasItem, scale: f64) -> [f64; 2] {
        [(self.canvas_size[0] / 2.0 + item.offset[0]) * scale, (self.canvas_size[1] / 2.0 + item.offset[1]) * scale]
    }

    /// Frame of a layer's visible (cropped) image, inside its mockup frame, in a view that draws
    /// the canvas at `scale` view points per canvas point. Ignores rotation and tilt.
    pub fn image_frame(&self, item: &CanvasItem, scale: f64) -> [f64; 4] {
        let unit = self.layer_scale(item) * scale;
        let insets = item.style.chrome_insets();
        let c = self.center(item, scale);
        let size = item.image_size();
        let (w, h) = (size[0] * unit, size[1] * unit);
        let cx = c[0] + (insets.left - insets.right) / 2.0 * unit;
        let cy = c[1] + (insets.top - insets.bottom) / 2.0 * unit;
        [cx - w / 2.0, cy - h / 2.0, w, h]
    }

    /// Frame of a layer's whole (uncropped) image, placed so its visible part stays where
    /// [`Self::image_frame`] shows it.
    pub fn uncropped_image_frame(&self, item: &CanvasItem, scale: f64) -> [f64; 4] {
        let visible = self.image_frame(item, scale);
        uncropped_frame(visible, item.crop.pixel_rect(item.image.pixel_size()), item.image.pixel_size())
    }

    /// "2400 × 1350 px"
    pub fn pixel_size_description(&self) -> String { format!("{} × {} px", self.pixel_size[0] as i64, self.pixel_size[1] as i64) }
}

/// The whole image's frame when its `crop` pixels (of `pixels`) are shown at `visible`.
pub fn uncropped_frame(visible: [f64; 4], crop: [f64; 4], pixels: [f64; 2]) -> [f64; 4] {
    if crop[2] <= 0.0 || crop[3] <= 0.0 {
        return visible;
    }
    // View points per image pixel, from the visible part.
    let ppx = visible[2] / crop[2];
    let ppy = visible[3] / crop[3];
    [visible[0] - crop[0] * ppx, visible[1] - crop[1] * ppy, pixels[0] * ppx, pixels[1] * ppy]
}

/// The layer that defines an automatic canvas: the largest one (the last of equals, like Swift's `max`).
pub fn reference_item(items: &[CanvasItem]) -> Option<&CanvasItem> {
    let area = |i: &CanvasItem| {
        let f = i.framed_size();
        f[0] * f[1]
    };
    items.iter().fold(None, |best: Option<&CanvasItem>, i| match best {
        Some(b) if area(i) < area(b) => Some(b),
        _ => Some(i),
    })
}

/// The largest pixels-per-point scale at which a canvas of `size` points stays within the limits.
fn largest_scale(size: [f64; 2]) -> f64 {
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return f64::MAX;
    }
    (MAX_EXPORT_PIXEL_SIDE / size[0]).min(MAX_EXPORT_PIXEL_SIDE / size[1]).min((MAX_EXPORT_PIXEL_COUNT / (size[0] * size[1])).sqrt())
}

/// Bounding box of a `size` rectangle rotated by `degrees`.
pub fn rotated_bounds(size: [f64; 2], degrees: f64) -> [f64; 2] {
    let r = degrees.to_radians();
    let (c, s) = (r.cos().abs(), r.sin().abs());
    [size[0] * c + size[1] * s, size[0] * s + size[1] * c]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{CanvasItem, LayerImage};
    use crate::image::Bitmap;
    use crate::style::{LayerStyle, Mockup};
    use std::sync::Arc;

    fn item(w: u32, h: u32, scale: f64) -> CanvasItem {
        let bitmap = Bitmap::new(w, h, scale, vec![0u8; (w * h * 4) as usize]).unwrap();
        CanvasItem::new(Arc::new(LayerImage::new(bitmap)), LayerStyle { mockup: Mockup::None, ..LayerStyle::default() })
    }

    #[test]
    fn auto_canvas_wraps_the_largest_layer_at_its_density() {
        let config = CanvasStyle { padding: 50.0, canvas_preset_id: None, ..CanvasStyle::default() };
        let g = CanvasGeometry::new(&config, &[item(200, 100, 2.0), item(40, 40, 1.0)]);
        assert_eq!(g.canvas_size, [200.0, 150.0]);
        assert_eq!(g.pixel_scale, 2.0);
        assert_eq!(g.pixel_size, [400.0, 300.0]);
        assert_eq!(g.pixel_size_description(), "400 × 300 px");
        assert!(g.is_within_export_limits());
        let empty = CanvasGeometry::new(&config, &[]);
        assert_eq!(empty.canvas_size, [1200.0, 800.0]);
    }

    #[test]
    fn rotation_grows_the_auto_canvas() {
        let config = CanvasStyle { padding: 0.0, canvas_preset_id: None, ..CanvasStyle::default() };
        let mut i = item(100, 100, 1.0);
        i.rotation = 90.0;
        let b = rotated_bounds([100.0, 50.0], 90.0);
        assert!((b[0] - 50.0).abs() < 1e-9 && (b[1] - 100.0).abs() < 1e-9);
        i.rotation = 45.0;
        let g = CanvasGeometry::new(&config, &[i]);
        assert!((g.canvas_size[0] - 141.0).abs() < 1.0);
    }

    #[test]
    fn density_is_lowered_to_fit_the_limits() {
        let config = CanvasStyle { padding: 0.0, canvas_preset_id: None, ..CanvasStyle::default() };
        // 10000 points wide at 4x would be 40000 px.
        let mut i = item(400, 100, 4.0);
        i.scale = 10_000.0;
        let g = CanvasGeometry::new(&config, &[i]);
        assert!(g.pixel_size[0] <= MAX_EXPORT_PIXEL_SIDE);
        assert!(g.pixel_scale >= 1.0);
    }

    #[test]
    fn preset_fits_layers_inside_the_padding() {
        let config = CanvasStyle { padding: 100.0, canvas_preset_id: Some("Twitter.Post".into()), ..CanvasStyle::default() };
        let i = item(2000, 1000, 2.0); // 1000 × 500 points
        let g = CanvasGeometry::new(&config, std::slice::from_ref(&i));
        assert_eq!(g.pixel_scale, 1.0);
        assert_eq!(g.pixel_size, [1200.0, 675.0]);
        // Available 1000 × 475: height limits (475 / 500).
        assert!((g.layer_scale(&i) - 0.95).abs() < 1e-9);
        let mut half = i.clone();
        half.scale = 50.0;
        assert!((g.layer_scale(&half) - 0.475).abs() < 1e-9);
    }

    #[test]
    fn image_frames_follow_insets_and_crop() {
        let config = CanvasStyle { padding: 0.0, canvas_preset_id: None, ..CanvasStyle::default() };
        let mut i = item(100, 100, 1.0);
        i.style.mockup = Mockup::Window;
        let g = CanvasGeometry::new(&config, std::slice::from_ref(&i));
        assert_eq!(g.canvas_size, [100.0, 128.0]);
        assert_eq!(g.image_frame(&i, 1.0), [0.0, 28.0, 100.0, 100.0]);
        i.crop = crate::document::LayerCrop::from_unit_rect([0.5, 0.0, 0.5, 1.0]);
        let visible = g.image_frame(&i, 2.0);
        let whole = g.uncropped_image_frame(&i, 2.0);
        assert_eq!(visible[2] * 2.0, whole[2]);
        assert_eq!(whole[0] + whole[2], visible[0] + visible[2]);
    }
}
