//! Text annotations laid out (`AnnotationText.swift`): glyph outlines (and underlines,
//! strikethroughs) as one path, so outlines, glows and shadows draw crisply at any scale, and the
//! lines and box. The canvas, the export and the text field use the same layout.
//!
//! Fonts are the platform's: the app installs a [`TextEngine`] ([`install`]; Core Text on the
//! Mac) that measures fonts and shapes lines; the layout math is here. Without an engine (unit
//! tests) a rough one stands in. Coordinates are in points, origin at the box's top left, y down.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::geometry::{Point, Rect, shadow};
use super::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use super::style::AnnotationStyle;
use super::typography::{AnnotationTypography, BackgroundShape, FontFamily, FontWeight, TextEffect};

// MARK: - Engine

/// One step of an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathOp {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

/// A font: a family at a weight, upright or italic, at a size in points.
#[derive(Clone, Debug, PartialEq)]
pub struct FontRequest {
    pub family: FontFamily,
    pub weight: FontWeight,
    pub italic: bool,
    pub size: f64,
}

/// A font's measures, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FontMetrics {
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
    pub x_height: f64,
    pub cap_height: f64,
    /// Below the baseline is negative (Core Text's sign).
    pub underline_position: f64,
    pub underline_thickness: f64,
    /// An italic was asked for and the family has none: glyphs are slanted.
    pub slants_italic: bool,
}

/// A glyph of a shaped line.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapedGlyph {
    /// An outline in glyph space (y up, origin on the baseline), drawn at `x` from the line's
    /// start and `y` above the baseline.
    Outline { x: f64, y: f64, path: Arc<[PathOp]> },
    /// A glyph without an outline (color emoji): drawn as text, `size` points.
    Bitmap { x: f64, y: f64, text: String, size: f64 },
}

/// A line of text shaped in a font.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapedLine {
    /// Its typographic width, trailing spaces included.
    pub width: f64,
    pub trailing_whitespace: f64,
    pub glyphs: Vec<ShapedGlyph>,
}

/// Measures fonts and shapes lines (Core Text on the Mac). Thread-safe: exports lay out off the
/// main thread.
pub trait TextEngine: Send + Sync {
    fn metrics(&self, font: &FontRequest) -> FontMetrics;
    /// `line` in `font`, `kern` points after each letter.
    fn shape(&self, line: &str, font: &FontRequest, kern: f64) -> ShapedLine;
    /// The weights a family has (empty: any, or unknown).
    fn available_weights(&self, _family: &FontFamily) -> Vec<FontWeight> { Vec::new() }
}

static ENGINE: OnceLock<Box<dyn TextEngine>> = OnceLock::new();

/// Installs the platform's text engine (once, at launch).
pub fn install(engine: Box<dyn TextEngine>) {
    if ENGINE.set(engine).is_ok() {
        cache().lock().map(|mut c| c.clear()).ok();
    }
}

fn engine() -> &'static dyn TextEngine {
    match ENGINE.get() {
        Some(engine) => engine.as_ref(),
        None => &RoughEngine,
    }
}

/// The weights `family` has (empty when unknown).
pub fn available_weights(family: &FontFamily) -> Vec<FontWeight> { engine().available_weights(family) }

/// The slant given to faces without an italic: tan 12°.
pub const SYNTHETIC_ITALIC_SHEAR: f64 = 0.2126;

// MARK: - Layout

/// A text annotation laid out.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    /// Glyph outlines, underlines and strikethroughs.
    pub path: Vec<PathOp>,
    /// Glyphs without an outline, drawn as text; their positions are baseline origins in the box.
    pub bitmap_glyphs: Vec<(Point, String, f64)>,
    /// The whole box: text plus the effect's padding.
    pub size: [f64; 2],
    /// Where the first line's top left is, in the box.
    pub text_origin: Point,
    /// The text alone: the widest line by the lines' height.
    pub text_size: [f64; 2],
    /// The font asked for.
    pub font: FontRequest,
    /// Extra space after each letter, in points.
    pub kern: f64,
    /// Distance between baselines.
    pub line_height: f64,
    /// The first line's height: the font's own line height.
    pub first_line_height: f64,
    pub ascent: f64,
    pub descent: f64,
    pub x_height: f64,
    pub lines: Vec<LaidLine>,
    /// Corner radius of the background effect.
    pub corner_radius: f64,
    /// Half the outline's width (outline effect), 0 otherwise.
    pub outline_width: f64,
    /// The font has no italic: glyphs are slanted.
    pub slants_italic: bool,
    /// Where glyphs and decorations paint, in the box (null when there are none).
    pub ink_bounds: Rect,
}

