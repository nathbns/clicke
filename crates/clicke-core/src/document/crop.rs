//! A layer's non-destructive crop, the aspect ratios it can keep, and the crop frame's geometry
//! (`LayerCrop.swift`).
//!
//! Rects are `[x, y, width, height]`, origin at the top left.

use serde_json::{Map, Value, json};

/// The visible part of a layer's image, in unit coordinates of the image (0…1, origin at the top
/// left), so it doesn't depend on the bitmap's resolution.
///
/// [`LayerCrop::FULL`] means "not cropped". The canvas, the export and tools all go through
/// [`LayerCrop::pixel_rect`], so they agree on the exact pixels that are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerCrop {
    rect: [f64; 4],
}

/// Snaps values within this distance of the image's edges to them (rounding noise).
const TOLERANCE: f64 = 1e-9;

impl Default for LayerCrop {
    fn default() -> LayerCrop { LayerCrop::FULL }
}

impl LayerCrop {
    /// The whole image.
    pub const FULL: LayerCrop = LayerCrop { rect: [0.0, 0.0, 1.0, 1.0] };

    /// A crop showing `unit_rect` (unit coordinates). Parts outside the image are dropped; an
    /// empty or invalid rect means no crop.
    pub fn from_unit_rect(unit_rect: [f64; 4]) -> LayerCrop { LayerCrop { rect: sanitized(unit_rect) } }

    /// The crop that shows `pixel_rect` of an image of `image_pixel_size` pixels.
    pub fn from_pixel_rect(pixel_rect: [f64; 4], image_pixel_size: [f64; 2]) -> LayerCrop {
        let [w, h] = image_pixel_size;
        if w <= 0.0 || h <= 0.0 {
            return LayerCrop::FULL;
        }
        LayerCrop::from_unit_rect([pixel_rect[0] / w, pixel_rect[1] / h, pixel_rect[2] / w, pixel_rect[3] / h])
    }

    /// The visible part, in unit coordinates.
    pub fn unit_rect(&self) -> [f64; 4] { self.rect }

    /// Whether the whole image is shown.
    pub fn is_full(&self) -> bool { *self == LayerCrop::FULL }

    /// The visible pixels of an image of `pixel_size` pixels: whole pixels, at least 1 × 1 and
    /// always inside the image.
    pub fn pixel_rect(&self, pixel_size: [f64; 2]) -> [f64; 4] {
        let width = pixel_size[0].round();
        let height = pixel_size[1].round();
        if width < 1.0 || height < 1.0 || self.is_full() {
            return [0.0, 0.0, width.max(0.0), height.max(0.0)];
        }
        let [x, y, w, h] = self.rect;
        let (min_x, max_x) = pixel_span(x, x + w, width);
        let (min_y, max_y) = pixel_span(y, y + h, height);
        [min_x, min_y, max_x - min_x, max_y - min_y]
    }

    /// Tolerant decoding: anything missing or invalid means "not cropped".
    pub fn from_json(value: &Value) -> LayerCrop {
        let get = |o: &Map<String, Value>, k: &str| o.get(k).and_then(Value::as_f64);
        let Some(o) = value.as_object() else { return LayerCrop::FULL };
        match (get(o, "x"), get(o, "y"), get(o, "width"), get(o, "height")) {
            (Some(x), Some(y), Some(w), Some(h)) => LayerCrop::from_unit_rect([x, y, w, h]),
            _ => LayerCrop::FULL,
        }
    }

    pub fn to_json(&self) -> Value {
        let [x, y, width, height] = self.rect;
        json!({ "x": x, "y": y, "width": width, "height": height })
    }
}

