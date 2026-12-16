//! Where Redact's image sits in its canvas, at a zoom (`RedactionViewport.swift`): fitted in the
//! view, or larger than it and scrolled. Points are view points, pixels the image's pixels; both
//! with a top-left origin.

use crate::text::Rect;

/// Maps between canvas points and the image's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTransform {
    /// Where the image is drawn, in canvas points.
    pub image_rect: Rect,
    /// Canvas points per image pixel.
    pub scale: f64,
}

impl CanvasTransform {
    pub fn pixel_point(&self, point: [f64; 2]) -> [f64; 2] {
        [(point[0] - self.image_rect.x) / self.scale, (point[1] - self.image_rect.y) / self.scale]
    }

    pub fn view_point(&self, pixel: [f64; 2]) -> [f64; 2] { [self.image_rect.x + pixel[0] * self.scale, self.image_rect.y + pixel[1] * self.scale] }

    pub fn view_rect(&self, rect: &Rect) -> Rect {
        Rect::new(self.image_rect.x + rect.x * self.scale, self.image_rect.y + rect.y * self.scale, rect.w * self.scale, rect.h * self.scale)
    }

    /// A length in points, in image pixels.
    pub fn pixels(&self, points: f64) -> f64 { points / self.scale.max(f64::EPSILON) }
}

/// The image at a zoom in a container: its place in the (scrolled) content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLayout {
    /// The visible area.
    pub container_size: [f64; 2],
    /// The scrolled content: the image and its padding, at least as large as the container.
    pub content_size: [f64; 2],
    /// The image in the content.
    pub transform: CanvasTransform,
    /// The zoom shown, relative to the image's size in points (1 is actual size).
    pub zoom: f64,
}

impl CanvasLayout {
    /// Space around the image; presses that start there still draw, clamped to the image.
    pub const PADDING: f64 = 32.0;
    /// Zooms the user can choose, relative to the image's size in points.
    pub const ZOOM_RANGE: (f64, f64) = (0.1, 8.0);
    /// Steps of Zoom In and Zoom Out.
    pub const ZOOM_STEPS: [f64; 14] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];

    /// - `zoom`: relative to the image's size in points, or `None` to fit the image in the
    ///   container (never larger than twice its size in points).
    pub fn new(pixel_size: [f64; 2], pixels_per_point: f64, container_size: [f64; 2], zoom: Option<f64>) -> CanvasLayout {
        let pixels_per_point = pixels_per_point.max(f64::EPSILON);
        let padding = Self::PADDING;
        let scale = match zoom {
            Some(zoom) => zoom.clamp(Self::ZOOM_RANGE.0, Self::ZOOM_RANGE.1) / pixels_per_point,
            None => {
                let available = [(container_size[0] - padding * 2.0).max(1.0), (container_size[1] - padding * 2.0).max(1.0)];
                let fit = (available[0] / pixel_size[0].max(1.0)).min(available[1] / pixel_size[1].max(1.0));
                fit.min(2.0 / pixels_per_point)
            }
        };
        let image_size = [pixel_size[0] * scale, pixel_size[1] * scale];
        let content_size =
            [container_size[0].max((image_size[0] + padding * 2.0).ceil()), container_size[1].max((image_size[1] + padding * 2.0).ceil())];
        let image_rect = Rect::new(
            ((content_size[0] - image_size[0]) / 2.0).round(),
            ((content_size[1] - image_size[1]) / 2.0).round(),
            image_size[0],
            image_size[1],
        );
        CanvasLayout { container_size, content_size, transform: CanvasTransform { image_rect, scale }, zoom: scale * pixels_per_point }
    }

    /// Whether the content is larger than the container (it scrolls).
    pub fn scrolls(&self) -> bool { self.content_size[0] > self.container_size[0] + 0.5 || self.content_size[1] > self.container_size[1] + 0.5 }

    /// The image pixel at `point` of the container, with the content scrolled to `offset`.
    pub fn pixel_at(&self, point: [f64; 2], offset: [f64; 2]) -> [f64; 2] { self.transform.pixel_point([point[0] + offset[0], point[1] + offset[1]]) }

    /// The scroll offset that puts image pixel `pixel` at `point` of the container, as close as
    /// the content allows.
    pub fn offset_keeping(&self, pixel: [f64; 2], point: [f64; 2]) -> [f64; 2] {
        let target = self.transform.view_point(pixel);
        self.clamped([target[0] - point[0], target[1] - point[1]])
    }

    /// The smallest scroll from `offset` that shows `rect` (image pixels) whole, or as much of it
    /// as fits, with a margin.
    pub fn offset_revealing(&self, rect: &Rect, offset: [f64; 2]) -> [f64; 2] {
        let view = self.transform.view_rect(rect).inset(-24.0, -24.0);
        let axis = |offset: f64, min: f64, max: f64, length: f64| {
            if max - min > length || min < offset {
                min
            } else if max > offset + length {
                max - length
            } else {
                offset
            }
        };
        self.clamped([
            axis(offset[0], view.min_x(), view.max_x(), self.container_size[0]),
            axis(offset[1], view.min_y(), view.max_y(), self.container_size[1]),
        ])
    }

    /// `offset` kept inside the content.
    pub fn clamped(&self, offset: [f64; 2]) -> [f64; 2] {
        [
            offset[0].min((self.content_size[0] - self.container_size[0]).max(0.0)).max(0.0),
            offset[1].min((self.content_size[1] - self.container_size[1]).max(0.0)).max(0.0),
        ]
    }

    /// The next zoom step up or down from `zoom`.
    pub fn stepped_zoom(zoom: f64, up: bool) -> f64 {
        if up {
            Self::ZOOM_STEPS.into_iter().find(|s| *s > zoom * 1.01).unwrap_or(Self::ZOOM_RANGE.1)
        } else {
            Self::ZOOM_STEPS.into_iter().rev().find(|s| *s < zoom * 0.99).unwrap_or(Self::ZOOM_RANGE.0)
        }
    }
}

