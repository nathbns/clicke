//! The editor's document: the canvas style and its layers, their geometry, crops, undo history
//! and the layer operations of `ScreenshotEditorViewModel.swift`.

pub mod choices;
pub mod crop;
pub mod geometry;
pub mod history;
pub mod import;
pub mod modes;
pub mod overlay;
pub mod session;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

pub use crop::{CropAspect, CropHandle, CropSession, LayerCrop};
pub use geometry::CanvasGeometry;
pub use history::{EditorHistory, Snapshot};
pub use overlay::CanvasOverlay;
pub use session::Session;

use crate::color::Rgba;
use crate::image::Bitmap;
use crate::style::{BackgroundImage, BackgroundType, CanvasStyle, EditorLook, GradientFill, LayerStyle};

/// A new identifier for layers and images, unique for the app's run.
pub fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The bitmap of a canvas layer (`LayerImage.swift`): the full-resolution image used for
/// exports, plus a downsampled copy for the live canvas, set once it's computed (off the UI
/// thread), so a 5K capture isn't sampled at every frame.
///
/// The bitmap never changes: editing a layer's pixels creates a new `LayerImage`, so `id`
/// identifies the pixels.
#[derive(Debug)]
pub struct LayerImage {
    pub id: u64,
    /// Full resolution bitmap. Its `scale` is the image's pixel density.
    pub full: Bitmap,
    preview: OnceLock<Bitmap>,
}

impl LayerImage {
    /// Longest side of the preview copy, in pixels.
    pub const PREVIEW_MAX_PIXEL_SIZE: u32 = 2048;

    pub fn new(full: Bitmap) -> LayerImage { LayerImage { id: next_id(), full, preview: OnceLock::new() } }

    /// Whether the image is large enough to need a preview copy.
    pub fn needs_preview(&self) -> bool { self.full.width.max(self.full.height) > Self::PREVIEW_MAX_PIXEL_SIZE }

    /// Stores the preview copy (the first one wins).
    pub fn set_preview(&self, preview: Bitmap) { let _ = self.preview.set(preview); }

    /// The downsampled copy for the canvas, once available (`None` for small images).
    pub fn preview(&self) -> Option<&Bitmap> { self.preview.get() }

    /// Size of the full-resolution bitmap, in pixels.
    pub fn pixel_size(&self) -> [f64; 2] { [self.full.width as f64, self.full.height as f64] }

    /// Size in points (pixels / pixel density): the layer's natural size.
    pub fn point_size(&self) -> [f64; 2] { self.full.point_size() }

    /// Native pixels per point (2 for a Retina capture).
    pub fn pixel_density(&self) -> f64 { self.full.scale }

    /// Memory held by the bitmaps, in bytes (bounds the undo history).
    pub fn byte_count(&self) -> usize { self.full.rgba.len() + self.preview().map_or(0, |p| p.rgba.len()) }

    /// Size of the visible part of the image, in points.
    pub fn point_size_for(&self, crop: &LayerCrop) -> [f64; 2] {
        let points = self.point_size();
        if crop.is_full() {
            return points;
        }
        let p = crop.pixel_rect(self.pixel_size());
        [points[0] * p[2] / self.full.width as f64, points[1] * p[3] / self.full.height as f64]
    }

    /// The cheapest bitmap that still looks sharp when the visible part (`crop`) is drawn
    /// `pixel_width` pixels wide: the preview when it's sharp enough, else the full bitmap.
    pub fn bitmap_for_display(&self, pixel_width: f64, crop: &LayerCrop) -> &Bitmap {
        if let Some(preview) = self.preview() {
            let visible = crop.pixel_rect(self.pixel_size())[2];
            let preview_scale = preview.width as f64 / self.full.width as f64;
            if pixel_width <= visible * preview_scale * 1.15 {
                return preview;
            }
        }
        &self.full
    }

    /// The visible part of the full-resolution bitmap (what a tool gets).
    pub fn cropped(&self, crop: &LayerCrop) -> Bitmap {
        if crop.is_full() {
            return self.full.clone();
        }
        let r = crop.pixel_rect(self.pixel_size());
        self.full.cropped([r[0] as u32, r[1] as u32, r[2] as u32, r[3] as u32]).unwrap_or_else(|| self.full.clone())
    }
}

