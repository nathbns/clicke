//! Annotate's snapshot scenes (`--scene annotate-…`): a page of text in the Studio, annotated
//! with each tool. Light, dark (`--theme`) and French (`CLICKE_LANG=fr`).

use clicke_core::annotate::color::AnnotationColor;
use clicke_core::annotate::geometry::{Point, Rect};
use clicke_core::annotate::model::{AnnotationModel, default_bend};
use clicke_core::annotate::object::{AnnotationKind, AnnotationObject, AnnotationShape};
use clicke_core::annotate::style::{AnnotationFill, AnnotationStyle, ArrowStyle, CensorMode, CounterStyle, SpotlightShape};
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::annotate::typography::TextPreset;
use clicke_core::document::modes::ModeId;
use clicke_core::image::Bitmap;
use rune::Tx;

use crate::app::Clicke;
use super::Scope;
use crate::editor::modes;

pub const SCENES: &[(&str, fn(&mut Clicke))] = &[
    ("annotate", |s| scene(s, AnnotationTool::Select, overview(), &[])),
    ("annotate-empty", |s| scene(s, AnnotationTool::Arrow, Vec::new(), &[])),
    ("annotate-arrows", |s| scene(s, AnnotationTool::Arrow, arrows(), &[])),
    ("annotate-shapes", |s| scene(s, AnnotationTool::Rectangle, shapes(), &[])),
    ("annotate-text", |s| scene(s, AnnotationTool::Text, texts(), &[])),
    ("annotate-steps", |s| scene(s, AnnotationTool::Counter, steps(), &[])),
    ("annotate-highlight", |s| scene(s, AnnotationTool::Highlighter, highlights(), &[])),
    ("annotate-spotlight", |s| scene(s, AnnotationTool::Spotlight, spotlights(), &[])),
    ("annotate-censor", |s| scene(s, AnnotationTool::Censor, censors(), &[])),
    ("annotate-magnifier", |s| scene(s, AnnotationTool::Magnifier, magnifiers(), &[])),
    ("annotate-selection", |s| scene(s, AnnotationTool::Select, overview(), &[0, 1, 2])),
    ("annotate-handles", |s| scene(s, AnnotationTool::Select, arrows(), &[1])),
    ("annotate-editing", annotate_editing),
    ("annotate-fonts", annotate_fonts),
    ("annotate-zoomed", annotate_zoomed),
    ("annotate-whole-image", annotate_whole_image),
    ("annotate-overlay", annotate_overlay),
];

/// The page annotated: release notes, as a screenshot of a document would be.
pub fn page() -> Bitmap {
    let runs = [
        ("Release notes", 56.0, 48.0, 44.0),
        ("Annotate draws on any capture: arrows, shapes,", 56.0, 132.0, 26.0),
        ("text, numbered steps, highlights and blur.", 56.0, 172.0, 26.0),
        ("Account: jane.appleseed@example.com", 56.0, 250.0, 26.0),
        ("Card ending in 4242 — expires 08/29", 56.0, 290.0, 26.0),
        ("Press a tool’s letter to pick it.", 56.0, 370.0, 26.0),
        ("Version 3.0 — December 2026", 56.0, 450.0, 22.0),
    ];
    clicke_mac::text_image::render((1040, 560), &runs)
        .map(|mut b| {
            b.scale = 1.0;
            b
        })
        .unwrap_or_else(|| Bitmap::new(1040, 560, 1.0, vec![240; 1040 * 560 * 4]).expect("a bitmap"))
}

/// Opens the page in the Studio, starts Annotate on it with `objects`, `tool` picked and the
/// objects at `selected` selected.
fn scene(s: &mut Clicke, tool: AnnotationTool, objects: Vec<AnnotationObject>, selected: &[usize]) {
    let mut tx = Tx::default();
    crate::editor::open_image(s, page(), &mut tx);
    s.editor.is_open = true;
    let item = s.editor.session.as_ref().and_then(|x| x.doc.top_item()).map(|i| i.id);
    if let Some(session) = &mut s.editor.session {
        session.selected = item;
    }
    s.annotate.scope = Scope::Layer;
    modes::select(s, ModeId::ANNOTATE, modes::Start { item_id: item, restarts: true }, &mut tx);
    let Some(session) = s.annotate.session.as_deref_mut() else { return };
    let ids: Vec<_> = objects.iter().map(|o| o.id).collect();
    session.load(objects);
    session.model.select_tool(tool);
    session.model.set_selection(selected.iter().filter_map(|i| ids.get(*i).copied()).collect());
}

fn style(color: AnnotationColor, size: f64) -> AnnotationStyle { AnnotationStyle::new(color, size) }

fn object(kind: AnnotationKind, shape: AnnotationShape, style: AnnotationStyle) -> AnnotationObject { AnnotationObject::new(kind, shape, style) }

fn segment(start: [f64; 2], end: [f64; 2], bend: f64) -> AnnotationShape { AnnotationShape::Segment { start: Point::new(start[0], start[1]), end: Point::new(end[0], end[1]), bend } }