fn sanitized(rect: [f64; 4]) -> [f64; 4] {
    if rect.iter().any(|v| !v.is_finite()) {
        return LayerCrop::FULL.rect;
    }
    // Standardized (negative sizes flip), then clipped to the unit square.
    let (x0, x1) = (rect[0].min(rect[0] + rect[2]), rect[0].max(rect[0] + rect[2]));
    let (y0, y1) = (rect[1].min(rect[1] + rect[3]), rect[1].max(rect[1] + rect[3]));
    let (mut min_x, mut max_x) = (x0.max(0.0), x1.min(1.0));
    let (mut min_y, mut max_y) = (y0.max(0.0), y1.min(1.0));
    if max_x - min_x <= TOLERANCE || max_y - min_y <= TOLERANCE {
        return LayerCrop::FULL.rect;
    }
    if min_x < TOLERANCE {
        min_x = 0.0;
    }
    if min_y < TOLERANCE {
        min_y = 0.0;
    }
    if max_x > 1.0 - TOLERANCE {
        max_x = 1.0;
    }
    if max_y > 1.0 - TOLERANCE {
        max_y = 1.0;
    }
    [min_x, min_y, max_x - min_x, max_y - min_y]
}

/// Whole-pixel bounds of the unit span `lower…upper` on a side of `length` pixels (at least 1 px).
fn pixel_span(lower: f64, upper: f64, length: f64) -> (f64, f64) {
    let start = (lower * length).round().max(0.0).min(length - 1.0);
    let end = (upper * length).round().max(start + 1.0).min(length);
    (start, end)
}

// MARK: - Aspect ratio

/// The aspect ratio a crop keeps while it's edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CropAspect {
    Free,
    /// The ratio of the whole image.
    Original,
    Square,
    FourThree,
    SixteenNine,
    /// The ratio of the canvas size preset (only offered when one is selected).
    Canvas,
}

impl CropAspect {
    pub const ALL: [CropAspect; 6] =
        [CropAspect::Free, CropAspect::Original, CropAspect::Square, CropAspect::FourThree, CropAspect::SixteenNine, CropAspect::Canvas];

    /// Width / height (landscape for the fixed ratios), or `None` for [`CropAspect::Free`].
    pub fn ratio(self, image_pixel_size: [f64; 2], canvas_ratio: Option<f64>) -> Option<f64> {
        match self {
            CropAspect::Free => None,
            CropAspect::Original => (image_pixel_size[1] > 0.0).then(|| image_pixel_size[0] / image_pixel_size[1]),
            CropAspect::Square => Some(1.0),
            CropAspect::FourThree => Some(4.0 / 3.0),
            CropAspect::SixteenNine => Some(16.0 / 9.0),
            CropAspect::Canvas => canvas_ratio,
        }
    }

    /// Whether the ratio can be turned to portrait (or back).
    pub fn can_swap_orientation(self) -> bool { !matches!(self, CropAspect::Free | CropAspect::Square) }

    /// "16:9", "9:16" when swapped. `canvas_ratio_label` is the preset's label, such as "4:5".
    /// `tr` translates the English source strings (`"Free"`, `"Original"`, `"Canvas (%@)"`,
    /// `"Canvas"`); the `%@` of `"Canvas (%@)"` is replaced here.
    pub fn title(self, is_swapped: bool, canvas_ratio_label: Option<&str>, tr: impl Fn(&str) -> String) -> String {
        let ratio = |w: &str, h: &str| if is_swapped { format!("{h}:{w}") } else { format!("{w}:{h}") };
        match self {
            CropAspect::Free => tr("Free"),
            CropAspect::Original => tr("Original"),
            CropAspect::Square => "1:1".into(),
            CropAspect::FourThree => ratio("4", "3"),
            CropAspect::SixteenNine => ratio("16", "9"),
            CropAspect::Canvas => match canvas_ratio_label {
                Some(label) => {
                    let parts: Vec<&str> = label.split(':').collect();
                    let label = if parts.len() == 2 { ratio(parts[0], parts[1]) } else { label.to_string() };
                    tr("Canvas (%@)").replacen("%@", &label, 1)
                }
                None => tr("Canvas"),
            },
        }
    }
}

// MARK: - Geometry

/// A handle of the crop frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CropHandle {
    TopLeading,
    Top,
    TopTrailing,
    Trailing,
    BottomTrailing,
    Bottom,
    BottomLeading,
    Leading,
}

impl CropHandle {
    pub const ALL: [CropHandle; 8] = [
        CropHandle::TopLeading,
        CropHandle::Top,
        CropHandle::TopTrailing,
        CropHandle::Trailing,
        CropHandle::BottomTrailing,
        CropHandle::Bottom,
        CropHandle::BottomLeading,
        CropHandle::Leading,
    ];

