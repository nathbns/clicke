//! Draws annotations (`AnnotationRenderer.swift`, `AnnotationRenderer+Text.swift`) as Rune
//! elements over the image: the canvas shows this tree at its zoom, the export renders the same
//! tree offscreen at the image's pixel size, so what's applied is what was on screen.
//!
//! Order: hidden areas first (they replace the pixels underneath), then the spotlights'
//! dimming, then everything else back to front. Highlighters multiply with what's under them
//! (the image and the annotations before them). Shadows are the shape's silhouette in black,
//! blurred and moved down; Core Graphics' shadow blur is about twice the Gaussian's sigma.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use clicke_core::annotate::color::AnnotationColor;
use clicke_core::annotate::geometry::{self, Point, Rect, shadow};
use clicke_core::annotate::object::{AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape};
use clicke_core::annotate::paths::{self, SPOTLIGHT_SOFTNESS};
use clicke_core::annotate::style::{AnnotationFill, ArrowStyle, CensorMode};
use clicke_core::annotate::text::{self as layout, PathOp, TextLayout};
use clicke_core::annotate::typography::TextEffect;
use rune::{BlendMode, Color, El, FillRule, ImageFilter, LineCap, LineJoin, Path, Pixels, Shape, StrokeStyle, TextStyle, el, text};

use crate::editor::canvas::{gray, srgb};

/// A hidden area's patch, ready to draw.
#[derive(Clone)]
pub struct Patch {
    /// Where the grid is drawn, in image points (it may overhang the area: it's clipped).
    pub rect: Rect,
    pub mode: CensorMode,
    pub grid: Pixels,
    pub smoothed: Option<Pixels>,
}

/// What to draw, and how large.
pub struct Paint<'a> {
    pub objects: &'a [AnnotationObject],
    /// The image's size in points.
    pub canvas_size: [f64; 2],
    /// View points per image point.
    pub zoom: f64,
    /// Device pixels per view point (hidden areas cover whole pixels).
    pub device_scale: f64,
    /// The image under the annotations, for the magnifiers (`None`: they show their color).
    pub base: Option<&'a Pixels>,
    /// Draws `base` under everything (`false`: the annotations alone, over the Studio's
    /// composition).
    pub draws_base: bool,
    /// The hidden areas' patches (a missing one draws gray: never the pixels underneath).
    pub patches: &'a HashMap<AnnotationId, Patch>,
}

/// Maps image points into an element's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub zoom: f64,
    pub origin: [f64; 2],
}

impl Frame {
    pub fn new(zoom: f64) -> Frame { Frame { zoom, origin: [0.0, 0.0] } }
    pub fn point(&self, p: Point) -> [f32; 2] { [(self.origin[0] + p.x * self.zoom) as f32, (self.origin[1] + p.y * self.zoom) as f32] }
    pub fn len(&self, v: f64) -> f32 { (v * self.zoom) as f32 }
    /// `r` in this frame: x, y, width, height.
    pub fn rect(&self, r: Rect) -> [f64; 4] { [self.origin[0] + r.x * self.zoom, self.origin[1] + r.y * self.zoom, r.width * self.zoom, r.height * self.zoom] }
    fn shifted(&self, by: [f64; 2]) -> Frame { Frame { zoom: self.zoom, origin: [self.origin[0] + by[0], self.origin[1] + by[1]] } }
    pub fn path(&self, ops: &[PathOp]) -> Path { self.path_at(ops, Point::new(0.0, 0.0)) }
    /// `ops` (relative to `at`, in image points) as a path in this frame.
    fn path_at(&self, ops: &[PathOp], at: Point) -> Path {
        let p = |q: Point| self.point(Point::new(q.x + at.x, q.y + at.y));
        let mut path = Path::new();
        for op in ops {
            path = match *op {
                PathOp::Move(a) => path.move_to(p(a)),
                PathOp::Line(a) => path.line_to(p(a)),
                PathOp::Quad(c, a) => path.quad_to(p(c), p(a)),
                PathOp::Cubic(c1, c2, a) => path.cubic_to(p(c1), p(c2), p(a)),
                PathOp::Close => path.close(),
            };
        }
        path
    }
}

/// An annotation color as Rune's (linear) color.
pub fn color(c: AnnotationColor) -> Color { srgb(c.red, c.green, c.blue, c.alpha) }

