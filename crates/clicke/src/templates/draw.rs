//! The templates' marks drawn over a preview, as Annotate draws its objects
//! (`AnnotationRenderer`): texts in their font with their effect, frames, numbered badges, pen
//! strokes and spotlights. Once a template is applied the marks are the image's annotations;
//! here they only show in the gallery's tiles. Also the text measure the templates lay out with.

use std::sync::Arc;

use clicke_core::color::Rgba;
use clicke_core::templates::marks::{MarkKind, MarkShape, TemplateMark, TextAlignment, TextEffect, TextMeasure, Typography, outline_stroke, text_padding};
use clicke_core::templates::Rect;
use rune::{Color, El, FillRule, Family, LineCap, Shape, TextStyle, el, text};

use crate::editor::canvas::color;

/// Text measured with Core Text, in the typography's font (`AnnotationTextLayout`).
pub struct CoreTextMeasure;

impl TextMeasure for CoreTextMeasure {
    fn width(&self, line: &str, typography: &Typography, size: f64) -> f64 {
        clicke_mac::text_metrics::line_width(line, typography.family, typography.weight, size, typography.letter_spacing * size)
    }

    fn line_height(&self, typography: &Typography, size: f64) -> f64 { clicke_mac::text_metrics::line_height(typography.family, typography.weight, size) }
}

/// Softness of a spotlight's edge and its corner radius, in points (`AnnotationRenderer`).
const SPOTLIGHT_SOFTNESS: f64 = 5.0;
const SPOTLIGHT_CORNER_RADIUS: f64 = 8.0;
const SPOTLIGHT_STEPS: usize = 8;
/// How dark a spotlight makes the rest (`AnnotationStyle.dimming`'s default).
const DIMMING: f64 = 0.55;

/// The marks over a canvas of `canvas` points, at `zoom` view points per canvas point.
pub fn marks(marks: &[TemplateMark], canvas: [f64; 2], zoom: f64) -> El {
    let mut layer = el().size((canvas[0] * zoom) as f32, (canvas[1] * zoom) as f32).clip_rounded(0.0).a11y_hidden();
    // Spotlights first: they dim what's under the other marks.
    let openings: Vec<Rect> = marks.iter().filter(|m| m.kind == MarkKind::Spotlight).filter_map(TemplateMark::rect).collect();
    if !openings.is_empty() {
        layer = layer.child(spotlights(&openings, canvas, zoom));
    }
    for (index, mark) in marks.iter().enumerate() {
        let drawn = match mark.kind {
            MarkKind::Spotlight => continue,
            MarkKind::Text => text_mark(mark, zoom),
            MarkKind::Rectangle => rectangle(mark, zoom),
            MarkKind::Counter => counter(mark, zoom),
            MarkKind::Pen => pen(mark, canvas, zoom),
        };
        if let Some(drawn) = drawn {
            layer = layer.child(drawn.key(format!("mark-{index}")));
        }
    }
    layer
}

/// [`marks`] as an export overlay.
pub fn overlay(marks_: Vec<TemplateMark>, canvas: [f64; 2]) -> crate::editor::render::Overlay { Arc::new(move |zoom| marks(&marks_, canvas, zoom)) }

/// Light colors (yellow, white…) take dark text and outlines (`AnnotationColor.isLight`).
pub fn is_light(c: Rgba) -> bool {
    let linear = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(c.red) + 0.7152 * linear(c.green) + 0.0722 * linear(c.blue) > 0.45
}

/// Black or white, whichever reads best on `c` (`AnnotationColor.contrasting`).
pub fn contrasting(c: Rgba) -> Rgba { if is_light(c) { clicke_core::templates::marks::colors::INK } else { Rgba::WHITE } }

fn placed(rect: Rect, zoom: f64) -> El { el().absolute((rect.x * zoom) as f32, (rect.y * zoom) as f32).size((rect.w * zoom) as f32, (rect.h * zoom) as f32) }

/// A text in its box: each line at its place, in the typography's font, with its effect.
fn text_mark(mark: &TemplateMark, zoom: f64) -> Option<El> {
    let rect = mark.rect()?;
    let size = mark.style.size.max(1.0);
    let typography = mark.style.typography();
    let measure = CoreTextMeasure;
    let padding = text_padding(&typography, size);
    let first = measure.line_height(&typography, size).ceil();
    let line_height = if typography.line_height == 1.0 { first } else { first * typography.line_height };
    let lines: Vec<&str> = mark.text.split('\n').collect();
    let block = rect.w - padding[0] * 2.0;
    let style = TextStyle {
        size: (size * zoom) as f32,
        weight: typography.weight as f32,
        family: typography.family.map_or(Family::Sans, Family::Named),
        line_height: (first * zoom) as f32,
        tracking: (typography.letter_spacing * size * zoom) as f32,
        ..TextStyle::new(0.0, 0.0)
    };
    let ink = color(mark.style.color);
    let mut out = placed(rect, zoom);
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let width = measure.width(line, &typography, size);
        let free = (block - width).max(0.0);
        let x = padding[0]
            + match typography.alignment {
                TextAlignment::Left => 0.0,
                TextAlignment::Center => free / 2.0,
                TextAlignment::Right => free,
            };
        let y = padding[1] + line_height * i as f64;
        let mut t = text(line.to_string()).font(style).color(ink).nowrap().absolute((x * zoom) as f32, (y * zoom) as f32);
        match typography.effect {
            TextEffect::None => {}
            TextEffect::Shadow => {
                let offset = size * (0.02 + typography.effect_amount * 0.08);
                let blur = size * (0.04 + typography.effect_amount * 0.3);
                t = t.text_shadow(0.0, (offset * zoom) as f32, (blur * zoom) as f32, Color::BLACK.alpha(typography.effect_opacity as f32));
            }
            TextEffect::Outline => {
                let width = outline_stroke(&typography, size) / 2.0;
                t = t.text_stroke((width * zoom) as f32, color(contrasting(mark.style.color)));
            }
        }
        out = out.child(t);
    }
    Some(out)
}