/// One line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaidLine {
    /// Where it starts, in the box (its alignment applied).
    pub x: f64,
    pub baseline: f64,
    /// Its width, trailing spaces excluded.
    pub width: f64,
}

impl TextLayout {
    /// Lays out `text` for `style` (font size `style.size`, typography `style.typography`).
    /// Layouts are kept for a while: the canvas lays out every text at every frame.
    pub fn make(text: &str, style: &AnnotationStyle) -> Arc<TextLayout> {
        let key = (text.to_string(), style.size.to_bits(), style.typography.clone());
        if let Some(layout) = cache().lock().ok().and_then(|c| c.get(&key)) {
            return layout;
        }
        let layout = Arc::new(compute(text, style.size, &style.typography));
        if let Ok(mut c) = cache().lock() {
            c.store(key, layout.clone());
        }
        layout
    }

    /// The box a text annotation needs at `origin`.
    pub fn rect(text: &str, style: &AnnotationStyle, origin: Point) -> Rect {
        let size = TextLayout::make(text, style).size;
        Rect::new(origin.x, origin.y, size[0], size[1])
    }
}

fn compute(text: &str, size: f64, typography: &AnnotationTypography) -> TextLayout {
    let font_size = size.max(1.0);
    let font = FontRequest { family: typography.family.clone(), weight: typography.weight, italic: typography.is_italic, size: font_size };
    let engine = engine();
    let m = engine.metrics(&font);
    let first_line_height = (m.ascent + m.descent + m.leading).ceil();
    let line_height = if typography.line_height == 1.0 { first_line_height } else { first_line_height * typography.line_height };
    let kern = typography.letter_spacing * font_size;
    let padding = effect::padding(typography, font_size);
    let shear = if m.slants_italic { SYNTHETIC_ITALIC_SHEAR } else { 0.0 };

    // Every line, even the empty last one being typed.
    let display = typography.text_case.display(text);
    let line_texts: Vec<&str> = display.split('\n').collect();
    let shaped: Vec<Option<(ShapedLine, f64)>> = line_texts
        .iter()
        .map(|line| {
            if line.is_empty() {
                return None;
            }
            let shaped = engine.shape(line, &font, kern);
            // Trailing spaces hang past the alignment, as in the text field.
            let visible = (shaped.width - shaped.trailing_whitespace).max(0.0);
            Some((shaped, visible))
        })
        .collect();
    // An empty text (being typed) still has the width of a caret's room.
    let block_width = shaped.iter().flatten().map(|(s, _)| s.width).fold(0.0, f64::max).max(font_size * 0.3);

    let mut path = Vec::new();
    let mut bitmaps = Vec::new();
    let mut lines = Vec::new();
    let mut ink = Rect::NULL;
    let decoration = m.underline_thickness.max(font_size * 0.06);
    for (index, entry) in shaped.iter().enumerate() {
        let baseline = padding[1] + m.ascent + index as f64 * line_height;
        let Some((line, visible)) = entry else {
            lines.push(LaidLine { x: padding[0] + block_width * typography.alignment.factor(), baseline, width: 0.0 });
            continue;
        };
        let x0 = padding[0] + (block_width - visible) * typography.alignment.factor();
        lines.push(LaidLine { x: x0, baseline, width: *visible });
        for glyph in &line.glyphs {
            match glyph {
                ShapedGlyph::Outline { x, y, path: outline } => {
                    let (tx, ty) = (x0 + x, baseline - y);
                    // Glyph space is y up: flip it onto the baseline (and slant it).
                    let place = |p: Point| Point::new(p.x + shear * p.y + tx, -p.y + ty);
                    for op in outline.iter() {
                        path.push(match *op {
                            PathOp::Move(p) => PathOp::Move(place(p)),
                            PathOp::Line(p) => PathOp::Line(place(p)),
                            PathOp::Quad(c, p) => PathOp::Quad(place(c), place(p)),
                            PathOp::Cubic(c1, c2, p) => PathOp::Cubic(place(c1), place(c2), place(p)),
                            PathOp::Close => PathOp::Close,
                        });
                    }
                }
                ShapedGlyph::Bitmap { x, y, text, size } => {
                    let origin = Point::new(x0 + x, baseline - y);
                    ink = ink.union(Rect::new(origin.x, origin.y - size, size * 1.2, size * 1.25));
                    bitmaps.push((origin, text.clone(), *size));
                }
            }
        }
        if *visible > 0.0 {
            if typography.is_underlined {
                push_rect(&mut path, Rect::new(x0, baseline - m.underline_position - decoration / 2.0, *visible, decoration));
            }
            if typography.is_struck_through {
                push_rect(&mut path, Rect::new(x0, baseline - m.x_height * 0.5 - decoration / 2.0, *visible, decoration));
            }
        }
    }
    ink = ink.union(path_bounds(&path));

    let text_height = first_line_height + line_height * (line_texts.len().max(1) - 1) as f64;
    let box_size = [(block_width + padding[0] * 2.0).ceil(), (text_height + padding[1] * 2.0).ceil()];
    TextLayout {
        path,
        bitmap_glyphs: bitmaps,
        size: box_size,
        text_origin: Point::new(padding[0], padding[1]),
        text_size: [block_width, text_height],
        font,
        kern,
        line_height,
        first_line_height,
        ascent: m.ascent,
        descent: m.descent,
        x_height: m.x_height,
        lines,
        corner_radius: effect::corner_radius(typography, font_size, box_size[1], first_line_height + padding[1] * 2.0),
        outline_width: if typography.effect == TextEffect::Outline { effect::outline_stroke(typography, font_size) / 2.0 } else { 0.0 },
        slants_italic: m.slants_italic,
        ink_bounds: ink,
    }
}