/// The image with its annotations, `canvas_size × zoom` points large.
pub fn compose(p: &Paint) -> El {
    let frame = Frame::new(p.zoom);
    let [w, h] = [p.canvas_size[0] * p.zoom, p.canvas_size[1] * p.zoom];
    let canvas = Rect::new(0.0, 0.0, p.canvas_size[0], p.canvas_size[1]);
    let visible = |o: &AnnotationObject| geometry::painted_bounds(o).intersects(canvas.inset(-20.0, -20.0));
    let mut children: Vec<El> = p.base.filter(|_| p.draws_base).map(|base| el().absolute(0.0, 0.0).size(w as f32, h as f32).pixels(base)).into_iter().collect();
    let censors: Vec<&AnnotationObject> = p.objects.iter().filter(|o| o.kind == AnnotationKind::Censor).collect();
    children.extend(censors.iter().filter(|o| visible(o)).filter_map(|o| censor(p, o, frame)));
    let spotlights: Vec<&AnnotationObject> = p.objects.iter().filter(|o| o.kind == AnnotationKind::Spotlight).collect();
    if !spotlights.is_empty() {
        children.push(dimming(&spotlights, frame, [w, h]));
    }
    for object in p.objects.iter().filter(|o| !matches!(o.kind, AnnotationKind::Censor | AnnotationKind::Spotlight) && visible(o)) {
        children.push(match object.kind {
            AnnotationKind::Magnifier => magnifier(p, object, &censors, frame),
            _ => annotation(object, frame),
        });
    }
    el().size(w as f32, h as f32).clip_rounded(0.0).children(children)
}

/// One annotation (no hidden area, spotlight or magnifier), its shadow under it.
pub fn annotation(object: &AnnotationObject, frame: Frame) -> El {
    let bounds = geometry::painted_bounds(object);
    placed(frame, bounds, |f| {
        let mut layers = Vec::new();
        let strength = match (object.kind, object.style.typography.effect) {
            (AnnotationKind::Text, TextEffect::Outline) => 0.7,
            _ => 1.0,
        };
        let casts_shadow = object.style.has_shadow
            && (object.kind != AnnotationKind::Text || object.style.typography.effect == TextEffect::Outline)
            && object.kind != AnnotationKind::Highlighter;
        if casts_shadow && let Some(silhouette) = shapes(object, f, true) {
            layers.push(drop_shadow(object, f, silhouette, strength));
        }
        if let Some(own) = shapes(object, f, false) {
            layers.push(own);
        }
        layers
    })
}

/// An element over `bounds` (image points) holding what `build` makes in its own frame.
fn placed(frame: Frame, bounds: Rect, build: impl FnOnce(Frame) -> Vec<El>) -> El {
    let [x, y, w, h] = frame.rect(bounds);
    let inner = frame.shifted([-x, -y]);
    el().absolute(x as f32, y as f32).size(w.max(1.0) as f32, h.max(1.0) as f32).children(build(inner))
}

/// A whole-size layer of the element it's in.
fn layer() -> El { el().absolute(0.0, 0.0).w_full().h_full() }

/// The soft shadow of `silhouette`, scaled to the frame.
fn drop_shadow(object: &AnnotationObject, f: Frame, silhouette: El, strength: f64) -> El {
    let size = object.style.size;
    let offset = shadow::offset(object.kind, size) * strength;
    let blur = shadow::blur(object.kind, size) * strength;
    let opacity = (shadow::OPACITY * strength).min(0.6);
    soft(silhouette, f, offset, blur).opacity(opacity as f32)
}

/// `content` blurred by a Core Graphics shadow blur of `blur` points, `offset` points down.
fn soft(content: El, f: Frame, offset: f64, blur: f64) -> El {
    layer().child(layer().absolute(0.0, f.len(offset)).child(content).blur(f.len(blur / 2.0)))
}

// MARK: - Shapes

