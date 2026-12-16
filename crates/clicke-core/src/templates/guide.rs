//! Guide (`TemplateGuide.swift`): a tutorial made from the capture's own words. Its
//! instructions become numbered steps, each on the thing it's about (a button, the keys shown),
//! explained in a column beside the screenshot — never written over it.

use std::sync::LazyLock;

use regex::Regex;

use super::analysis::ScreenshotAnalysis;
use super::compose::{Composition, Context, accent_for, image_rect};
use super::marks::{MarkKind, MarkShape, MarkStyle, TemplateMark, TextPreset, colors, text_box};
use super::reader::{IMPERATIVES, first_max, fold};
use super::rect::Rect;
use super::sheet::{CaptureSheet, Kind, Role};
use super::template::{Frame, Template};
use super::background::Background;
use super::director::Mood;
use crate::document::{CanvasGeometry, CanvasItem};
use crate::style::CanvasStyle;

/// A step of the guide.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// 0…1 from the visible image's top left.
    pub target: Rect,
    pub text: String,
    /// The step is the instruction itself (the screenshot shows it, numbered or not).
    pub is_instruction: bool,
}

/// The steps the capture tells (at most four), in its reading order.
pub fn steps(sheet: &CaptureSheet) -> Vec<Step> {
    let clickable: Vec<_> =
        sheet.elements.iter().filter(|e| matches!(e.role, Role::PrimaryButton | Role::Button | Role::Navigation | Role::FieldLabel) && e.text.is_some()).collect();
    let mut visuals = sheet.all(Role::Visual);
    let mut used: Vec<Rect> = Vec::new();
    let mut steps = Vec::new();
    for instruction in sheet.all(Role::Instruction) {
        for clause in clauses(instruction.text.as_deref().unwrap_or("")) {
            // The thing the verb acts on ("click Capture Area" → the Capture Area button)…
            let named = clickable.iter().filter(|e| !used.contains(&e.rect) && e.text.as_deref().is_some_and(|t| names(&clause, t)));
            if let Some(target) = first_max(named, |e| e.text.as_deref().map_or(0, |t| t.chars().count()) as f64) {
                used.push(target.rect);
                steps.push(Step { target: target.rect, text: clause, is_instruction: false });
            } else if !visuals.is_empty() {
                // …else what's shown for it (the keys of a shortcut)…
                let visual = visuals.remove(0);
                used.push(visual.rect);
                steps.push(Step { target: visual.rect, text: clause, is_instruction: false });
            } else {
                // …else the instruction itself.
                used.push(instruction.rect);
                steps.push(Step { target: instruction.rect, text: clause, is_instruction: true });
            }
        }
    }
    // The way on, when the steps don't end on it.
    if (!steps.is_empty() || sheet.kind == Kind::Tutorial)
        && let Some(primary) = sheet.first(Role::PrimaryButton)
        && let Some(text) = &primary.text
        && !used.contains(&primary.rect)
    {
        let words = if sheet.is_french { format!("Cliquez sur « {text} »") } else { format!("Click “{text}”") };
        steps.push(Step { target: primary.rect, text: words, is_instruction: false });
    }
    steps.truncate(4);
    steps
}

/// Whether `clause` acts on `name`: right after its verb ("click Capture Area", "cliquez sur
/// Partager"), not just somewhere in it ("press ⌘K to search" isn't about a Search button).
pub fn names(clause: &str, name: &str) -> bool {
    let clause = fold(clause);
    let name = fold(name);
    let words: Vec<&str> = clause.split(' ').filter(|w| !w.is_empty()).collect();
    let target: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
    if target.is_empty() || target.concat().chars().count() < 3 || words.len() <= target.len() {
        return false;
    }
    let mut start = 1;
    while start < words.len() && ["on", "the", "sur", "le", "la", "les", "l", "un", "une", "a", "an"].contains(&words[start]) {
        start += 1;
    }
    words.iter().skip(start).take(target.len()).copied().collect::<Vec<_>>() == target
}

static COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[^\w#])#([A-Z0-9])\b").expect("a valid pattern"));
static CONTROL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\^([A-Z⌘⌥⇧])").expect("a valid pattern"));
static SEPARATORS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[.;!?]\s+|,?\s+(or|then|and then|ou|puis|ensuite)\s+").expect("a valid pattern"));
static LIST_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\d•·○●①②③④⑤]+[.)]?\s+").expect("a valid pattern"));

/// Shortcut glyphs the text reading takes for others ("^#H" is ⌃⌘H).
pub fn glyphs(text: &str) -> String {
    let text = text.replace("^#", "⌃⌘");
    // "#" before a capital or a digit standing alone, not inside a word or after another "#".
    let text = COMMAND.replace_all(&text, "${1}⌘${2}");
    CONTROL.replace_all(&text, "⌃${1}").into_owned()
}

/// The things to do in an instruction: "Press ⌃⌘H in any app, or click Capture Area. It opens
/// in the editor." → "Press ⌃⌘H in any app", "Click Capture Area".
pub fn clauses(text: &str) -> Vec<String> {
    let separated = SEPARATORS.replace_all(&glyphs(text), "\u{1F}").into_owned();
    separated
        .split('\u{1F}')
        .filter_map(|clause| {
            let clause = clause.trim_matches(|c| " .,;:!?".contains(c));
            // A list's number in front ("2 Drag…").
            let clause = LIST_MARK.replace(clause, "").into_owned();
            let folded = fold(&clause);
            let first = folded.split(' ').next().unwrap_or("");
            let acts = IMPERATIVES.contains(&first) || clause.chars().any(|c| "⌘⌥⌃⇧".contains(c));
            if super::reader::word_count(&clause) < 2 || !acts {
                return None;
            }
            let mut chars = clause.chars();
            let head = chars.next()?;
            Some(head.to_uppercase().chain(chars).collect())
        })
        .collect()
}