fn push_rect(path: &mut Vec<PathOp>, r: Rect) {
    path.push(PathOp::Move(Point::new(r.min_x(), r.min_y())));
    path.push(PathOp::Line(Point::new(r.max_x(), r.min_y())));
    path.push(PathOp::Line(Point::new(r.max_x(), r.max_y())));
    path.push(PathOp::Line(Point::new(r.min_x(), r.max_y())));
    path.push(PathOp::Close);
}

/// The bounds of a path's points (control points included, like `boundingBoxOfPath`).
pub fn path_bounds(path: &[PathOp]) -> Rect {
    let mut points = Vec::new();
    for op in path {
        match *op {
            PathOp::Move(p) | PathOp::Line(p) => points.push(p),
            PathOp::Quad(c, p) => points.extend([c, p]),
            PathOp::Cubic(a, b, p) => points.extend([a, b, p]),
            PathOp::Close => {}
        }
    }
    super::geometry::bounds(&points)
}

/// Everything a text annotation paints, effects included: its box, glyphs reaching past it, and
/// how far its effect spreads.
pub fn painted_bounds(object: &AnnotationObject) -> Rect {
    let AnnotationShape::Box(rect) = object.shape else { return super::geometry::frame(object) };
    let layout = TextLayout::make(&object.text, &object.style);
    let painted = rect.union(layout.ink_bounds.offset(rect.min_x(), rect.min_y()));
    let outset = effect::outset(&object.style);
    painted.inset(-outset, -outset)
}

// MARK: - Effect Metrics

/// The sizes of text effects, in points, proportional to the font size: a text keeps its look
/// when it's resized.
pub mod effect {
    use super::*;

    /// Space between the text and the box's edges.
    pub fn padding(typography: &AnnotationTypography, size: f64) -> [f64; 2] {
        let amount = typography.effect_amount;
        let em = match typography.effect {
            TextEffect::None => [0.06, 0.04],
            TextEffect::Shadow | TextEffect::Glow => [0.12, 0.08],
            TextEffect::Outline => {
                let half = outline_stroke(typography, size) / size / 2.0;
                [0.14f64.max(half + 0.03), 0.1f64.max(half)]
            }
            TextEffect::Highlight => [0.16, 0.06],
            // A pill's round ends need more room.
            TextEffect::Background => [0.15 + amount * 0.6 + if typography.background_shape == BackgroundShape::Pill { 0.18 } else { 0.0 }, 0.06 + amount * 0.3],
        };
        [em[0] * size, em[1] * size]
    }

    /// The outline's stroke (half of it is outside the glyphs).
    pub fn outline_stroke(typography: &AnnotationTypography, size: f64) -> f64 { (size * (0.04 + typography.effect_amount * 0.36)).max(1.5) }

    pub fn shadow_blur(typography: &AnnotationTypography, size: f64) -> f64 { size * (0.04 + typography.effect_amount * 0.3) }