/// A screenshot on the canvas.
#[derive(Clone, Debug)]
pub struct CanvasItem {
    pub id: u64,
    pub image: Arc<LayerImage>,
    pub style: LayerStyle,
    /// Position of the layer's center relative to the canvas center, in canvas points.
    pub offset: [f64; 2],
    /// Size in percent (100 = natural size, or "fit" for fixed-size canvases), within [`Self::SCALE_RANGE`].
    pub scale: f64,
    /// 2D rotation, in degrees.
    pub rotation: f64,
    /// 3D tilt around the horizontal / vertical axis, in degrees.
    pub rotation_x: f64,
    pub rotation_y: f64,
    /// Stacking order (higher is in front).
    pub z_index: f64,
    /// The visible part of the image (non-destructive). Never part of `style`.
    pub crop: LayerCrop,
}

/// Layers are equal when they show the same pixels (the same `LayerImage`) the same way.
impl PartialEq for CanvasItem {
    fn eq(&self, other: &CanvasItem) -> bool {
        self.id == other.id
            && Arc::ptr_eq(&self.image, &other.image)
            && self.style == other.style
            && self.offset == other.offset
            && self.scale == other.scale
            && self.rotation == other.rotation
            && self.rotation_x == other.rotation_x
            && self.rotation_y == other.rotation_y
            && self.z_index == other.z_index
            && self.crop == other.crop
    }
}

impl CanvasItem {
    /// The sizes the Size slider and the resize handles allow, in percent.
    pub const SCALE_RANGE: (f64, f64) = (10.0, 400.0);

    pub fn new(image: Arc<LayerImage>, style: LayerStyle) -> CanvasItem {
        CanvasItem {
            id: next_id(),
            image,
            style,
            offset: [0.0, 0.0],
            scale: 100.0,
            rotation: 0.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            z_index: 0.0,
            crop: LayerCrop::FULL,
        }
    }

    /// Size of the visible (cropped) image, in layer points.
    pub fn image_size(&self) -> [f64; 2] { self.image.point_size_for(&self.crop) }

    /// Size of the framed layer before scaling, in layer points.
    pub fn framed_size(&self) -> [f64; 2] { self.style.framed_size(self.image_size()) }
}

/// The undoable state of the editor: canvas style + layers (selection is not undoable), and the
/// modes' work over the whole image (Annotate's).
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub config: CanvasStyle,
    pub items: Vec<CanvasItem>,
    pub overlays: Vec<CanvasOverlay>,
}

impl Snapshot for Document {
    fn images(&self) -> Vec<(u64, usize)> { self.items.iter().map(|i| (i.image.id, i.image.byte_count())).collect() }
}

impl Document {
    pub fn new(config: CanvasStyle) -> Document { Document { config, items: Vec::new(), overlays: Vec::new() } }

    pub fn geometry(&self) -> CanvasGeometry { CanvasGeometry::new(&self.config, &self.items) }

    pub fn index(&self, id: u64) -> Option<usize> { self.items.iter().position(|i| i.id == id) }

    pub fn item(&self, id: u64) -> Option<&CanvasItem> { self.items.iter().find(|i| i.id == id) }

    pub fn item_mut(&mut self, id: u64) -> Option<&mut CanvasItem> { self.items.iter_mut().find(|i| i.id == id) }

    /// The front-most layer.
    pub fn top_item(&self) -> Option<&CanvasItem> {
        self.items.iter().fold(None, |best: Option<&CanvasItem>, i| match best {
            Some(b) if i.z_index < b.z_index => Some(b),
            _ => Some(i),
        })
    }

    /// The layers back to front (the drawing order).
    pub fn items_by_z(&self) -> Vec<&CanvasItem> {
        let mut sorted: Vec<&CanvasItem> = self.items.iter().collect();
        sorted.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
        sorted
    }

    /// Adds an image as a new layer with `style`, slightly offset from the previous ones and in
    /// front of them. Returns its id.
    pub fn add_layer(&mut self, image: Arc<LayerImage>, style: LayerStyle) -> u64 {
        let mut item = CanvasItem::new(image, style);
        let cascade = self.items.len() as f64 * 30.0;
        item.offset = [cascade, cascade];
        item.z_index = self.items.iter().map(|i| i.z_index).fold(-1.0, f64::max) + 1.0;
        let id = item.id;
        self.items.push(item);
        id
    }