    /// -1: moves the left edge, 1: the right edge, 0: neither.
    pub fn horizontal(self) -> i32 {
        match self {
            CropHandle::TopLeading | CropHandle::Leading | CropHandle::BottomLeading => -1,
            CropHandle::TopTrailing | CropHandle::Trailing | CropHandle::BottomTrailing => 1,
            CropHandle::Top | CropHandle::Bottom => 0,
        }
    }

    /// -1: moves the top edge, 1: the bottom edge, 0: neither.
    pub fn vertical(self) -> i32 {
        match self {
            CropHandle::TopLeading | CropHandle::Top | CropHandle::TopTrailing => -1,
            CropHandle::BottomLeading | CropHandle::Bottom | CropHandle::BottomTrailing => 1,
            CropHandle::Leading | CropHandle::Trailing => 0,
        }
    }

    pub fn is_corner(self) -> bool { self.horizontal() != 0 && self.vertical() != 0 }

    /// Position of the handle on the frame, in unit coordinates.
    pub fn unit_position(self) -> [f64; 2] { [(self.horizontal() + 1) as f64 / 2.0, (self.vertical() + 1) as f64 / 2.0] }
}

fn clamp(value: f64, lower: f64, upper: f64) -> f64 { value.max(lower).min(lower.max(upper)) }

fn max_x(r: [f64; 4]) -> f64 { r[0] + r[2] }
fn max_y(r: [f64; 4]) -> f64 { r[1] + r[3] }

/// The frame after dragging `handle` by `delta`, kept inside `bounds`, at least `minimum_size` on
/// each side and, when `aspect_ratio` (width / height) is given, at that ratio.
pub fn resize(rect: [f64; 4], handle: CropHandle, delta: [f64; 2], bounds: [f64; 4], aspect_ratio: Option<f64>, minimum_size: f64) -> [f64; 4] {
    let minimum = minimum_size.min(bounds[2]).min(bounds[3]).max(0.0);
    match aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) {
        None => free_resize(rect, handle, delta, bounds, minimum),
        Some(ratio) if handle.is_corner() => corner_resize(rect, handle, delta, bounds, ratio, minimum),
        Some(ratio) => edge_resize(rect, handle, delta, bounds, ratio, minimum),
    }
}

/// The frame moved by `delta`, kept inside `bounds`.
pub fn move_rect(rect: [f64; 4], delta: [f64; 2], bounds: [f64; 4]) -> [f64; 4] {
    let width = rect[2].min(bounds[2]);
    let height = rect[3].min(bounds[3]);
    [clamp(rect[0] + delta[0], bounds[0], max_x(bounds) - width), clamp(rect[1] + delta[1], bounds[1], max_y(bounds) - height), width, height]
}

/// The frame drawn by dragging from `anchor` to `point`, inside `bounds`, at `aspect_ratio` when
/// one is given (the longer side of the drag wins).
pub fn rect_from(anchor: [f64; 2], point: [f64; 2], bounds: [f64; 4], aspect_ratio: Option<f64>) -> [f64; 4] {
    let start = [clamp(anchor[0], bounds[0], max_x(bounds)), clamp(anchor[1], bounds[1], max_y(bounds))];
    let end = [clamp(point[0], bounds[0], max_x(bounds)), clamp(point[1], bounds[1], max_y(bounds))];
    let Some(ratio) = aspect_ratio.filter(|r| r.is_finite() && *r > 0.0) else {
        return [start[0].min(end[0]), start[1].min(end[1]), (end[0] - start[0]).abs(), (end[1] - start[1]).abs()];
    };
    let toward_right = point[0] >= anchor[0];
    let toward_bottom = point[1] >= anchor[1];
    let room_x = if toward_right { max_x(bounds) - start[0] } else { start[0] - bounds[0] };
    let room_y = if toward_bottom { max_y(bounds) - start[1] } else { start[1] - bounds[1] };
    let height = (end[1] - start[1]).abs().max((end[0] - start[0]).abs() / ratio).min(room_y).min(room_x / ratio);
    let width = height * ratio;
    [
        if toward_right { start[0] } else { start[0] - width },
        if toward_bottom { start[1] } else { start[1] - height },
        width,
        height,
    ]
}