    pub fn shadow_offset(typography: &AnnotationTypography, size: f64) -> f64 { size * (0.02 + typography.effect_amount * 0.08) }

    pub fn glow_radius(typography: &AnnotationTypography, size: f64) -> f64 { size * (0.06 + typography.effect_amount * 0.45) }

    /// The background's corner radius. A pill is round at the ends of a single line, and keeps
    /// that radius for several lines.
    pub fn corner_radius(typography: &AnnotationTypography, size: f64, box_height: f64, line_box_height: f64) -> f64 {
        if typography.effect != TextEffect::Background {
            return 0.0;
        }
        let radius = match typography.background_shape {
            BackgroundShape::Rounded => size * 0.42,
            BackgroundShape::Pill => line_box_height / 2.0,
            BackgroundShape::Square => size * 0.1,
        };
        radius.min(box_height / 2.0)
    }

    /// The marker behind one line: from below the baseline up to the x-height or, with a larger
    /// amount, the ascenders.
    pub fn highlight_band(line: &LaidLine, layout: &TextLayout, typography: &AnnotationTypography, size: f64) -> Option<Rect> {
        if line.width <= 0.0 {
            return None;
        }
        let amount = typography.effect_amount;
        let low = layout.x_height * 0.55;
        let top = line.baseline - (low + (layout.ascent * 0.95 - low) * amount);
        let bottom = line.baseline + layout.descent * 0.45;
        let overhang = size * 0.1;
        Some(Rect::new(line.x - overhang, top, line.width + overhang * 2.0, (bottom - top).max(1.0)))
    }

    /// How far a text paints past its box and glyphs.
    pub fn outset(style: &AnnotationStyle) -> f64 {
        let typography = &style.typography;
        let size = style.size;
        let mut outset = 4.0;
        match typography.effect {
            TextEffect::Outline => outset += outline_stroke(typography, size) / 2.0,
            TextEffect::Shadow => outset += shadow_blur(typography, size) * 1.5 + shadow_offset(typography, size),
            TextEffect::Glow => outset += glow_radius(typography, size) * 1.5,
            TextEffect::None | TextEffect::Background | TextEffect::Highlight => {}
        }
        if typography.effect.accepts_drop_shadow() && style.has_shadow {
            outset += shadow::extent(AnnotationKind::Text, size);
        }
        outset
    }
}

// MARK: - Counter Label

/// The number inside a counter: SF Pro Rounded bold, sized to its circle, its cap height
/// centered. Outlines in a box of `diameter` at the origin (y down), and glyphs without one.
pub fn counter_label(label: &str, diameter: f64) -> (Vec<PathOp>, Vec<(Point, String, f64)>) {
    let ratio = match label.chars().count() {
        0 | 1 => 0.54,
        2 => 0.46,
        3 => 0.36,
        _ => 0.3,
    };
    let font = FontRequest { family: FontFamily::system_rounded(), weight: FontWeight::Bold, italic: false, size: (diameter * ratio).max(0.5) };
    let engine = engine();
    let metrics = engine.metrics(&font);
    let line = engine.shape(label, &font, 0.0);
    let x0 = (diameter - line.width) / 2.0;
    let baseline = (diameter + metrics.cap_height) / 2.0;
    let mut path = Vec::new();
    let mut bitmaps = Vec::new();
    for glyph in &line.glyphs {
        match glyph {
            ShapedGlyph::Outline { x, y, path: outline } => {
                let (tx, ty) = (x0 + x, baseline - y);
                let place = |p: Point| Point::new(p.x + tx, -p.y + ty);
                for op in outline.iter() {
                    path.push(match *op {
                        PathOp::Move(p) => PathOp::Move(place(p)),
                        PathOp::Line(p) => PathOp::Line(place(p)),
                        PathOp::Quad(c, p) => PathOp::Quad(place(c), place(p)),
                        PathOp::Cubic(c1, c2, p) => PathOp::Cubic(place(c1), place(c2), place(p)),
                        PathOp::Close => PathOp::Close,
                    });
                }
            }
            ShapedGlyph::Bitmap { x, y, text, size } => bitmaps.push((Point::new(x0 + x, baseline - y), text.clone(), *size)),
        }
    }
    (path, bitmaps)
}

// MARK: - Layout Cache

type Key = (String, u64, AnnotationTypography);

/// The last layouts made (the canvas lays out every text at every frame).
struct LayoutCache {
    layouts: HashMap<Key, Arc<TextLayout>>,
    /// Keys, least recently stored first.
    order: Vec<Key>,
}