    /// Removes a layer (never the last one). Returns whether it was removed.
    pub fn remove_layer(&mut self, id: u64) -> bool {
        if self.items.len() < 2 {
            return false;
        }
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }

    pub fn bring_to_front(&mut self, id: u64) {
        let max = self.items.iter().map(|i| i.z_index).fold(f64::NEG_INFINITY, f64::max);
        if let Some(item) = self.item_mut(id) {
            item.z_index = if max.is_finite() { max + 1.0 } else { 1.0 };
        }
    }

    pub fn send_to_back(&mut self, id: u64) {
        let min = self.items.iter().map(|i| i.z_index).fold(f64::INFINITY, f64::min);
        if let Some(item) = self.item_mut(id) {
            item.z_index = if min.is_finite() { min - 1.0 } else { -1.0 };
        }
    }

    pub fn set_offset(&mut self, id: u64, offset: [f64; 2]) {
        if let Some(item) = self.item_mut(id) {
            item.offset = offset;
        }
    }

    /// Sets a layer's size, clamped to [`CanvasItem::SCALE_RANGE`].
    pub fn set_scale(&mut self, id: u64, scale: f64) {
        if let Some(item) = self.item_mut(id) {
            item.scale = scale.clamp(CanvasItem::SCALE_RANGE.0, CanvasItem::SCALE_RANGE.1);
        }
    }

    /// Moves a layer by a few canvas points (arrow keys). Returns `false` if there's no such layer.
    pub fn nudge(&mut self, id: u64, dx: f64, dy: f64) -> bool {
        let Some(item) = self.item_mut(id) else { return false };
        item.offset[0] += dx;
        item.offset[1] += dy;
        true
    }

    /// Centers the layers on the canvas (as a group, keeping their arrangement).
    pub fn center_layers(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let g = self.geometry();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for item in &self.items {
            let s = g.layer_size(item);
            x0 = x0.min(item.offset[0] - s[0] / 2.0);
            y0 = y0.min(item.offset[1] - s[1] / 2.0);
            x1 = x1.max(item.offset[0] + s[0] / 2.0);
            y1 = y1.max(item.offset[1] + s[1] / 2.0);
        }
        let shift = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        for item in &mut self.items {
            item.offset[0] -= shift[0];
            item.offset[1] -= shift[1];
        }
    }

    /// Gives every layer `style`.
    pub fn apply_style_to_all(&mut self, style: &LayerStyle) {
        for item in &mut self.items {
            item.style = style.clone();
        }
    }

    /// The look a capture opens with, on the canvas and every layer.
    pub fn reset_style(&mut self, look: &EditorLook) {
        self.config = look.canvas.clone();
        self.apply_style_to_all(&look.layer);
    }

    pub fn select_background_color(&mut self, color: Rgba) {
        self.config.background_color = color;
        self.config.background_type = BackgroundType::Color;
    }

    pub fn select_gradient(&mut self, fill: GradientFill) {
        self.config.gradient = fill;
        self.config.background_type = BackgroundType::Gradient;
    }

    pub fn select_wallpaper(&mut self, source: BackgroundImage) {
        self.config.background_image = source;
        self.config.background_type = BackgroundType::Image;
    }

    /// A random harmonious gradient (same colors count, angle a multiple of 45°). `random`
    /// returns uniform numbers in 0…1.
    pub fn randomize_gradient(&mut self, mut random: impl FnMut() -> f64) {
        let base_hue = random();
        let mut color = |hue_shift: (f64, f64), saturation: (f64, f64), brightness: (f64, f64)| {
            let mut pick = |(lo, hi): (f64, f64)| lo + (hi - lo) * random();
            let hue = (base_hue + pick(hue_shift)).rem_euclid(1.0);
            let (s, b) = (pick(saturation), pick(brightness));
            hsb(hue, s, b)
        };
        let palette = [color((0.0, 0.0), (0.6, 1.0), (0.7, 0.95)), color((0.08, 0.2), (0.5, 0.9), (0.6, 0.9)), color((0.25, 0.5), (0.5, 0.95), (0.65, 0.95))];
        let mut gradient = self.config.gradient.clone();
        let count = gradient.colors.len().min(palette.len());
        gradient.colors = palette[..count].to_vec();
        gradient.angle = ((random() * 8.0).floor().min(7.0)) * 45.0;
        self.select_gradient(gradient);
    }
}