/// The object's own drawing (`silhouette`: in black, keeping each part's alpha, for shadows).
fn shapes(object: &AnnotationObject, f: Frame, silhouette: bool) -> Option<El> {
    let ink = |c: AnnotationColor| if silhouette { Color::BLACK.alpha(c.alpha as f32) } else { color(c) };
    let style = &object.style;
    let round = StrokeStyle::new().with_cap(LineCap::Round).with_join(LineJoin::Round);
    let shape = match (&object.kind, &object.shape) {
        (AnnotationKind::Arrow, _) => {
            let (outline, metrics) = paths::arrow(object)?;
            let c = ink(style.color);
            match style.arrow_style {
                ArrowStyle::Dot => {
                    let AnnotationShape::Segment { end, .. } = object.shape else { return None };
                    let r = metrics.dot_radius;
                    Shape::new()
                        .stroke_path_styled(&f.path(&outline), f.len(metrics.shaft_width), &round, c)
                        .fill_path(&f.path(&paths::ellipse(Rect::new(end.x - r, end.y - r, r * 2.0, r * 2.0))), c)
                }
                _ => {
                    let path = f.path(&outline);
                    let rounding = StrokeStyle::new().with_join(LineJoin::Round);
                    Shape::new().fill_path(&path, c).stroke_path_styled(&path, f.len(paths::arrow_rounding(style.size)), &rounding, c)
                }
            }
        }
        (AnnotationKind::Line, AnnotationShape::Segment { start, end, bend }) => {
            let points = geometry::samples(*start, *end, *bend, paths::SEGMENT_SAMPLES);
            Shape::new().stroke_path_styled(&f.path(&paths::polyline(&points)), f.len(style.size), &round, ink(style.color))
        }
        (AnnotationKind::Rectangle | AnnotationKind::Ellipse, AnnotationShape::Box(rect)) => {
            if rect.width <= 0.0 && rect.height <= 0.0 {
                return None;
            }
            let outline = if object.kind == AnnotationKind::Ellipse { paths::ellipse(*rect) } else { paths::rounded_rect(*rect, paths::corner_radius(object, *rect)) };
            let path = f.path(&outline);
            let joined = StrokeStyle::new().with_join(LineJoin::Round);
            let stroke = |s: Shape| s.stroke_path_styled(&path, f.len(style.size), &joined, ink(style.color));
            match style.fill {
                AnnotationFill::Solid => Shape::new().fill_path(&path, ink(style.color)),
                AnnotationFill::None => stroke(Shape::new()),
                AnnotationFill::Semi => stroke(Shape::new().fill_path(&path, ink(style.color.with_alpha(style.color.alpha * 0.22)))),
            }
        }
        (AnnotationKind::Pen, AnnotationShape::Stroke(points)) => {
            let first = *points.first()?;
            if points.len() == 1 {
                let r = style.size / 2.0;
                Shape::new().fill_path(&f.path(&paths::ellipse(Rect::new(first.x - r, first.y - r, r * 2.0, r * 2.0))), ink(style.color))
            } else {
                Shape::new().stroke_path_styled(&f.path(&paths::smooth(points)), f.len(style.size), &round, ink(style.color))
            }
        }
        (AnnotationKind::Highlighter, AnnotationShape::Stroke(points)) => {
            let first = *points.first()?;
            let c = ink(paths::highlighter_color(style.color));
            let shape = if points.len() == 1 {
                let r = style.size / 2.0;
                Shape::new().fill_path(&f.path(&paths::rounded_rect(Rect::new(first.x - r, first.y - r, style.size, style.size), 0.0)), c)
            } else {
                let butt = StrokeStyle::new().with_cap(LineCap::Butt).with_join(LineJoin::Round);
                Shape::new().stroke_path_styled(&f.path(&paths::smooth(points)), f.len(style.size), &butt, c)
            };
            return Some(layer().shape(shape).blend_mode(BlendMode::Multiply));
        }
        (AnnotationKind::Counter, AnnotationShape::Box(rect)) => return Some(counter(object, *rect, f, &ink)),
        (AnnotationKind::Text, AnnotationShape::Box(rect)) => return Some(text_annotation(object, *rect, f, silhouette)),
        _ => return None,
    };
    Some(layer().shape(shape))
}

