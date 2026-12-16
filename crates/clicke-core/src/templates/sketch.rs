//! Sketch (`TemplateSketch` in `TemplateBlocks.swift`): annotated by hand — wobbly marker circles
//! around what matters, arrows drawn in one stroke, and handwritten notes in the margin, like a
//! person did it with a felt pen.

use std::collections::HashSet;

use super::analysis::ScreenshotAnalysis;
use super::background::Background;
use super::blocks::{CaptureParts, PartKind};
use super::compose::{Composition, Context, image_rect};
use super::marks::{MarkKind, MarkShape, MarkStyle, TemplateMark, TextPreset, colors, text_box};
use super::rect::Rect;
use super::sheet::CaptureSheet;
use super::template::{Frame, Template};
use crate::document::{CanvasGeometry, CanvasItem};
use crate::style::CanvasStyle;

/// A note on a part of the capture.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// 0…1 of the visible image.
    pub target: Rect,
    pub text: String,
}

/// Notes for the capture's key parts, in French or English, when none are given.
pub fn notes(sheet: &CaptureSheet, french: bool) -> Vec<Note> {
    let mut seen = HashSet::new();
    let mut notes = Vec::new();
    for part in CaptureParts::of(sheet) {
        if !seen.insert(part.kind) {
            continue;
        }
        let text = match part.kind {
            PartKind::Action => if french { "Cliquez ici !" } else { "Click here!" },
            PartKind::Visual => if french { "Regardez !" } else { "Look!" },
            PartKind::Figure => if french { "Le chiffre clé" } else { "Key number" },
            PartKind::Title => if french { "On commence ici" } else { "Start here" },
            _ => continue,
        };
        notes.push(Note { target: part.anchor, text: text.to_owned() });
    }
    notes.truncate(3);
    notes
}

pub fn compose(base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis, given: Option<Vec<Note>>, look: Frame, cx: &Context) -> Option<Composition> {
    let sheet = analysis.sheet.as_ref()?;
    let planned: Vec<Note> = analysis
        .plan
        .as_ref()
        .map(|p| p.notes.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|mark| sheet.element(mark.element).map(|e| Note { target: e.rect, text: mark.text.clone() }))
        .collect();
    let notes = given.unwrap_or_else(|| if planned.is_empty() { notes(sheet, cx.app_french) } else { planned });
    if notes.is_empty() {
        return None;
    }
    let mut config = original.clone();
    config.canvas_preset_id = None;
    let mut item = base.clone();
    Template::dress(&mut item.style, look, 14.0);
    // Room in the margins for the notes.
    let framed = item.framed_size();
    config.padding = (framed[0].max(framed[1]) * 0.15).round();
    let geometry = CanvasGeometry::new(&config, std::slice::from_ref(&item));
    let frame = Rect::from_array(geometry.image_frame(&item, 1.0));
    let canvas = Rect::new(0.0, 0.0, geometry.canvas_size[0], geometry.canvas_size[1]);
    let pen = MarkStyle { color: colors::MARKER, size: (frame.w * 0.0045).max(4.0), ..MarkStyle::default_for(MarkKind::Pen) };
    let note = MarkStyle::text(TextPreset::Handwritten, colors::WHITE, (frame.w * 0.028).max(24.0));

    let mut marks = Vec::new();
    let mut taken: Vec<Rect> = Vec::new();
    for (index, item) in notes.iter().enumerate() {
        let target = image_rect(item.target, frame);
        marks.push(TemplateMark::new(MarkKind::Pen, MarkShape::Stroke(wobbly_ellipse(target, index)), pen));
        // The note in the margin closest to its target, where it has room; on two lines when
        // it's wider than the margins.
        let mut text = item.text.clone();
        let margin = (frame.min_x() - canvas.min_x()).max(canvas.max_x() - frame.max_x()) - 40.0;
        if text_box(&text, &note, [0.0, 0.0], cx.measure).w > margin {
            let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
            if words.len() >= 2 {
                let half = words.len().div_ceil(2);
                text = format!("{}\n{}", words[..half].join(" "), words[half..].join(" "));
            }
        }
        let size = text_box(&text, &note, [0.0, 0.0], cx.measure);
        let (w, h) = (size.w, size.h);
        let room = canvas.inset(14.0, 10.0);
        let gap = 26.0;
        let clamped_y = (target.mid_y() - h / 2.0).max(room.min_y()).min(room.max_y() - h);
        let clamped_x = (target.mid_x() - w / 2.0).max(room.min_x()).min(room.max_x() - w);
        let candidates = [
            Rect::new(frame.min_x() - w - gap, clamped_y, w, h),
            Rect::new(frame.max_x() + gap, clamped_y, w, h),
            Rect::new(clamped_x, frame.min_y() - h - gap * 0.7, w, h),
            Rect::new(clamped_x, frame.max_y() + gap * 0.7, w, h),
        ];
        // The arrow should cross as little of the capture as it can.
        let inside = [target.min_x() - frame.min_x(), frame.max_x() - target.max_x(), target.min_y() - frame.min_y(), frame.max_y() - target.max_y()];
        let fitting = candidates.iter().zip(inside).filter(|(b, _)| room.contains(b) && !taken.iter().any(|t| b.inset(-8.0, -8.0).intersects(t)));
        let Some((&b, _)) = super::reader::first_min(fitting, |(_, d)| *d) else { continue };
        taken.push(b);
        marks.push(TemplateMark::text(b, note, &text));
        // From the note's side facing the target to the edge of its circle.
        let start = if b.max_x() < frame.min_x() {
            [b.max_x() + 6.0, b.mid_y()]
        } else if b.min_x() > frame.max_x() {
            [b.min_x() - 6.0, b.mid_y()]
        } else if b.max_y() < frame.min_y() {
            [b.mid_x(), b.max_y() + 4.0]
        } else {
            [b.mid_x(), b.min_y() - 4.0]
        };
        let ring = ellipse(target);
        let angle = (start[1] - target.mid_y()).atan2(start[0] - target.mid_x());
        let end = [target.mid_x() + angle.cos() * (ring[0] / 2.0 + 6.0), target.mid_y() + angle.sin() * (ring[1] / 2.0 + 6.0)];
        marks.extend(hand_arrow(start, end, &pen, index));
    }
    // On paper, like notes taken by hand (their ink follows it).
    let first = analysis.palette.first();
    Some(Composition { config, items: vec![item], marks, background: Background::paper(first, analysis.palette.last()), wallpaper: None })
}