/// The largest rect of `aspect_ratio` (width / height) inside `rect`, centered on it.
pub fn fit(aspect_ratio: f64, rect: [f64; 4]) -> [f64; 4] {
    if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 || rect[2] <= 0.0 || rect[3] <= 0.0 {
        return rect;
    }
    let (w, h) = if rect[2] / rect[3] > aspect_ratio { (rect[3] * aspect_ratio, rect[3]) } else { (rect[2], rect[2] / aspect_ratio) };
    [rect[0] + rect[2] / 2.0 - w / 2.0, rect[1] + rect[3] / 2.0 - h / 2.0, w, h]
}

fn free_resize(rect: [f64; 4], handle: CropHandle, delta: [f64; 2], bounds: [f64; 4], minimum: f64) -> [f64; 4] {
    let (mut x0, mut x1, mut y0, mut y1) = (rect[0], max_x(rect), rect[1], max_y(rect));
    match handle.horizontal() {
        -1 => x0 = clamp(x0 + delta[0], bounds[0], x1 - minimum),
        1 => x1 = clamp(x1 + delta[0], x0 + minimum, max_x(bounds)),
        _ => {}
    }
    match handle.vertical() {
        -1 => y0 = clamp(y0 + delta[1], bounds[1], y1 - minimum),
        1 => y1 = clamp(y1 + delta[1], y0 + minimum, max_y(bounds)),
        _ => {}
    }
    [x0, y0, x1 - x0, y1 - y0]
}

/// A corner follows the pointer projected on the frame's diagonal; the opposite corner stays put.
fn corner_resize(rect: [f64; 4], handle: CropHandle, delta: [f64; 2], bounds: [f64; 4], ratio: f64, minimum: f64) -> [f64; 4] {
    let (h, v) = (handle.horizontal(), handle.vertical());
    let anchor = [if h < 0 { max_x(rect) } else { rect[0] }, if v < 0 { max_y(rect) } else { rect[1] }];
    let width = rect[2] + delta[0] * h as f64;
    let height = rect[3] + delta[1] * v as f64;
    let projected = (width * ratio + height) / (ratio * ratio + 1.0);
    let room_x = if h > 0 { max_x(bounds) - anchor[0] } else { anchor[0] - bounds[0] };
    let room_y = if v > 0 { max_y(bounds) - anchor[1] } else { anchor[1] - bounds[1] };
    let max_height = room_y.min(room_x / ratio).max(0.0);
    let min_height = minimum.max(minimum / ratio).min(max_height);
    let new_height = clamp(projected, min_height, max_height);
    let new_width = new_height * ratio;
    [
        if h > 0 { anchor[0] } else { anchor[0] - new_width },
        if v > 0 { anchor[1] } else { anchor[1] - new_height },
        new_width,
        new_height,
    ]
}

/// An edge moves; the other dimension follows the ratio, centered, and stays inside the bounds.
fn edge_resize(rect: [f64; 4], handle: CropHandle, delta: [f64; 2], bounds: [f64; 4], ratio: f64, minimum: f64) -> [f64; 4] {
    let (h, v) = (handle.horizontal(), handle.vertical());
    if h != 0 {
        let anchor_x = if h > 0 { rect[0] } else { max_x(rect) };
        let proposed = rect[2] + delta[0] * h as f64;
        let room = if h > 0 { max_x(bounds) - anchor_x } else { anchor_x - bounds[0] };
        let max_width = room.min(bounds[3] * ratio).max(0.0);
        let width = clamp(proposed, minimum.max(minimum * ratio).min(max_width), max_width);
        let height = width / ratio;
        [
            if h > 0 { anchor_x } else { anchor_x - width },
            clamp(rect[1] + rect[3] / 2.0 - height / 2.0, bounds[1], max_y(bounds) - height),
            width,
            height,
        ]
    } else {
        let anchor_y = if v > 0 { rect[1] } else { max_y(rect) };
        let proposed = rect[3] + delta[1] * v as f64;
        let room = if v > 0 { max_y(bounds) - anchor_y } else { anchor_y - bounds[1] };
        let max_height = room.min(bounds[2] / ratio).max(0.0);
        let height = clamp(proposed, minimum.max(minimum / ratio).min(max_height), max_height);
        let width = height * ratio;
        [
            clamp(rect[0] + rect[2] / 2.0 - width / 2.0, bounds[0], max_x(bounds) - width),
            if v > 0 { anchor_y } else { anchor_y - height },
            width,
            height,
        ]
    }
}

