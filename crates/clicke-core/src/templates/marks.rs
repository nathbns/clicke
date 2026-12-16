//! What a template writes and draws over the canvas (the Swift templates' `AnnotationObject`s):
//! texts, pen strokes, frames, numbered badges and spotlights, in canvas points. Once applied
//! they become the image's annotations (editable in Annotate); the gallery's previews draw them
//! as they are.
//!
//! The styles are Annotate's defaults (`AnnotationTool.defaultStyle`, `TextPreset`), and a text's
//! box is the one Annotate lays it in (`AnnotationTextLayout.box`): its lines measured in its
//! font, plus the padding of its effect.

use super::rect::Rect;
use crate::color::Rgba;

/// What a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Text,
    Pen,
    Rectangle,
    Counter,
    Spotlight,
}

/// Where a mark is, in canvas points.
#[derive(Clone, Debug, PartialEq)]
pub enum MarkShape {
    Box(Rect),
    Stroke(Vec<[f64; 2]>),
}

/// The text looks the templates use (Annotate's `TextPreset`s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextPreset {
    /// Heavy, tight, with a soft shadow.
    Title,
    /// Semibold, no effect.
    Plain,
    /// Noteworthy bold, with an outline.
    Handwritten,
}

/// A text's effect (Annotate's `AnnotationTextEffect`, the ones the presets use).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEffect {
    None,
    Shadow,
    Outline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlignment {
    Left,
    Center,
    Right,
}

/// A text's font and effect (`AnnotationTypography`, for the presets above).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typography {
    /// `None`: the system font.
    pub family: Option<&'static str>,
    /// CSS weight (heavy 800, bold 700, semibold 600).
    pub weight: f64,
    /// In ems.
    pub letter_spacing: f64,
    /// Of the font's line height.
    pub line_height: f64,
    pub effect: TextEffect,
    pub effect_amount: f64,
    pub effect_opacity: f64,
    pub alignment: TextAlignment,
}

impl TextPreset {
    pub fn typography(self) -> Typography {
        let plain = Typography {
            family: None,
            weight: 600.0,
            letter_spacing: 0.0,
            line_height: 1.0,
            effect: TextEffect::None,
            effect_amount: 0.5,
            effect_opacity: 1.0,
            alignment: TextAlignment::Left,
        };
        match self {
            TextPreset::Title => Typography { weight: 800.0, letter_spacing: -0.02, line_height: 0.95, effect: TextEffect::Shadow, effect_amount: 0.4, effect_opacity: 0.4, ..plain },
            TextPreset::Plain => plain,
            TextPreset::Handwritten => Typography { family: Some("Noteworthy"), weight: 700.0, effect: TextEffect::Outline, effect_amount: 0.25, ..plain },
        }
    }

    /// The Swift raw value (`TextPreset`).
    pub fn raw(self) -> &'static str {
        match self {
            TextPreset::Title => "title",
            TextPreset::Plain => "plain",
            TextPreset::Handwritten => "handwritten",
        }
    }
}

/// How a mark looks (`AnnotationStyle`, the parts the templates set).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkStyle {
    pub color: Rgba,
    /// A stroke's width, a counter's diameter, a text's font size.
    pub size: f64,
    /// For texts.
    pub preset: TextPreset,
    pub alignment: TextAlignment,
}

/// Annotate's colors.
pub mod colors {
    use crate::color::Rgba;

    pub const RED: Rgba = Rgba::new(1.0, 0x3B as f64 / 255.0, 0x30 as f64 / 255.0, 1.0);
    pub const ORANGE: Rgba = Rgba::new(1.0, 0x95 as f64 / 255.0, 0.0, 1.0);
    pub const WHITE: Rgba = Rgba::WHITE;
    /// Near black (0x1D1D1F).
    pub const INK: Rgba = Rgba::new(0x1D as f64 / 255.0, 0x1D as f64 / 255.0, 0x1F as f64 / 255.0, 1.0);
    /// The system blue (0x0A84FF).
    pub const BLUE: Rgba = Rgba::new(0x0A as f64 / 255.0, 0x84 as f64 / 255.0, 1.0, 1.0);
    /// The marker red of Sketch (0xFF453A).
    pub const MARKER: Rgba = Rgba::new(1.0, 0x45 as f64 / 255.0, 0x3A as f64 / 255.0, 1.0);
}

impl MarkStyle {
    /// Each tool's default style (`AnnotationTool.defaultStyle`).
    pub fn default_for(kind: MarkKind) -> MarkStyle {
        let base = MarkStyle { color: colors::RED, size: 4.0, preset: TextPreset::Plain, alignment: TextAlignment::Left };
        match kind {
            MarkKind::Text => MarkStyle { size: 24.0, ..base },
            MarkKind::Counter => MarkStyle { size: 32.0, ..base },
            MarkKind::Rectangle | MarkKind::Pen => base,
            MarkKind::Spotlight => MarkStyle { color: colors::INK, size: 0.0, ..base },
        }
    }

    /// The default text style in `preset`, `color` and `size`.
    pub fn text(preset: TextPreset, color: Rgba, size: f64) -> MarkStyle { MarkStyle { preset, color, size, ..MarkStyle::default_for(MarkKind::Text) } }