/// The zoom and scroll of Redact's canvas, kept by the mode while the canvas is rebuilt.
///
/// The scroll is kept as the image pixel shown at the view's center, so the same pixels stay in
/// view when the view is resized or shown again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    /// Relative to the image's size in points, or `None` to fit the image in the view.
    pub zoom: Option<f64>,
    /// The image pixel at the view's center when the content scrolls; `None`: the image's center.
    pub center: Option<[f64; 2]>,
}

impl Viewport {
    pub fn is_fitting(&self) -> bool { self.zoom.is_none() }

    /// The canvas's layout in a view of `container` points.
    pub fn layout(&self, pixel_size: [f64; 2], pixels_per_point: f64, container: [f64; 2]) -> CanvasLayout {
        CanvasLayout::new(pixel_size, pixels_per_point, container, self.zoom)
    }

    /// Where the content is scrolled to in `layout` (zero when it doesn't scroll).
    pub fn offset(&self, layout: &CanvasLayout) -> [f64; 2] {
        if !layout.scrolls() {
            return [0.0, 0.0];
        }
        let image = layout.transform.image_rect;
        let pixel = self.center.unwrap_or([image.w / layout.transform.scale / 2.0, image.h / layout.transform.scale / 2.0]);
        layout.offset_keeping(pixel, [layout.container_size[0] / 2.0, layout.container_size[1] / 2.0])
    }

    /// Scrolls `layout` to `offset` (clamped).
    fn scroll_to(&mut self, layout: &CanvasLayout, offset: [f64; 2]) {
        let offset = layout.clamped(offset);
        self.center = Some(layout.pixel_at([layout.container_size[0] / 2.0, layout.container_size[1] / 2.0], offset));
    }