// MARK: - Session

/// A crop being edited (Crop mode, `CropSession.swift`). It's view state: the document only
/// changes when the crop is applied, as one undo step.
#[derive(Clone, Debug, PartialEq)]
pub struct CropSession {
    /// The layer being cropped.
    pub item_id: u64,
    /// Size of the layer's whole image, in pixels: the space the frame is edited in.
    pub image_pixel_size: [f64; 2],
    /// The crop when the session started (Cancel keeps it).
    pub original_crop: LayerCrop,
    /// Width / height of the canvas size preset, when one is selected.
    pub canvas_ratio: Option<f64>,
    /// The preset's ratio label ("4:5"), for the aspect menu.
    pub canvas_ratio_label: Option<String>,
    /// The crop frame, in image pixels. Rounded to whole pixels when applied.
    pub pixel_rect: [f64; 4],
    aspect: CropAspect,
    is_orientation_swapped: bool,
    /// A handle or the frame is being dragged (the rule-of-thirds grid shows).
    pub is_adjusting: bool,
}

impl CropSession {
    pub fn new(item_id: u64, image_pixel_size: [f64; 2], crop: LayerCrop, canvas_ratio: Option<(f64, String)>) -> CropSession {
        let (canvas_ratio, canvas_ratio_label) = match canvas_ratio {
            Some((ratio, label)) => (Some(ratio), Some(label)),
            None => (None, None),
        };
        CropSession {
            item_id,
            image_pixel_size,
            original_crop: crop,
            canvas_ratio,
            canvas_ratio_label,
            pixel_rect: crop.pixel_rect(image_pixel_size),
            aspect: CropAspect::Free,
            is_orientation_swapped: false,
            is_adjusting: false,
        }
    }

    pub fn aspect(&self) -> CropAspect { self.aspect }

    pub fn is_orientation_swapped(&self) -> bool { self.is_orientation_swapped }

    /// The whole image, in pixels.
    pub fn bounds(&self) -> [f64; 4] { [0.0, 0.0, self.image_pixel_size[0], self.image_pixel_size[1]] }

    /// The ratio the frame keeps (width / height), or `None` when free.
    pub fn aspect_ratio(&self) -> Option<f64> {
        let ratio = self.aspect.ratio(self.image_pixel_size, self.canvas_ratio)?;
        Some(if self.is_orientation_swapped { 1.0 / ratio } else { ratio })
    }

    /// The aspect ratios offered (Canvas only with a canvas size preset).
    pub fn available_aspects(&self) -> Vec<CropAspect> {
        CropAspect::ALL.into_iter().filter(|a| *a != CropAspect::Canvas || self.canvas_ratio.is_some()).collect()
    }

    pub fn title(&self, aspect: CropAspect, tr: impl Fn(&str) -> String) -> String {
        aspect.title(aspect == self.aspect && self.is_orientation_swapped, self.canvas_ratio_label.as_deref(), tr)
    }

    /// The crop to apply.
    pub fn crop(&self) -> LayerCrop {
        let r = self.pixel_rect.map(f64::round);
        LayerCrop::from_pixel_rect(r, self.image_pixel_size)
    }

    /// Whether applying would change the layer.
    pub fn has_changes(&self) -> bool { self.crop() != self.original_crop }

    /// "1200 × 800 px", the size the crop keeps.
    pub fn pixel_size_description(&self) -> String {
        let r = self.crop().pixel_rect(self.image_pixel_size);
        format!("{} × {} px", r[2] as i64, r[3] as i64)
    }

    /// Applies an aspect ratio: the frame becomes the largest rect of that ratio inside the
    /// current frame. Fixed ratios start in the frame's orientation.
    pub fn set_aspect(&mut self, aspect: CropAspect) {
        self.aspect = aspect;
        self.is_orientation_swapped = match aspect {
            CropAspect::FourThree | CropAspect::SixteenNine => self.pixel_rect[3] > self.pixel_rect[2],
            _ => false,
        };
        self.fit_to_aspect();
    }