fn counter(object: &AnnotationObject, rect: Rect, f: Frame, ink: &dyn Fn(AnnotationColor) -> Color) -> El {
    let style = &object.style;
    let diameter = rect.width.min(rect.height);
    let circle = Rect::new(rect.mid_x() - diameter / 2.0, rect.mid_y() - diameter / 2.0, diameter, diameter);
    let (ring, ring_color) = paths::counter_ring(diameter, style.color);
    let label = counter_label(&style.counter_style.label(object.number), diameter);
    let contrasting = style.color.contrasting();
    let shape = Shape::new()
        .fill_path(&f.path(&paths::ellipse(circle)), ink(style.color))
        .stroke_path(&f.path(&paths::ellipse(circle.inset(ring / 2.0, ring / 2.0))), f.len(ring), LineCap::Butt, ink(ring_color))
        .fill_path_with(&f.path_at(&label.0, circle.origin()), FillRule::NonZero, ink(contrasting));
    let mut out = layer().shape(shape);
    for (at, glyph, size) in &label.1 {
        out = out.child(bitmap_glyph(f, Point::new(circle.x + at.x, circle.y + at.y), glyph, *size));
    }
    out
}

type Label = Arc<(Vec<PathOp>, Vec<(Point, String, f64)>)>;

/// A counter's label (kept: the canvas draws it at every frame).
fn counter_label(label: &str, diameter: f64) -> Label {
    thread_local! {
        static LABELS: RefCell<HashMap<(String, u64), Label>> = RefCell::new(HashMap::new());
    }
    LABELS.with(|labels| {
        let key = (label.to_string(), diameter.to_bits());
        if let Some(found) = labels.borrow().get(&key) {
            return found.clone();
        }
        let made: Label = Arc::new(layout::counter_label(label, diameter));
        let mut labels = labels.borrow_mut();
        if labels.len() > 64 {
            labels.clear();
        }
        labels.insert(key, made.clone());
        made
    })
}

/// A glyph without an outline (color emoji), its baseline at `at`.
fn bitmap_glyph(f: Frame, at: Point, glyph: &str, size: f64) -> El {
    let points = f.len(size);
    let [x, y] = f.point(at);
    // A line 1.25 em tall puts Apple Color Emoji's baseline about 0.965 em down.
    text(glyph.to_string()).font(TextStyle::new(points, 400.0).lh(points * 1.25)).nowrap().absolute(x, y - points * 0.965)
}

// MARK: - Text

/// A text annotation and its effect.
fn text_annotation(object: &AnnotationObject, rect: Rect, f: Frame, silhouette: bool) -> El {
    let style = &object.style;
    let typography = &style.typography;
    let laid = TextLayout::make(&object.text, style);
    let colors = TextColors::new(style);
    let origin = rect.origin();
    let glyphs = f.path_at(&laid.path, origin);
    let local = Rect::new(origin.x, origin.y, laid.size[0], laid.size[1]);
    let fill_glyphs = |c: Color| {
        let mut out = layer().shape(Shape::new().fill_path_with(&glyphs, FillRule::NonZero, c));
        for (at, glyph, size) in &laid.bitmap_glyphs {
            out = out.child(bitmap_glyph(f, Point::new(origin.x + at.x, origin.y + at.y), glyph, *size));
        }
        out
    };
    if silhouette {
        // The drop shadow of outlined (and background) texts.
        let black = |c: AnnotationColor| Color::BLACK.alpha(c.alpha as f32);
        return match typography.effect {
            TextEffect::Outline => {
                let round = StrokeStyle::new().with_join(LineJoin::Round);
                layer().shape(
                    Shape::new()
                        .stroke_path_styled(&glyphs, f.len(laid.outline_width * 2.0), &round, black(colors.effect))
                        .fill_path_with(&glyphs, FillRule::NonZero, black(colors.text)),
                )
            }
            _ => layer(),
        };
    }
    let size = style.size;
    let mut layers = Vec::new();
    match typography.effect {
        TextEffect::None => layers.push(fill_glyphs(color(colors.text))),
        TextEffect::Shadow => {
            let offset = layout::effect::shadow_offset(typography, size);
            let blur = layout::effect::shadow_blur(typography, size);
            let shade = colors.effect.with_alpha(colors.effect.alpha * colors.text.alpha);
            layers.push(soft(layer().shape(Shape::new().fill_path_with(&glyphs, FillRule::NonZero, color(shade))), f, offset, blur));
            layers.push(fill_glyphs(color(colors.text)));
        }
        TextEffect::Outline => {
            let round = StrokeStyle::new().with_join(LineJoin::Round);
            layers.push(layer().shape(Shape::new().stroke_path_styled(&glyphs, f.len(laid.outline_width * 2.0), &round, color(colors.effect))));
            layers.push(fill_glyphs(color(colors.text)));
        }
        TextEffect::Background => {
            let background = f.path(&paths::rounded_rect(local, laid.corner_radius));
            if style.has_shadow {
                let strength = 0.8;
                let silhouette = layer().shape(Shape::new().fill_path(&background, Color::BLACK.alpha(colors.effect.alpha as f32)));
                layers.push(drop_shadow(object, f, silhouette, strength));
            }
            let mut shape = Shape::new().fill_path(&background, color(colors.effect));
            if let Some(border) = colors.border {
                // A light background keeps an edge on a light image.
                let inset = f.path(&paths::rounded_rect(local.inset(0.5, 0.5), (laid.corner_radius - 0.5).max(0.0)));
                shape = shape.stroke_path(&inset, f.len(1.0), LineCap::Butt, color(border));
            }
            layers.push(layer().shape(shape));
            layers.push(fill_glyphs(color(colors.text)));
        }
        TextEffect::Highlight => {
            let mut shape = Shape::new();
            for line in &laid.lines {
                let Some(band) = layout::effect::highlight_band(line, &laid, typography, size) else { continue };
                let radius = (band.height * 0.22).min(size * 0.1);
                shape = shape.fill_path(&f.path_at(&paths::rounded_rect(band, radius), origin), color(colors.effect));
            }
            layers.push(layer().shape(shape));
            layers.push(fill_glyphs(color(colors.text)));
        }
        TextEffect::Glow => {
            // A wide halo, then tighter ones: the light of a neon tube.
            let radius = layout::effect::glow_radius(typography, size);
            for blur in [radius, radius * 0.4, radius * 0.15] {
                layers.push(soft(layer().shape(Shape::new().fill_path_with(&glyphs, FillRule::NonZero, color(colors.effect))), f, 0.0, blur));
            }
            layers.push(layer().shape(Shape::new().fill_path_with(&glyphs, FillRule::NonZero, color(colors.effect_opaque))));
            layers.push(fill_glyphs(color(colors.text)));
        }
    }
    layer().children(layers)
}

