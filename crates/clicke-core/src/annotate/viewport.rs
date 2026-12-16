//! Zoom and scroll of the annotation canvas (`AnnotationViewport.swift`). View coordinates are
//! points with the origin at the top left; the image is in its own points. Annotate is the one
//! place where the canvas pans and zooms.

use super::geometry::{Point, Rect};

/// Room kept free around the image, in view points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub image_size: [f64; 2],
    pub view_size: [f64; 2],
    pub insets: Insets,
    /// View points per image point.
    zoom: f64,
    /// The image point at the center of the free area.
    center: Point,
    /// Whether the image follows the view's size (until the user zooms or scrolls).
    is_fitting: bool,
}

impl Viewport {
    pub const MINIMUM_ZOOM: f64 = 0.05;
    pub const MAXIMUM_ZOOM: f64 = 16.0;
    /// ⌘+ and ⌘− go through these.
    pub const STEPS: [f64; 18] = [0.05, 0.1, 0.125, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0];
    /// How far the image can be scrolled past its edges, in view points.
    pub const OVERSCROLL: f64 = 40.0;

    pub fn new(image_size: [f64; 2], view_size: [f64; 2], insets: Insets) -> Viewport {
        let image_size = [image_size[0].max(1.0), image_size[1].max(1.0)];
        let mut viewport = Viewport { image_size, view_size, insets, zoom: 1.0, center: Point::new(image_size[0] / 2.0, image_size[1] / 2.0), is_fitting: true };
        viewport.zoom_to_fit();
        viewport
    }

    pub fn zoom(&self) -> f64 { self.zoom }
    pub fn center(&self) -> Point { self.center }
    pub fn is_fitting(&self) -> bool { self.is_fitting }

    /// The part of the view the image is centered in.
    pub fn available_rect(&self) -> Rect {
        let i = self.insets;
        Rect::new(i.left, i.top, (self.view_size[0] - i.left - i.right).max(1.0), (self.view_size[1] - i.top - i.bottom).max(1.0))
    }

    /// Where the image is, in view points.
    pub fn image_rect(&self) -> Rect {
        let available = self.available_rect();
        Rect::new(
            available.mid_x() - self.center.x * self.zoom,
            available.mid_y() - self.center.y * self.zoom,
            self.image_size[0] * self.zoom,
            self.image_size[1] * self.zoom,
        )
    }

    pub fn view_point(&self, image: Point) -> Point {
        let rect = self.image_rect();
        Point::new(rect.min_x() + image.x * self.zoom, rect.min_y() + image.y * self.zoom)
    }

    pub fn image_point(&self, view: Point) -> Point {
        let rect = self.image_rect();
        Point::new((view.x - rect.min_x()) / self.zoom, (view.y - rect.min_y()) / self.zoom)
    }

    pub fn view_rect(&self, image: Rect) -> Rect {
        let origin = self.view_point(image.origin());
        Rect::new(origin.x, origin.y, image.width * self.zoom, image.height * self.zoom)
    }

    pub fn image_rect_from_view(&self, view: Rect) -> Rect {
        let origin = self.image_point(view.origin());
        Rect::new(origin.x, origin.y, view.width / self.zoom, view.height / self.zoom)
    }

    /// The zoom that shows the whole image (never above 100 %).
    pub fn fit_zoom(&self) -> f64 {
        let available = self.available_rect().inset(12.0, 12.0);
        let (w, h) = if available.is_null() { (0.0, 0.0) } else { (available.width, available.height) };
        (w / self.image_size[0]).min(h / self.image_size[1]).clamp(Self::MINIMUM_ZOOM, 1.0)
    }

    pub fn zoom_to_fit(&mut self) {
        self.zoom = self.fit_zoom();
        self.center = Point::new(self.image_size[0] / 2.0, self.image_size[1] / 2.0);
        self.is_fitting = true;
    }

    /// Changes the zoom, keeping the image point under `anchor` (a view point) where it is.
    pub fn set_zoom(&mut self, zoom: f64, anchor: Option<Point>) {
        let zoom = zoom.clamp(Self::MINIMUM_ZOOM, Self::MAXIMUM_ZOOM);
        let available = self.available_rect();
        let anchor = anchor.unwrap_or(available.center());
        let fixed = self.image_point(anchor);
        self.zoom = zoom;
        // Put `fixed` back under `anchor`.
        self.center = Point::new(fixed.x - (anchor.x - available.mid_x()) / zoom, fixed.y - (anchor.y - available.mid_y()) / zoom);
        self.is_fitting = false;
        self.clamp();
    }