    /// Turns a fixed ratio from landscape to portrait, or back.
    pub fn swap_orientation(&mut self) {
        if !self.aspect.can_swap_orientation() {
            return;
        }
        self.is_orientation_swapped = !self.is_orientation_swapped;
        // Rotate the frame around its center first, so it doesn't shrink at every swap.
        let [x, y, w, h] = self.pixel_rect;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let rotated = [cx - h / 2.0, cy - w / 2.0, h, w];
        self.pixel_rect = intersection(rotated, self.bounds()).unwrap_or(self.bounds());
        self.fit_to_aspect();
    }

    /// Shows the whole image again (the frame stays at a fixed ratio, if one is chosen).
    pub fn reset(&mut self) {
        self.pixel_rect = self.bounds();
        self.fit_to_aspect();
    }

    /// Moves the frame by whole pixels (arrow keys).
    pub fn nudge(&mut self, dx: f64, dy: f64) { self.pixel_rect = move_rect(self.pixel_rect, [dx, dy], self.bounds()); }

    fn fit_to_aspect(&mut self) {
        let Some(ratio) = self.aspect_ratio() else { return };
        let fitted = fit(ratio, self.pixel_rect);
        // A frame that would end up tiny is fitted in the whole image instead.
        self.pixel_rect = if fitted[2] >= 8.0 && fitted[3] >= 8.0 { fitted } else { fit(ratio, self.bounds()) };
    }
}