/// The colors a text is drawn with: its typography's, resolved for its key color.
pub struct TextColors {
    pub text: AnnotationColor,
    /// The effect's color, its opacity applied.
    pub effect: AnnotationColor,
    /// The effect's color, opaque (what a glow lights up from).
    pub effect_opaque: AnnotationColor,
    /// A hairline around light backgrounds.
    pub border: Option<AnnotationColor>,
}

impl TextColors {
    pub fn new(style: &clicke_core::annotate::AnnotationStyle) -> TextColors {
        let typography = &style.typography;
        let text = typography.resolved_text_color(style.color);
        let effect = typography.resolved_effect_color(style.color);
        let opacity = if typography.effect.opacity_title().is_none() { 1.0 } else { typography.effect_opacity };
        let border = (typography.effect == TextEffect::Background && effect.alpha * opacity >= 0.5 && effect.luminance() > 0.7)
            .then(|| AnnotationColor::INK.with_alpha(0.1));
        TextColors { text, effect: effect.with_alpha(effect.alpha * opacity), effect_opaque: effect, border }
    }
}

// MARK: - Hidden areas, spotlights, magnifiers

/// A pixelated or blurred area: whole device pixels, rounded outward, so no edge pixel mixes
/// the original with the patch; gray until its patch is ready.
fn censor(p: &Paint, object: &AnnotationObject, frame: Frame) -> Option<El> {
    let AnnotationShape::Box(rect) = object.shape else { return None };
    let canvas = Rect::new(0.0, 0.0, p.canvas_size[0], p.canvas_size[1]);
    let area = rect.intersection(canvas);
    if area.is_empty() {
        return None;
    }
    let [x, y, w, h] = frame.rect(area);
    let s = p.device_scale.max(1e-6);
    let [cx, cy, cw, ch] = frame.rect(canvas);
    let (x0, y0) = (((x * s).floor() / s).max(cx), ((y * s).floor() / s).max(cy));
    let (x1, y1) = ((((x + w) * s).ceil() / s).min(cx + cw), (((y + h) * s).ceil() / s).min(cy + ch));
    let patch = p.patches.get(&object.id);
    let mut out = el()
        .absolute(x0 as f32, y0 as f32)
        .size((x1 - x0).max(0.0) as f32, (y1 - y0).max(0.0) as f32)
        .clip_rounded(0.0)
        .fill(gray(if patch.is_some() { 0.5 } else { 0.55 }, 1.0));
    if let Some(patch) = patch {
        let [px, py, pw, ph] = frame.rect(patch.rect);
        let mut image = el().absolute((px - x0) as f32, (py - y0) as f32).size(pw as f32, ph as f32);
        image = match &patch.smoothed {
            Some(smoothed) => image.pixels(smoothed),
            None => {
                let image = image.pixels(&patch.grid);
                if patch.mode == CensorMode::Pixelate { image.image_filter(ImageFilter::Nearest) } else { image }
            }
        };
        out = out.child(image);
    }
    Some(out)
}