fn rect(x: f64, y: f64, w: f64, h: f64) -> AnnotationShape { AnnotationShape::Box(Rect::new(x, y, w, h)) }

fn text(words: &str, at: [f64; 2], preset: TextPreset, color: AnnotationColor, size: f64) -> AnnotationObject {
    let style = style(color, size).with_preset(preset);
    let layout = clicke_core::annotate::text::TextLayout::make(words, &style);
    let mut o = object(AnnotationKind::Text, rect(at[0], at[1], layout.size[0], layout.size[1]), style);
    o.text = words.to_string();
    o
}

fn counter(number: i64, at: [f64; 2], counter_style: CounterStyle) -> AnnotationObject {
    let mut o = object(AnnotationKind::Counter, rect(at[0] - 16.0, at[1] - 16.0, 32.0, 32.0), AnnotationStyle { counter_style, ..style(AnnotationColor::RED, 32.0) });
    o.number = number;
    o
}

fn overview() -> Vec<AnnotationObject> {
    vec![
        object(AnnotationKind::Arrow, segment([700.0, 70.0], [560.0, 140.0], 0.0), style(AnnotationColor::RED, 5.0)),
        object(AnnotationKind::Rectangle, rect(44.0, 236.0, 520.0, 96.0), style(AnnotationColor::RED, 4.0)),
        text("New in 3.0", [700.0, 30.0], TextPreset::Outline, AnnotationColor::RED, 32.0),
        counter(1, [610.0, 385.0], CounterStyle::Decimal),
    ]
}

fn arrows() -> Vec<AnnotationObject> {
    let arrow = |start: [f64; 2], end: [f64; 2], arrow_style: ArrowStyle, color: AnnotationColor| {
        let bend = if arrow_style == ArrowStyle::Curved { default_bend(Point::new(start[0], start[1]), Point::new(end[0], end[1])) } else { 0.0 };
        object(AnnotationKind::Arrow, segment(start, end, bend), AnnotationStyle { arrow_style, ..style(color, 5.0) })
    };
    vec![
        arrow([880.0, 60.0], [640.0, 150.0], ArrowStyle::Standard, AnnotationColor::RED),
        arrow([880.0, 200.0], [660.0, 300.0], ArrowStyle::Curved, AnnotationColor::BLUE),
        arrow([700.0, 380.0], [980.0, 380.0], ArrowStyle::Double, AnnotationColor::GREEN),
        arrow([600.0, 470.0], [860.0, 520.0], ArrowStyle::Dot, AnnotationColor::INK),
        object(AnnotationKind::Line, segment([56.0, 210.0], [580.0, 210.0], 0.0), style(AnnotationColor::ORANGE, 4.0)),
    ]
}

fn shapes() -> Vec<AnnotationObject> {
    vec![
        object(AnnotationKind::Rectangle, rect(40.0, 30.0, 400.0, 80.0), style(AnnotationColor::RED, 4.0)),
        object(AnnotationKind::Rectangle, rect(620.0, 120.0, 180.0, 120.0), AnnotationStyle { fill: AnnotationFill::Semi, ..style(AnnotationColor::BLUE, 4.0) }),
        object(AnnotationKind::Rectangle, rect(830.0, 120.0, 160.0, 120.0), AnnotationStyle { fill: AnnotationFill::Solid, has_shadow: false, ..style(AnnotationColor::INK, 4.0) }),
        object(AnnotationKind::Ellipse, rect(40.0, 350.0, 460.0, 60.0), style(AnnotationColor::GREEN, 4.0)),
        object(
            AnnotationKind::Pen,
            AnnotationShape::Stroke((0..40).map(|i| Point::new(640.0 + i as f64 * 8.0, 420.0 + (i as f64 * 0.5).sin() * 30.0)).collect()),
            style(AnnotationColor::PURPLE, 4.0),
        ),
    ]
}

fn texts() -> Vec<AnnotationObject> {
    vec![
        text("Outline", [660.0, 30.0], TextPreset::Outline, AnnotationColor::RED, 32.0),
        text("Background", [660.0, 110.0], TextPreset::Label, AnnotationColor::BLUE, 28.0),
        text("Highlight", [660.0, 190.0], TextPreset::Marker, AnnotationColor::YELLOW, 28.0),
        text("Shadow", [660.0, 270.0], TextPreset::Shadow, AnnotationColor::INK, 30.0),
        text("Glow 🎉", [660.0, 350.0], TextPreset::Neon, AnnotationColor::PURPLE, 30.0),
    ]
}

fn steps() -> Vec<AnnotationObject> {
    vec![
        counter(1, [30.0, 145.0], CounterStyle::Decimal),
        counter(2, [30.0, 263.0], CounterStyle::Decimal),
        counter(3, [30.0, 383.0], CounterStyle::Decimal),
        counter(1, [700.0, 145.0], CounterStyle::Roman),
        counter(2, [760.0, 145.0], CounterStyle::Uppercase),
        counter(3, [820.0, 145.0], CounterStyle::Lowercase),
    ]
}