/// The intersection of two rects, `None` if they don't overlap.
pub fn intersection(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = max_x(a).min(max_x(b));
    let y1 = max_y(a).min(max_y(b));
    (x1 >= x0 && y1 >= y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_rect_is_sanitized() {
        assert!(LayerCrop::from_unit_rect([0.0, 0.0, 0.0, 0.5]).is_full());
        assert!(LayerCrop::from_unit_rect([f64::NAN, 0.0, 1.0, 1.0]).is_full());
        let c = LayerCrop::from_unit_rect([-0.5, 0.25, 1.0, 2.0]);
        assert_eq!(c.unit_rect(), [0.0, 0.25, 0.5, 0.75]);
        // Rounding noise snaps to the edges.
        assert!(LayerCrop::from_unit_rect([1e-12, 0.0, 1.0, 1.0 - 1e-12]).is_full());
        // Negative sizes are standardized.
        assert_eq!(LayerCrop::from_unit_rect([0.5, 0.5, -0.25, -0.25]).unit_rect(), [0.25, 0.25, 0.25, 0.25]);
    }

    #[test]
    fn pixel_rect_is_whole_and_inside() {
        let c = LayerCrop::from_pixel_rect([10.0, 20.0, 30.0, 40.0], [100.0, 100.0]);
        assert_eq!(c.pixel_rect([100.0, 100.0]), [10.0, 20.0, 30.0, 40.0]);
        // At another resolution, rounded.
        assert_eq!(c.pixel_rect([50.0, 50.0]), [5.0, 10.0, 15.0, 20.0]);
        // At least one pixel.
        let tiny = LayerCrop::from_unit_rect([0.999, 0.999, 0.001, 0.001]);
        assert_eq!(tiny.pixel_rect([10.0, 10.0]), [9.0, 9.0, 1.0, 1.0]);
        assert_eq!(LayerCrop::FULL.pixel_rect([10.4, 3.0]), [0.0, 0.0, 10.0, 3.0]);
    }

    #[test]
    fn json_is_tolerant() {
        let c = LayerCrop::from_unit_rect([0.1, 0.2, 0.3, 0.4]);
        assert_eq!(LayerCrop::from_json(&c.to_json()), c);
        assert!(LayerCrop::from_json(&json!({"x": 0.1})).is_full());
        assert!(LayerCrop::from_json(&json!("nope")).is_full());
    }

    #[test]
    fn aspect_titles() {
        let tr = |s: &str| s.to_string();
        assert_eq!(CropAspect::SixteenNine.title(true, None, tr), "9:16");
        assert_eq!(CropAspect::Canvas.title(false, Some("4:5"), tr), "Canvas (4:5)");
        assert_eq!(CropAspect::Canvas.title(true, Some("4:5"), tr), "Canvas (5:4)");
        assert_eq!(CropAspect::Canvas.title(false, None, tr), "Canvas");
        assert_eq!(CropAspect::Original.ratio([200.0, 100.0], None), Some(2.0));
        assert!(!CropAspect::Square.can_swap_orientation());
    }

    #[test]
    fn free_resize_stays_inside_and_above_minimum() {
        let bounds = [0.0, 0.0, 100.0, 100.0];
        let r = resize([10.0, 10.0, 50.0, 50.0], CropHandle::TopLeading, [-30.0, -5.0], bounds, None, 8.0);
        assert_eq!(r, [0.0, 5.0, 60.0, 55.0]);
        let r = resize([10.0, 10.0, 50.0, 50.0], CropHandle::Trailing, [-100.0, 0.0], bounds, None, 8.0);
        assert_eq!(r, [10.0, 10.0, 8.0, 50.0]);
    }

    #[test]
    fn ratio_resize_keeps_the_ratio() {
        let bounds = [0.0, 0.0, 200.0, 100.0];
        let r = resize([0.0, 0.0, 40.0, 20.0], CropHandle::BottomTrailing, [100.0, 0.0], bounds, Some(2.0), 8.0);
        assert!((r[2] / r[3] - 2.0).abs() < 1e-9);
        assert_eq!([r[0], r[1]], [0.0, 0.0]);
        let r = resize([50.0, 40.0, 40.0, 20.0], CropHandle::Trailing, [300.0, 0.0], bounds, Some(2.0), 8.0);
        assert!((r[2] / r[3] - 2.0).abs() < 1e-9);
        assert!(r[0] + r[2] <= 200.0 + 1e-9 && r[1] >= 0.0 && r[1] + r[3] <= 100.0 + 1e-9);
    }

    #[test]
    fn move_fit_and_drawn_rects() {
        let bounds = [0.0, 0.0, 100.0, 100.0];
        assert_eq!(move_rect([80.0, 0.0, 30.0, 30.0], [50.0, -5.0], bounds), [70.0, 0.0, 30.0, 30.0]);
        assert_eq!(fit(1.0, [0.0, 0.0, 100.0, 50.0]), [25.0, 0.0, 50.0, 50.0]);
        assert_eq!(rect_from([50.0, 50.0], [10.0, 0.0], bounds, None), [10.0, 0.0, 40.0, 50.0]);
        let r = rect_from([10.0, 10.0], [90.0, 20.0], bounds, Some(2.0));
        assert_eq!(r, [10.0, 10.0, 80.0, 40.0]);
    }

    #[test]
    fn session_aspects() {
        let mut s = CropSession::new(1, [400.0, 300.0], LayerCrop::FULL, Some((0.8, "4:5".into())));
        assert!(!s.has_changes());
        s.set_aspect(CropAspect::Square);
        assert_eq!(s.pixel_rect, [50.0, 0.0, 300.0, 300.0]);
        assert!(s.has_changes());
        assert_eq!(s.pixel_size_description(), "300 × 300 px");
        s.set_aspect(CropAspect::SixteenNine);
        assert!(!s.is_orientation_swapped());
        s.swap_orientation();
        assert!(s.is_orientation_swapped());
        let r = s.aspect_ratio().unwrap();
        assert!((r - 9.0 / 16.0).abs() < 1e-9);
        assert!((s.pixel_rect[2] / s.pixel_rect[3] - r).abs() < 1e-9);
        s.reset();
        assert!((s.pixel_rect[2] / s.pixel_rect[3] - r).abs() < 1e-9);
        assert_eq!(s.available_aspects().len(), 6);
        s.set_aspect(CropAspect::Free);
        s.nudge(-1000.0, 0.0);
        assert_eq!(s.pixel_rect[0], 0.0);
        let without_canvas = CropSession::new(1, [10.0, 10.0], LayerCrop::FULL, None);
        assert_eq!(without_canvas.available_aspects().len(), 5);
    }
}