/// Dims the image outside the spotlights, with soft edges: black over the whole image, the
/// openings (grown by half the softness, blurred over it) cut out of it.
fn dimming(spotlights: &[&AnnotationObject], frame: Frame, size: [f64; 2]) -> El {
    let amount = paths::dimming(spotlights);
    let mut openings = Shape::new();
    for object in spotlights {
        if let Some(opening) = paths::spotlight(object, SPOTLIGHT_SOFTNESS / 2.0) {
            openings = openings.fill_path(&frame.path(&opening), Color::BLACK);
        }
    }
    let [w, h] = [size[0] as f32, size[1] as f32];
    el().absolute(0.0, 0.0)
        .size(w, h)
        .opacity(amount as f32)
        .child(el().absolute(0.0, 0.0).size(w, h).fill(Color::BLACK))
        .child(el().absolute(0.0, 0.0).size(w, h).shape(openings).blur(frame.len(SPOTLIGHT_SOFTNESS / 4.0)).blend_mode(BlendMode::DstOut))
}

/// A magnifier: its shadow under an opaque disc, the image (and the hidden areas: a loupe never
/// reveals them) enlarged around its center, then its rim.
fn magnifier(p: &Paint, object: &AnnotationObject, censors: &[&AnnotationObject], frame: Frame) -> El {
    let AnnotationShape::Box(circle) = object.shape else { return el() };
    if circle.width <= 1.0 || circle.height <= 1.0 {
        return el();
    }
    let style = &object.style;
    let bounds = geometry::painted_bounds(object);
    placed(frame, bounds, |f| {
        let disc = f.path(&paths::ellipse(circle));
        let mut layers = Vec::new();
        if style.has_shadow {
            layers.push(drop_shadow(object, f, layer().shape(Shape::new().fill_path(&disc, Color::BLACK)), 1.0));
        }
        layers.push(layer().shape(Shape::new().fill_path(&disc, color(style.color))));
        if let Some(source) = geometry::magnified_area(object) {
            let [x, y, w, h] = f.rect(circle);
            let center = circle.center();
            let m = style.magnification;
            // Image points to the loupe's points: the center stays, everything else spreads.
            let inner = Frame { zoom: f.zoom * m, origin: [x + w / 2.0 - center.x * f.zoom * m - x, y + h / 2.0 - center.y * f.zoom * m - y] };
            let [sx, sy, sw, sh] = inner.rect(source);
            let [bx, by, bw, bh] = inner.rect(Rect::new(0.0, 0.0, p.canvas_size[0], p.canvas_size[1]));
            let mut lens = el()
                .absolute(x as f32, y as f32)
                .size(w as f32, h as f32)
                .clip_rounded((w.min(h) / 2.0) as f32)
                .child(el().absolute(sx as f32, sy as f32).size(sw as f32, sh as f32).fill(gray(0.5, 1.0)));
            if let Some(base) = p.base {
                lens = lens.child(el().absolute(bx as f32, by as f32).size(bw as f32, bh as f32).pixels(base));
            }
            for area in censors.iter().filter(|a| geometry::frame(a).intersects(source)) {
                if let Some(hidden) = censor(p, area, inner) {
                    lens = lens.child(hidden);
                }
            }
            layers.push(lens);
        }
        let rim = style.size.max(0.5);
        let rim_shape = Shape::new()
            .stroke_path(&f.path(&paths::ellipse(circle.inset(rim / 2.0, rim / 2.0))), f.len(rim), LineCap::Butt, color(style.color))
            .stroke_path(&f.path(&paths::ellipse(circle.inset(-0.25, -0.25))), f.len(0.5), LineCap::Butt, gray(0.0, 0.22));
        layers.push(layer().shape(rim_shape));
        layers
    })
}