    /// The next step up or down from the current zoom.
    pub fn stepped_zoom(&self, up: bool) -> f64 {
        if up {
            Self::STEPS.into_iter().find(|s| *s > self.zoom + 0.001).unwrap_or(Self::MAXIMUM_ZOOM)
        } else {
            Self::STEPS.into_iter().rev().find(|s| *s < self.zoom - 0.001).unwrap_or(Self::MINIMUM_ZOOM)
        }
    }

    /// Scrolls by a distance in view points (content follows the fingers).
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.center = Point::new(self.center.x - dx / self.zoom, self.center.y - dy / self.zoom);
        self.is_fitting = false;
        self.clamp();
    }

    /// The view was resized: a fitting image fits again, otherwise the center stays.
    pub fn resize(&mut self, view_size: [f64; 2], insets: Insets) {
        if view_size == self.view_size && insets == self.insets {
            return;
        }
        self.view_size = view_size;
        self.insets = insets;
        if self.is_fitting { self.zoom_to_fit() } else { self.clamp() }
    }

    /// Keeps the image in view: centered on an axis where it's smaller than the free area,
    /// otherwise not scrolled further than `OVERSCROLL` past its edges.
    pub fn clamp(&mut self) {
        let available = self.available_rect();
        let zoom = self.zoom;
        let clamped = |value: f64, image: f64, view: f64| {
            let half = view / 2.0 / zoom;
            let margin = Self::OVERSCROLL / zoom;
            if image * zoom <= view {
                return image / 2.0;
            }
            value.max(half - margin).min(image - half + margin)
        };
        self.center = Point::new(clamped(self.center.x, self.image_size[0], available.width), clamped(self.center.y, self.image_size[1], available.height));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Viewport { Viewport::new([2000.0, 1000.0], [1000.0, 800.0], Insets::default()) }

    #[test]
    fn fits_the_image_and_never_enlarges_it() {
        let v = viewport();
        assert!((v.zoom() - 976.0 / 2000.0).abs() < 1e-9);
        assert!(v.is_fitting());
        let small = Viewport::new([100.0, 100.0], [1000.0, 800.0], Insets::default());
        assert_eq!(small.zoom(), 1.0);
        let r = small.image_rect();
        assert_eq!((r.mid_x(), r.mid_y()), (500.0, 400.0));
    }

    #[test]
    fn view_and_image_points_round_trip() {
        let mut v = viewport();
        v.set_zoom(2.0, Some(Point::new(300.0, 200.0)));
        let p = Point::new(123.0, 456.0);
        let back = v.image_point(v.view_point(p));
        assert!((back.x - p.x).abs() < 1e-9 && (back.y - p.y).abs() < 1e-9);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_anchor() {
        let mut v = viewport();
        let anchor = Point::new(600.0, 300.0);
        let before = v.image_point(anchor);
        v.set_zoom(1.5, Some(anchor));
        let after = v.image_point(anchor);
        assert!((before.x - after.x).abs() < 1e-6 && (before.y - after.y).abs() < 1e-6);
        assert!(!v.is_fitting());
    }

    #[test]
    fn steps_go_up_and_down() {
        let mut v = viewport();
        v.set_zoom(1.0, None);
        assert_eq!(v.stepped_zoom(true), 1.25);
        assert_eq!(v.stepped_zoom(false), 0.75);
        v.set_zoom(16.0, None);
        assert_eq!(v.stepped_zoom(true), Viewport::MAXIMUM_ZOOM);
    }

    #[test]
    fn panning_stops_past_the_edges() {
        let mut v = viewport();
        v.set_zoom(2.0, None);
        v.pan(1_000_000.0, 0.0);
        let r = v.image_rect();
        assert!((r.min_x() - Viewport::OVERSCROLL).abs() < 1e-6);
        // Smaller than the view: centered.
        v.set_zoom(0.1, None);
        v.pan(500.0, 500.0);
        assert!((v.image_rect().mid_x() - 500.0).abs() < 1e-6);
    }

    #[test]
    fn a_fitting_image_follows_resizes() {
        let mut v = viewport();
        v.resize([500.0, 400.0], Insets::default());
        assert!((v.zoom() - 476.0 / 2000.0).abs() < 1e-9);
        v.set_zoom(1.0, None);
        v.resize([800.0, 600.0], Insets::default());
        assert_eq!(v.zoom(), 1.0);
    }
}