    /// Sets the zoom, keeping the pixel under `anchor` (a point of the view; its center when
    /// `None`) where it is.
    pub fn set_zoom(&mut self, zoom: f64, anchor: Option<[f64; 2]>, layout: &CanvasLayout, pixel_size: [f64; 2], pixels_per_point: f64) {
        let zoom = zoom.clamp(CanvasLayout::ZOOM_RANGE.0, CanvasLayout::ZOOM_RANGE.1);
        let anchor = anchor.unwrap_or([layout.container_size[0] / 2.0, layout.container_size[1] / 2.0]);
        let pixel = layout.pixel_at(anchor, self.offset(layout));
        self.zoom = Some(zoom);
        let next = self.layout(pixel_size, pixels_per_point, layout.container_size);
        if next.scrolls() {
            let offset = next.offset_keeping(pixel, anchor);
            self.scroll_to(&next, offset);
        } else {
            self.center = None;
        }
    }

    /// The next zoom step up or down from the one shown.
    pub fn step(&mut self, up: bool, layout: &CanvasLayout, pixel_size: [f64; 2], pixels_per_point: f64) {
        self.set_zoom(CanvasLayout::stepped_zoom(layout.zoom, up), None, layout, pixel_size, pixels_per_point);
    }

    pub fn zoom_to_fit(&mut self) {
        self.zoom = None;
        self.center = None;
    }

    pub fn can_zoom_in(layout: &CanvasLayout) -> bool { layout.zoom < CanvasLayout::ZOOM_RANGE.1 * 0.99 }
    pub fn can_zoom_out(layout: &CanvasLayout) -> bool { layout.zoom > CanvasLayout::ZOOM_RANGE.0 * 1.01 }

    /// Scrolls by `delta` points (a wheel or trackpad: positive moves the content right and
    /// down). `false` when the content doesn't scroll.
    pub fn scroll_by(&mut self, layout: &CanvasLayout, delta: [f64; 2]) -> bool {
        if !layout.scrolls() {
            return false;
        }
        let offset = self.offset(layout);
        self.scroll_to(layout, [offset[0] - delta[0], offset[1] - delta[1]]);
        true
    }