    pub fn typography(&self) -> Typography { Typography { alignment: self.alignment, ..self.preset.typography() } }
}

/// A text, stroke, frame, badge or spotlight a template puts on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateMark {
    pub kind: MarkKind,
    pub shape: MarkShape,
    pub style: MarkStyle,
    /// A text's words (lines split by "\n").
    pub text: String,
    /// A counter's number.
    pub number: usize,
}

impl TemplateMark {
    pub fn new(kind: MarkKind, shape: MarkShape, style: MarkStyle) -> TemplateMark { TemplateMark { kind, shape, style, text: String::new(), number: 0 } }

    pub fn text(rect: Rect, style: MarkStyle, text: &str) -> TemplateMark { TemplateMark { text: text.to_owned(), ..TemplateMark::new(MarkKind::Text, MarkShape::Box(rect), style) } }

    pub fn counter(rect: Rect, style: MarkStyle, number: usize) -> TemplateMark { TemplateMark { number, ..TemplateMark::new(MarkKind::Counter, MarkShape::Box(rect), style) } }

    /// Its box, if it has one.
    pub fn rect(&self) -> Option<Rect> {
        match &self.shape {
            MarkShape::Box(r) => Some(*r),
            MarkShape::Stroke(_) => None,
        }
    }

    /// Moved by (`dx`, `dy`).
    pub fn offset(&self, dx: f64, dy: f64) -> TemplateMark {
        let shape = match &self.shape {
            MarkShape::Box(r) => MarkShape::Box(r.offset(dx, dy)),
            MarkShape::Stroke(points) => MarkShape::Stroke(points.iter().map(|p| [p[0] + dx, p[1] + dy]).collect()),
        };
        TemplateMark { shape, ..self.clone() }
    }
}

// MARK: - Measuring Texts

/// Measures text in a typography's font (the app's text system; tests use an estimate).
pub trait TextMeasure {
    /// The width of `line` at `size` points (its letter spacing included, trailing spaces not).
    fn width(&self, line: &str, typography: &Typography, size: f64) -> f64;
    /// The font's line height (ascent + descent + leading) at `size` points.
    fn line_height(&self, typography: &Typography, size: f64) -> f64;
}

/// Widths estimated from the letters (tests, and when no text system is at hand).
pub struct EstimatedMeasure;

impl TextMeasure for EstimatedMeasure {
    fn width(&self, line: &str, typography: &Typography, size: f64) -> f64 {
        let em: f64 = line.trim_end().chars().map(|c| if c == ' ' { 0.28 } else if c.is_uppercase() { 0.68 } else { 0.56 }).sum();
        let bold = 1.0 + (typography.weight - 400.0).max(0.0) / 4000.0;
        (em * bold + typography.letter_spacing * line.trim_end().chars().count() as f64) * size
    }

    fn line_height(&self, _: &Typography, size: f64) -> f64 { (size * 1.2).ceil() }
}

/// The outline's stroke (half of it is outside the glyphs).
pub fn outline_stroke(typography: &Typography, size: f64) -> f64 { (size * (0.04 + typography.effect_amount * 0.36)).max(1.5) }

/// Space between the text and the box's edges (`TextEffectMetrics.padding`).
pub fn text_padding(typography: &Typography, size: f64) -> [f64; 2] {
    let em = match typography.effect {
        TextEffect::None => [0.06, 0.04],
        TextEffect::Shadow => [0.12, 0.08],
        TextEffect::Outline => {
            let half = outline_stroke(typography, size) / size / 2.0;
            [(half + 0.03).max(0.14), half.max(0.1)]
        }
    };
    [em[0] * size, em[1] * size]
}

/// The box a text needs at `origin` (`AnnotationTextLayout.box`).
pub fn text_box(text: &str, style: &MarkStyle, origin: [f64; 2], measure: &dyn TextMeasure) -> Rect {
    let size = style.size.max(1.0);
    let typography = style.typography();
    let padding = text_padding(&typography, size);
    let first = measure.line_height(&typography, size).ceil();
    let line_height = if typography.line_height == 1.0 { first } else { first * typography.line_height };
    let lines: Vec<&str> = text.split('\n').collect();
    // An empty text still has the width of a caret's room.
    let block = lines.iter().filter(|l| !l.is_empty()).map(|l| measure.width(l, &typography, size)).fold(size * 0.3, f64::max);
    let height = first + line_height * (lines.len().max(1) - 1) as f64;
    Rect::new(origin[0], origin[1], (block + padding[0] * 2.0).ceil(), (height + padding[1] * 2.0).ceil())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_texts_box_holds_its_lines_and_padding() {
        let style = MarkStyle::text(TextPreset::Plain, colors::WHITE, 20.0);
        let one = text_box("Hello", &style, [10.0, 20.0], &EstimatedMeasure);
        let two = text_box("Hello\nHello", &style, [10.0, 20.0], &EstimatedMeasure);
        assert_eq!((one.x, one.y), (10.0, 20.0));
        assert_eq!(one.w, two.w);
        assert!(two.h > one.h * 1.8);
        // The outline's padding is wider than a plain text's.
        let note = MarkStyle::text(TextPreset::Handwritten, colors::WHITE, 20.0);
        assert!(text_box("Hello", &note, [0.0, 0.0], &EstimatedMeasure).h > one.h);
    }
}