fn highlights() -> Vec<AnnotationObject> {
    let line = |y: f64, x0: f64, x1: f64, color: AnnotationColor| {
        object(AnnotationKind::Highlighter, AnnotationShape::Stroke(vec![Point::new(x0, y), Point::new(x1, y)]), AnnotationStyle { has_shadow: false, ..style(color, 30.0) })
    };
    vec![line(145.0, 56.0, 600.0, AnnotationColor::YELLOW), line(263.0, 56.0, 520.0, AnnotationColor::GREEN), line(383.0, 56.0, 440.0, AnnotationColor::ORANGE)]
}

fn spotlights() -> Vec<AnnotationObject> {
    vec![
        object(AnnotationKind::Spotlight, rect(44.0, 236.0, 520.0, 96.0), AnnotationStyle { has_shadow: false, ..style(AnnotationColor::INK, 0.0) }),
        object(
            AnnotationKind::Spotlight,
            rect(640.0, 340.0, 280.0, 160.0),
            AnnotationStyle { spotlight_shape: SpotlightShape::Ellipse, has_shadow: false, ..style(AnnotationColor::INK, 0.0) },
        ),
    ]
}

fn censors() -> Vec<AnnotationObject> {
    vec![
        object(AnnotationKind::Censor, rect(160.0, 236.0, 420.0, 40.0), AnnotationStyle { has_shadow: false, ..style(AnnotationColor::INK, 12.0) }),
        object(AnnotationKind::Censor, rect(56.0, 276.0, 470.0, 40.0), AnnotationStyle { censor_mode: CensorMode::Blur, has_shadow: false, ..style(AnnotationColor::INK, 12.0) }),
    ]
}

fn magnifiers() -> Vec<AnnotationObject> {
    vec![
        object(AnnotationKind::Censor, rect(160.0, 236.0, 420.0, 40.0), AnnotationStyle { has_shadow: false, ..style(AnnotationColor::INK, 12.0) }),
        object(AnnotationKind::Magnifier, rect(300.0, 260.0, 200.0, 200.0), AnnotationStyle { magnification: 2.0, ..style(AnnotationColor::WHITE, 4.0) }),
    ]
}

/// A text being typed: the field over it, its dashed outline.
fn annotate_editing(s: &mut Clicke) {
    scene(s, AnnotationTool::Text, texts(), &[]);
    let id = s.annotate.session.as_ref().and_then(|x| x.model.objects().first()).map(|o| o.id);
    let mut tx = Tx::default();
    if let Some(id) = id {
        super::edit(s, &mut tx, |m: &mut AnnotationModel| m.begin_text_editing(id));
    }
}

/// The font picker, over the text inspector.
fn annotate_fonts(s: &mut Clicke) {
    scene(s, AnnotationTool::Text, texts(), &[0]);
    super::font_picker::toggle(s);
}

/// Zoomed in on the page (the image itself past the preview's sharpness, the zoom control).
fn annotate_zoomed(s: &mut Clicke) {
    scene(s, AnnotationTool::Select, overview(), &[]);
    if let Some(session) = s.annotate.session.as_deref_mut() {
        session.viewport.set_zoom(2.0, None);
        session.viewport.pan(400.0, 200.0);
    }
}

/// The page's objects moved onto the whole image (where the page is on the canvas), with a
/// title over the background.
fn on_canvas(s: &Clicke, objects: Vec<AnnotationObject>) -> Vec<AnnotationObject> {
    let Some(doc) = s.editor.session.as_ref().map(|x| &x.doc) else { return objects };
    let Some(item) = doc.top_item() else { return objects };
    let [x, y, _, _] = doc.geometry().image_frame(item, 1.0);
    // An automatic canvas shows the page one point per point.
    let mut moved: Vec<AnnotationObject> = objects.iter().map(|o| clicke_core::annotate::geometry::translated(o, [x, y])).collect();
    let mut title = object(AnnotationKind::Text, rect(x, (y - 64.0).max(4.0), 420.0, 56.0), style(AnnotationColor::WHITE, 34.0));
    title.style.typography = TextPreset::Title.typography();
    title.text = "Annotate 3.0".to_owned();
    moved.push(title);
    moved
}

/// Annotate on the whole image: the composition behind the annotations, the scope picker.
fn annotate_whole_image(s: &mut Clicke) {
    let mut tx = Tx::default();
    crate::editor::open_image(s, page(), &mut tx);
    s.editor.is_open = true;
    s.annotate.scope = Scope::Canvas;
    modes::select(s, ModeId::ANNOTATE, modes::Start::default(), &mut tx);
    let objects = on_canvas(s, overview());
    if let Some(session) = s.annotate.session.as_deref_mut() {
        session.load(objects);
        session.model.select_tool(AnnotationTool::Arrow);
    }
}

/// The Studio after Annotate applied on the whole image (or a template brought its words): the
/// annotations over the composition, in Style.
fn annotate_overlay(s: &mut Clicke) {
    annotate_whole_image(s);
    // They were drawn in this session: leaving applies them.
    if let Some(session) = s.annotate.session.as_deref_mut() {
        session.model.mark_exported(Vec::new());
    }
    modes::select(s, ModeId::STYLE, modes::Start::default(), &mut Tx::default());
}