/// The size of the ring drawn around `rect`: close to it, its corners just poking out.
pub fn ellipse(rect: Rect) -> [f64; 2] { [rect.w * 1.14 + 22.0, rect.h * 1.3 + 18.0] }

/// An ellipse drawn in one go: a little more than one turn, not quite round.
pub fn wobbly_ellipse(rect: Rect, seed: usize) -> Vec<[f64; 2]> {
    let size = ellipse(rect);
    let (rx, ry) = (size[0] / 2.0, size[1] / 2.0);
    let phase = seed as f64 * 1.7;
    (0..=72)
        .map(|step| {
            let t = step as f64 / 64.0 * 2.0 * std::f64::consts::PI - 0.4;
            let wobble = 1.0 + 0.035 * (t * 3.0 + phase).sin() + 0.02 * (t * 7.0 + phase).sin();
            [rect.mid_x() + t.cos() * wobble * rx, rect.mid_y() + t.sin() * wobble * ry * (1.0 + step as f64 / 72.0 * 0.06)]
        })
        .collect()
}

/// An arrow drawn by hand: a slightly curved stroke and a two-stroke head.
pub fn hand_arrow(start: [f64; 2], end: [f64; 2], style: &MarkStyle, seed: usize) -> Vec<TemplateMark> {
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let length = dx.hypot(dy).max(1.0);
    let bend = if seed.is_multiple_of(2) { 1.0 } else { -1.0 } * (length * 0.18).min(40.0);
    let control = [(start[0] + end[0]) / 2.0 - dy / length * bend, (start[1] + end[1]) / 2.0 + dx / length * bend];
    let seed = seed as f64;
    let points: Vec<[f64; 2]> = (0..=24)
        .map(|step| {
            let t = step as f64 / 24.0;
            let x = (1.0 - t) * (1.0 - t) * start[0] + 2.0 * (1.0 - t) * t * control[0] + t * t * end[0];
            let y = (1.0 - t) * (1.0 - t) * start[1] + 2.0 * (1.0 - t) * t * control[1] + t * t * end[1];
            [x + (t * 9.0 + seed).sin() * 1.2, y + (t * 7.0 + seed).cos() * 1.2]
        })
        .collect();
    // The head, along the last stretch of the stroke.
    let tail = points[points.len() - 4];
    let angle = (end[1] - tail[1]).atan2(end[0] - tail[0]);
    let head = (style.size * 4.0).max(14.0);
    let wing = |turn: f64| vec![end, [end[0] - (angle + turn).cos() * head, end[1] - (angle + turn).sin() * head]];
    vec![
        TemplateMark::new(MarkKind::Pen, MarkShape::Stroke(points), *style),
        TemplateMark::new(MarkKind::Pen, MarkShape::Stroke(wing(0.5)), *style),
        TemplateMark::new(MarkKind::Pen, MarkShape::Stroke(wing(-0.5)), *style),
    ]
}