    /// Scrolls just enough to show `rect` (image pixels), when the content scrolls.
    pub fn reveal(&mut self, layout: &CanvasLayout, rect: &Rect) {
        if !layout.scrolls() {
            return;
        }
        let offset = self.offset(layout);
        let target = layout.offset_revealing(rect, offset);
        if target != offset {
            self.scroll_to(layout, target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_never_enlarges_beyond_twice_the_point_size() {
        let layout = CanvasLayout::new([200.0, 100.0], 2.0, [1000.0, 800.0], None);
        assert_eq!(layout.zoom, 2.0);
        assert_eq!(layout.content_size, [1000.0, 800.0]);
        assert!(!layout.scrolls());
        assert_eq!(layout.transform.image_rect, Rect::new(400.0, 350.0, 200.0, 100.0));

        let large = CanvasLayout::new([4000.0, 2000.0], 2.0, [1064.0, 800.0], None);
        assert_eq!(large.transform.image_rect.w, 1000.0);
        assert!(!large.scrolls());
    }

    #[test]
    fn zooming_scrolls_and_keeps_the_pixel_under_the_anchor() {
        let container = [800.0, 600.0];
        let layout = CanvasLayout::new([4000.0, 2000.0], 2.0, container, Some(1.0));
        assert!(layout.scrolls());
        assert_eq!(layout.transform.scale, 0.5);
        assert_eq!(layout.content_size, [2000.0 + CanvasLayout::PADDING * 2.0, 1000.0 + CanvasLayout::PADDING * 2.0]);

        let pixel = [2000.0, 1000.0];
        let center = [400.0, 300.0];
        let offset = layout.offset_keeping(pixel, center);
        let back = layout.pixel_at(center, offset);
        assert!((back[0] - pixel[0]).abs() < 0.01 && (back[1] - pixel[1]).abs() < 0.01);

        // Clamped to the content.
        assert_eq!(layout.offset_keeping([0.0, 0.0], center), [0.0, 0.0]);

        // Revealing an area scrolls just enough.
        let area = Rect::new(3800.0, 1800.0, 100.0, 100.0);
        let revealed = layout.offset_revealing(&area, [0.0, 0.0]);
        assert!(revealed[0] > 0.0 && revealed[1] > 0.0);
        let view = layout.transform.view_rect(&area);
        assert!(view.min_x() >= revealed[0] && view.max_x() <= revealed[0] + container[0]);
        assert!(view.min_y() >= revealed[1] && view.max_y() <= revealed[1] + container[1]);
        assert_eq!(layout.offset_revealing(&Rect::new(10.0, 10.0, 10.0, 10.0), [0.0, 0.0]), [0.0, 0.0]);
    }

    #[test]
    fn zoom_steps() {
        assert_eq!(CanvasLayout::stepped_zoom(1.0, true), 1.25);
        assert_eq!(CanvasLayout::stepped_zoom(1.0, false), 0.75);
        assert_eq!(CanvasLayout::stepped_zoom(0.4, true), 0.5);
        assert_eq!(CanvasLayout::stepped_zoom(8.0, true), 8.0);
        let pixels = [200.0, 100.0];
        let layout = CanvasLayout::new(pixels, 2.0, [800.0, 600.0], None);
        let mut viewport = Viewport::default();
        viewport.set_zoom(100.0, None, &layout, pixels, 2.0);
        assert_eq!(viewport.zoom, Some(CanvasLayout::ZOOM_RANGE.1));
        viewport.zoom_to_fit();
        assert!(viewport.is_fitting());
        // From the fitted zoom (2), the next step.
        viewport.step(true, &layout, pixels, 2.0);
        assert_eq!(viewport.zoom, Some(3.0));
    }

    #[test]
    fn zooming_keeps_the_center_and_scrolling_is_clamped() {
        let pixels = [4000.0, 2000.0];
        let container = [800.0, 600.0];
        let mut viewport = Viewport::default();
        let fitted = viewport.layout(pixels, 2.0, container);
        assert_eq!(viewport.offset(&fitted), [0.0, 0.0]);
        viewport.set_zoom(1.0, None, &fitted, pixels, 2.0);
        let zoomed = viewport.layout(pixels, 2.0, container);
        let center = zoomed.pixel_at([400.0, 300.0], viewport.offset(&zoomed));
        assert!((center[0] - 2000.0).abs() < 1.0 && (center[1] - 1000.0).abs() < 1.0, "{center:?}");
        assert_eq!(zoomed.zoom, 1.0);

        // Pinching at the top-left corner keeps the pixel there.
        let anchor = [100.0, 100.0];
        let under = zoomed.pixel_at(anchor, viewport.offset(&zoomed));
        viewport.set_zoom(2.0, Some(anchor), &zoomed, pixels, 2.0);
        let closer = viewport.layout(pixels, 2.0, container);
        let still = closer.pixel_at(anchor, viewport.offset(&closer));
        assert!((still[0] - under[0]).abs() < 0.5 && (still[1] - under[1]).abs() < 0.5, "{still:?} {under:?}");

        assert!(viewport.scroll_by(&closer, [100_000.0, 0.0]));
        assert_eq!(viewport.offset(&closer)[0], 0.0);
        assert!(!viewport.scroll_by(&fitted, [10.0, 10.0]));

        // Revealing an area far away scrolls to it.
        let area = Rect::new(3800.0, 1800.0, 100.0, 100.0);
        viewport.reveal(&closer, &area);
        let offset = viewport.offset(&closer);
        let view = closer.transform.view_rect(&area);
        assert!(view.min_x() >= offset[0] && view.max_x() <= offset[0] + container[0]);
        assert!(view.min_y() >= offset[1] && view.max_y() <= offset[1] + container[1]);

        // Resized: the same pixel stays at the center.
        let before = closer.pixel_at([400.0, 300.0], offset);
        let wider = viewport.layout(pixels, 2.0, [1000.0, 700.0]);
        let after = wider.pixel_at([500.0, 350.0], viewport.offset(&wider));
        assert!((after[0] - before[0]).abs() < 0.5 && (after[1] - before[1]).abs() < 0.5);
    }
}