const CAPACITY: usize = 96;

impl LayoutCache {
    fn get(&self, key: &Key) -> Option<Arc<TextLayout>> { self.layouts.get(key).cloned() }

    fn store(&mut self, key: Key, layout: Arc<TextLayout>) {
        if self.layouts.insert(key.clone(), layout).is_none() {
            self.order.push(key);
        }
        if self.order.len() > CAPACITY {
            let evicted: Vec<Key> = self.order.drain(..self.order.len() - CAPACITY).collect();
            for key in evicted {
                self.layouts.remove(&key);
            }
        }
    }

    fn clear(&mut self) {
        self.layouts.clear();
        self.order.clear();
    }
}

fn cache() -> &'static Mutex<LayoutCache> {
    static CACHE: OnceLock<Mutex<LayoutCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(LayoutCache { layouts: HashMap::new(), order: Vec::new() }))
}

// MARK: - Rough Engine

/// Stands in for the platform's engine where there's none (unit tests): every letter is a box
/// 0.55 em wide (spaces 0.25 em), ascent 0.8 em, descent 0.2 em.
pub(crate) struct RoughEngine;

impl TextEngine for RoughEngine {
    fn metrics(&self, font: &FontRequest) -> FontMetrics {
        let s = font.size;
        FontMetrics {
            ascent: s * 0.8,
            descent: s * 0.2,
            leading: 0.0,
            x_height: s * 0.5,
            cap_height: s * 0.7,
            underline_position: -s * 0.1,
            underline_thickness: s * 0.05,
            slants_italic: font.italic,
        }
    }

    fn shape(&self, line: &str, font: &FontRequest, kern: f64) -> ShapedLine {
        let s = font.size;
        let mut x = 0.0;
        let mut glyphs = Vec::new();
        for c in line.chars() {
            let advance = if c == ' ' { s * 0.25 } else { s * 0.55 };
            if c != ' ' {
                let w = advance * 0.8;
                let path: Arc<[PathOp]> = Arc::from(vec![
                    PathOp::Move(Point::new(0.0, 0.0)),
                    PathOp::Line(Point::new(w, 0.0)),
                    PathOp::Line(Point::new(w, s * 0.7)),
                    PathOp::Line(Point::new(0.0, s * 0.7)),
                    PathOp::Close,
                ]);
                glyphs.push(ShapedGlyph::Outline { x, y: 0.0, path });
            }
            x += advance + kern;
        }
        let trailing = line.chars().rev().take_while(|c| *c == ' ').count() as f64 * (s * 0.25 + kern);
        ShapedLine { width: x, trailing_whitespace: trailing, glyphs }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::typography::{TextAlignment, TextPreset};

    fn style(size: f64) -> AnnotationStyle { AnnotationStyle::new(crate::annotate::AnnotationColor::RED, size).with_preset(TextPreset::Plain) }

    #[test]
    fn longer_texts_are_wider_and_more_lines_taller() {
        let short = TextLayout::make("Hi", &style(24.0));
        let long = TextLayout::make("Hello, world", &style(24.0));
        let two = TextLayout::make("Hello\nworld", &style(24.0));
        assert!(long.size[0] > short.size[0]);
        assert!(two.size[1] > long.size[1]);
        assert_eq!(two.lines.len(), 2);
        assert!(two.lines[1].baseline - two.lines[0].baseline == two.line_height);
    }

    #[test]
    fn an_empty_text_still_has_room_for_the_caret() {
        let layout = TextLayout::make("", &style(20.0));
        assert!(layout.size[0] >= 6.0);
        assert!(layout.ink_bounds.is_null());
    }

    #[test]
    fn alignment_moves_shorter_lines() {
        let mut centered = style(20.0);
        centered.typography.alignment = TextAlignment::Center;
        let layout = TextLayout::make("A\nlonger line", &centered);
        let (short, long) = (layout.lines[0], layout.lines[1]);
        assert!((short.x + short.width / 2.0 - (long.x + long.width / 2.0)).abs() < 0.01);
    }

    #[test]
    fn effects_pad_the_box() {
        let plain = TextLayout::make("Hi", &style(30.0));
        let label = TextLayout::make("Hi", &style(30.0).with_preset(TextPreset::Label));
        assert!(label.size[0] > plain.size[0] && label.size[1] > plain.size[1]);
        assert!(label.corner_radius > 0.0);
    }
}
