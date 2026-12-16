//! Helpers for the annotation tests (`AnnotateTestSupport.swift`): objects and models.

use super::color::AnnotationColor;
use super::geometry::{Point, Rect};
use super::model::AnnotationModel;
use super::object::{AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape};
use super::style::AnnotationStyle;

pub fn object(kind: AnnotationKind, shape: AnnotationShape, style: AnnotationStyle) -> AnnotationObject {
    AnnotationObject { id: AnnotationId::random(), kind, shape, style, text: String::new(), number: 0, seed: 42 }
}

pub fn boxed(kind: AnnotationKind, rect: Rect) -> AnnotationObject { object(kind, AnnotationShape::Box(rect), AnnotationStyle::default()) }

pub fn boxed_with(kind: AnnotationKind, rect: Rect, style: AnnotationStyle) -> AnnotationObject { object(kind, AnnotationShape::Box(rect), style) }

pub fn counter(rect: Rect, number: i64) -> AnnotationObject {
    let mut object = boxed(AnnotationKind::Counter, rect);
    object.number = number;
    object
}

/// A red 5-point arrow without shadow.
pub fn arrow(x0: f64, y0: f64, x1: f64, y1: f64) -> AnnotationObject { bent_arrow(x0, y0, x1, y1, 0.0) }

pub fn bent_arrow(x0: f64, y0: f64, x1: f64, y1: f64, bend: f64) -> AnnotationObject {
    let style = AnnotationStyle { has_shadow: false, ..AnnotationStyle::new(AnnotationColor::RED, 5.0) };
    object(AnnotationKind::Arrow, AnnotationShape::Segment { start: Point::new(x0, y0), end: Point::new(x1, y1), bend }, style)
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect { Rect::new(x, y, w, h) }

pub fn point(x: f64, y: f64) -> Point { Point::new(x, y) }

/// An editor model on a 400 × 300 image that remembers nothing.
pub fn model() -> AnnotationModel { model_with(400.0, 300.0, Vec::new()) }

pub fn model_with(width: f64, height: f64, objects: Vec<AnnotationObject>) -> AnnotationModel {
    install_test_engine();
    AnnotationModel::new([width, height], objects, None)
}

/// The text engine of the core tests: the rough stand-in, plus the weights of Georgia (regular
/// and bold, as on macOS) so nearest-weight logic can be tested.
struct TestEngine;

impl super::text::TextEngine for TestEngine {
    fn metrics(&self, font: &super::text::FontRequest) -> super::text::FontMetrics { super::text::RoughEngine.metrics(font) }

    fn shape(&self, line: &str, font: &super::text::FontRequest, kern: f64) -> super::text::ShapedLine { super::text::RoughEngine.shape(line, font, kern) }

    fn available_weights(&self, family: &super::typography::FontFamily) -> Vec<super::typography::FontWeight> {
        use super::typography::FontWeight as W;
        match family.raw() {
            "Georgia" => vec![W::Regular, W::Bold],
            _ => Vec::new(),
        }
    }
}

/// Installs [`TestEngine`] (once per test process).
pub fn install_test_engine() { super::text::install(Box::new(TestEngine)); }