/// A frame: a rounded rectangle stroked on its edges.
fn rectangle(mark: &TemplateMark, zoom: f64) -> Option<El> {
    let rect = mark.rect()?;
    let width = mark.style.size.max(0.5);
    let radius = (width * 1.3).max(3.0).min(rect.w.min(rect.h) / 2.0);
    // The stroke straddles the edges, as a stroked path does.
    let outer = Rect::new(rect.x - width / 2.0, rect.y - width / 2.0, rect.w + width, rect.h + width);
    Some(placed(outer, zoom).radius(((radius + width / 2.0) * zoom) as f32).border((width * zoom) as f32, color(mark.style.color)))
}

/// A numbered badge: a disc of the color, a fine contrasting ring, its number.
fn counter(mark: &TemplateMark, zoom: f64) -> Option<El> {
    let rect = mark.rect()?;
    let diameter = rect.w.min(rect.h);
    let circle = Rect::new(rect.x + (rect.w - diameter) / 2.0, rect.y + (rect.h - diameter) / 2.0, diameter, diameter);
    let label = mark.number.to_string();
    let ratio = match label.chars().count() {
        0 | 1 => 0.54,
        2 => 0.46,
        3 => 0.36,
        _ => 0.3,
    };
    let key = mark.style.color;
    let ring_color = contrasting(key);
    let ring = (diameter * 0.055).max(1.0);
    let number = text(label).font(TextStyle::new((diameter * ratio * zoom) as f32, 700.0).family(Family::Named("SF Pro Rounded"))).color(color(ring_color)).nowrap();
    Some(
        placed(circle, zoom)
            .radius((diameter / 2.0 * zoom) as f32)
            .fill(color(key))
            .border((ring * zoom) as f32, color(Rgba { alpha: if is_light(key) { 0.18 } else { 0.9 }, ..ring_color }))
            .shadow((2.0 * zoom) as f32, (6.0 * zoom) as f32, Color::BLACK.alpha(0.32))
            .items_center()
            .justify_center()
            .child(number),
    )
}

/// A freehand stroke.
fn pen(mark: &TemplateMark, canvas: [f64; 2], zoom: f64) -> Option<El> {
    let MarkShape::Stroke(points) = &mark.shape else { return None };
    if points.len() < 2 {
        return None;
    }
    let points: Vec<[f32; 2]> = points.iter().map(|p| [(p[0] * zoom) as f32, (p[1] * zoom) as f32]).collect();
    let shape = Shape::new().stroke_with(points, false, (mark.style.size * zoom) as f32, LineCap::Round, color(mark.style.color));
    Some(el().absolute(0.0, 0.0).size((canvas[0] * zoom) as f32, (canvas[1] * zoom) as f32).shape(shape))
}

/// Everything outside the openings dimmed, with a soft edge drawn in rings.
fn spotlights(openings: &[Rect], canvas: [f64; 2], zoom: f64) -> El {
    let rounded = |r: Rect, outset: f64| -> String {
        let r = Rect::new((r.x - outset) * zoom, (r.y - outset) * zoom, (r.w + outset * 2.0) * zoom, (r.h + outset * 2.0) * zoom);
        let radius = ((SPOTLIGHT_CORNER_RADIUS + outset) * zoom).min(r.w.min(r.h) / 2.0);
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        format!(
            "M{} {}H{}A{radius} {radius} 0 0 1 {x1} {}V{}A{radius} {radius} 0 0 1 {} {y1}H{}A{radius} {radius} 0 0 1 {x0} {}V{}A{radius} {radius} 0 0 1 {} {y0}Z",
            x0 + radius,
            y0,
            x1 - radius,
            y0 + radius,
            y1 - radius,
            x1 - radius,
            x0 + radius,
            y1 - radius,
            y0 + radius,
            x0 + radius
        )
    };
    let openings_at = |outset: f64| openings.iter().map(|r| rounded(*r, outset)).collect::<String>();
    let (w, h) = (canvas[0] * zoom, canvas[1] * zoom);
    let mut shape = Shape::new();
    let mut inner = openings_at(0.0);
    for step in 0..SPOTLIGHT_STEPS {
        let outer = openings_at(SPOTLIGHT_SOFTNESS * (step + 1) as f64 / SPOTLIGHT_STEPS as f64);
        let t = (step as f64 + 0.5) / SPOTLIGHT_STEPS as f64;
        let alpha = DIMMING * t * t * (3.0 - 2.0 * t);
        shape = shape.fill_svg_with(&format!("{outer}{inner}"), FillRule::EvenOdd, Color::BLACK.alpha(alpha as f32));
        inner = outer;
    }
    shape = shape.fill_svg_with(&format!("M0 0H{w}V{h}H0Z{inner}"), FillRule::EvenOdd, Color::BLACK.alpha(DIMMING as f32));
    el().absolute(0.0, 0.0).size(w as f32, h as f32).shape(shape)
}