/// An sRGB color from hue, saturation and brightness (0…1), like `NSColor(hue:saturation:brightness:alpha:)`.
pub fn hsb(hue: f64, saturation: f64, brightness: f64) -> Rgba {
    let h = (hue.rem_euclid(1.0)) * 6.0;
    let c = brightness * saturation;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = brightness - c;
    Rgba::new(r + m, g + m, b + m, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn image(w: u32, h: u32, scale: f64) -> Arc<LayerImage> {
        Arc::new(LayerImage::new(Bitmap::new(w, h, scale, vec![255u8; (w * h * 4) as usize]).unwrap()))
    }

    #[test]
    fn layers_cascade_and_stack() {
        let mut doc = Document::new(CanvasStyle::default());
        let a = doc.add_layer(image(10, 10, 1.0), LayerStyle::default());
        let b = doc.add_layer(image(10, 10, 1.0), LayerStyle::default());
        assert_eq!(doc.item(a).unwrap().z_index, 0.0);
        assert_eq!(doc.item(b).unwrap().offset, [30.0, 30.0]);
        assert_eq!(doc.top_item().unwrap().id, b);
        doc.bring_to_front(a);
        assert_eq!(doc.top_item().unwrap().id, a);
        assert_eq!(doc.items_by_z().last().unwrap().id, a);
        doc.send_to_back(a);
        assert_eq!(doc.items_by_z()[0].id, a);
        assert!(doc.remove_layer(a));
        assert!(!doc.remove_layer(b), "the last layer stays");
    }

    #[test]
    fn scale_nudge_and_center() {
        let mut doc = Document::new(CanvasStyle::default());
        let a = doc.add_layer(image(100, 100, 1.0), LayerStyle::default());
        let b = doc.add_layer(image(100, 100, 1.0), LayerStyle::default());
        doc.set_scale(a, 1000.0);
        assert_eq!(doc.item(a).unwrap().scale, 400.0);
        doc.set_scale(a, 100.0);
        assert!(doc.nudge(b, 10.0, -10.0));
        assert!(!doc.nudge(999_999, 1.0, 1.0));
        doc.center_layers();
        let (oa, ob) = (doc.item(a).unwrap().offset, doc.item(b).unwrap().offset);
        assert_eq!([oa[0] + ob[0], oa[1] + ob[1]], [0.0, 0.0]);
    }

    #[test]
    fn background_selection_sets_the_type() {
        let mut doc = Document::new(CanvasStyle::default());
        doc.select_background_color(Rgba::WHITE);
        assert_eq!(doc.config.background_type, BackgroundType::Color);
        let mut seed = 0.3_f64;
        doc.randomize_gradient(|| {
            seed = (seed * 9301.0 + 49297.0) % 233280.0 / 233280.0;
            seed
        });
        assert_eq!(doc.config.background_type, BackgroundType::Gradient);
        assert_eq!(doc.config.gradient.angle % 45.0, 0.0);
        doc.select_wallpaper(BackgroundImage::DesktopWallpaper);
        assert_eq!(doc.config.background_type, BackgroundType::Image);
    }

    #[test]
    fn crop_changes_the_point_size_and_display_bitmap() {
        let img = image(4000, 1000, 2.0);
        assert!(img.needs_preview());
        img.set_preview(Bitmap::new(2048, 512, 1.0, vec![0u8; 2048 * 512 * 4]).unwrap());
        let half = LayerCrop::from_unit_rect([0.0, 0.0, 0.5, 1.0]);
        assert_eq!(img.point_size_for(&half), [1000.0, 500.0]);
        assert_eq!(img.bitmap_for_display(800.0, &half).width, 2048);
        assert_eq!(img.bitmap_for_display(1900.0, &half).width, 4000);
        assert_eq!(img.cropped(&half).width, 2000);
        assert_eq!(hsb(0.0, 1.0, 1.0), Rgba::new(1.0, 0.0, 0.0, 1.0));
    }
}