/// `text` in lines no wider than `width`.
pub(crate) fn wrapped(text: &str, style: &MarkStyle, width: f64, cx: &Context) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let candidate = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
        if text_box(&candidate, style, [0.0, 0.0], cx.measure).w > width && !current.is_empty() {
            lines.push(std::mem::replace(&mut current, word.to_owned()));
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The screenshot on the left of an X-sized canvas, the steps' column on the right, a numbered
/// badge and a frame on each step's target.
pub fn compose(base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis, look: Frame, cx: &Context) -> Composition {
    let mut config = original.clone();
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 0.0;
    let mut item = base.clone();
    Template::dress(&mut item.style, look, 22.0);

    let sheet = analysis.sheet.as_ref();
    let planned: Vec<Step> = analysis
        .plan
        .as_ref()
        .map(|p| p.steps.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|mark| sheet?.element(mark.element).map(|e| Step { target: e.rect, text: mark.text.clone(), is_instruction: false }))
        .collect();
    let steps = if planned.is_empty() { sheet.map(steps).unwrap_or_default() } else { planned };
    let dark = sheet.is_none_or(|s| s.is_dark);
    let (first, second) = (analysis.palette.first(), analysis.palette.second());
    // Dark or light as the director's mood says, else as the capture is (never a vivid mesh:
    // the column's words would be hard to read on it).
    let background = match analysis.plan.as_ref().and_then(|p| p.mood) {
        Some(Mood::Light) => Background::paper(first, second),
        Some(Mood::Dark) => Background::deep(first, second),
        _ if dark => Background::deep(first, second),
        _ => Background::paper(first, second),
    };
    let ink = if dark { colors::WHITE } else { colors::INK };
    let accent = accent_for(first);

    // The screenshot: as large as fits the left 58% of the canvas.
    let geometry = CanvasGeometry::new(&config, std::slice::from_ref(&item));
    let canvas = geometry.canvas_size;
    let fitted = geometry.layer_size(&item);
    let margin = 56.0;
    let scale = (canvas[0] * 0.58 / fitted[0].max(1.0)).min(canvas[1] * 0.8 / fitted[1].max(1.0));
    item.scale = (100.0 * scale).round();
    let size = [fitted[0] * scale, fitted[1] * scale];
    item.offset = [(margin + size[0] / 2.0 - canvas[0] / 2.0).round(), 0.0];

    // Each step on its target.
    let frame = Rect::from_array(CanvasGeometry::new(&config, std::slice::from_ref(&item)).image_frame(&item, 1.0));
    let mut marks = Vec::new();
    let badge: f64 = 30.0;
    let counter = MarkStyle { color: accent, ..MarkStyle::default_for(MarkKind::Counter) };
    for (index, step) in steps.iter().enumerate() {
        let rect = image_rect(step.target, frame).inset(-5.0, -4.0);
        if step.is_instruction {
            // Its line is already the step: a small badge in its margin, no frame.
            let side = (badge * 0.8).min((rect.h * 1.1).max(16.0));
            marks.push(TemplateMark::counter(Rect::new(rect.min_x() - side - 6.0, rect.mid_y() - side / 2.0, side, side), counter, index + 1));
            continue;
        }
        let outline = MarkStyle { color: accent, size: 3.0, ..MarkStyle::default_for(MarkKind::Rectangle) };
        marks.push(TemplateMark::new(MarkKind::Rectangle, MarkShape::Box(rect), outline));
        marks.push(TemplateMark::counter(Rect::new(rect.min_x() - badge * 0.55, rect.min_y() - badge * 0.55, badge, badge), counter, index + 1));
    }

    // The column: the title, then each step's number and words.
    let column_x = margin + size[0] + 52.0;
    let column_width = canvas[0] - column_x - margin;
    let mut column = Vec::new();
    let mut y = 0.0;
    if let Some(title) = analysis.title.clone().or_else(|| sheet.and_then(|s| s.first(Role::Title)).and_then(|e| e.text.clone())) {
        let style = MarkStyle::text(TextPreset::Title, ink, 32.0);
        for line in wrapped(&title, &style, column_width, cx) {
            let rect = text_box(&line, &style, [column_x, y], cx.measure);
            column.push(TemplateMark::text(rect, style, &line));
            y = rect.max_y() + 2.0;
        }
        y += 22.0;
    }
    let text = MarkStyle::text(TextPreset::Plain, ink, 18.0);
    for (index, step) in steps.iter().enumerate() {
        column.push(TemplateMark::counter(Rect::new(column_x, y, 28.0, 28.0), counter, index + 1));
        let mut line_y = y + 2.0;
        for line in wrapped(&step.text, &text, column_width - 42.0, cx) {
            let rect = text_box(&line, &text, [column_x + 42.0, line_y], cx.measure);
            column.push(TemplateMark::text(rect, text, &line));
            line_y = rect.max_y();
        }
        y = (y + 28.0).max(line_y) + 18.0;
    }
    // Centered on the canvas's height.
    let shift = (canvas[1] - y) / 2.0;
    marks.extend(column.iter().map(|m| m.offset(0.0, shift)));
    Composition { config, items: vec![item], marks, background, wallpaper: None }
}
