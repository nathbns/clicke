//! The capture's useful parts and the templates made of them (`TemplateBlocks.swift`): Bento
//! (a grid of cards) and Relief (parts lifting off the capture). Sketch is in `sketch.rs`.

use super::analysis::{ScreenshotAnalysis, overlap, whole};
use super::background::Background;
use super::compose::{Composition, cropped, image_rect};
use super::rect::Rect;
use super::sheet::{CaptureSheet, Role};
use super::template::{glass, shadow, white_border};
use crate::document::{CanvasGeometry, CanvasItem};
use crate::style::{CanvasStyle, Mockup};

/// What a part of the capture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    Title,
    Action,
    Visual,
    Figure,
    Navigation,
    Fields,
}

/// A useful part of the capture, to show on its own: its title block, its main action, what it
/// shows, its key figure…
#[derive(Clone, Debug, PartialEq)]
pub struct CapturePart {
    pub kind: PartKind,
    /// 0…1 of the visible image, never cutting a line of text.
    pub rect: Rect,
    /// Its words, if it has some (a button's label, a title).
    pub label: Option<String>,
    /// The element the part is about (its button, its figure), 0…1.
    pub anchor: Rect,
}

pub struct CaptureParts;

fn text_lines(sheet: &CaptureSheet) -> Vec<Rect> { sheet.elements.iter().filter(|e| e.text.is_some()).map(|e| e.rect).collect() }

fn union_of(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> { rects.into_iter().reduce(|a, b| a.union(&b)) }

impl CaptureParts {
    /// The capture's useful parts, the ones about the `featured` elements (sheet indices) first.
    pub fn of_featured(sheet: &CaptureSheet, featured: &[usize]) -> Vec<CapturePart> {
        let mut parts = CaptureParts::of(sheet);
        if featured.is_empty() {
            return parts;
        }
        let lines = text_lines(sheet);
        let mut chosen = Vec::new();
        for element in featured.iter().filter_map(|&i| sheet.element(i)) {
            if let Some(found) = parts.iter().position(|p| p.anchor.intersects(&element.rect) || p.rect.contains(&element.rect)) {
                chosen.push(parts.remove(found));
                continue;
            }
            // An element no part is about: a part of its own, around it (a button, a figure, a
            // picture, a heading — a field's label alone isn't worth a card).
            let kind = match element.role {
                Role::PrimaryButton | Role::Button => PartKind::Action,
                Role::Figure => PartKind::Figure,
                Role::Visual => PartKind::Visual,
                Role::Title | Role::Heading => PartKind::Title,
                _ => continue,
            };
            let r = element.rect;
            let area = r.inset(-(r.w * 0.5).max(0.04), -(r.h * 1.2).max(0.04)).clipped(&Rect::UNIT);
            chosen.push(CapturePart { kind, rect: whole(area, &lines), label: element.text.clone(), anchor: r });
        }
        chosen.extend(parts);
        chosen
    }

    /// The capture's useful parts, the most telling first.
    pub fn of(sheet: &CaptureSheet) -> Vec<CapturePart> {
        let lines = text_lines(sheet);
        let whole = |rect: Rect| whole(rect.clipped(&Rect::UNIT), &lines);
        let mut parts = Vec::new();

        if let Some(title) = sheet.first(Role::Title) {
            // The title and the lines that follow it (a subtitle, an instruction).
            let t = title.rect;
            let following = sheet.elements.iter().filter(|e| {
                let r = e.rect;
                r.min_y() > t.min_y()
                    && r.min_y() - t.max_y() < t.h * 3.0
                    && (r.min_x() - t.min_x()).abs() < 0.05
                    && matches!(e.role, Role::Instruction | Role::Text | Role::Heading | Role::Paragraph)
            });
            let block = following.fold(t, |sum, e| sum.union(&e.rect));
            let margin = t.h * 0.6;
            parts.push(CapturePart { kind: PartKind::Title, rect: whole(block.inset(-margin, -margin)), label: title.text.clone(), anchor: t });
        }
        if let Some(primary) = sheet.first(Role::PrimaryButton) {
            let r = primary.rect;
            parts.push(CapturePart { kind: PartKind::Action, rect: whole(r.inset(-r.w * 0.7, -r.h * 1.6)), label: primary.text.clone(), anchor: r });
        }
        for visual in sheet.all(Role::Visual).into_iter().take(2) {
            let r = visual.rect;
            parts.push(CapturePart { kind: PartKind::Visual, rect: whole(r.inset(-r.w * 0.08, -r.h * 0.12)), label: None, anchor: r });
        }
        for figure in sheet.all(Role::Figure).into_iter().take(2) {
            // With its name above it ("Revenue" over "$48,210") and its change under it.
            let f = figure.rect;
            let around = sheet.elements.iter().filter(|e| (e.rect.min_x() - f.min_x()).abs() < 0.04 && (e.rect.mid_y() - f.mid_y()).abs() < f.h * 2.2);
            let block = around.fold(f, |sum, e| sum.union(&e.rect));
            parts.push(CapturePart { kind: PartKind::Figure, rect: whole(block.inset(-block.w * 0.25, -block.h * 0.35)), label: figure.text.clone(), anchor: f });
        }
        let fields: Vec<Rect> = sheet.elements.iter().filter(|e| matches!(e.role, Role::FieldLabel | Role::FieldValue)).map(|e| e.rect).collect();
        if fields.len() >= 2
            && let Some(block) = union_of(fields)
        {
            parts.push(CapturePart { kind: PartKind::Fields, rect: whole(block.inset(-0.02, -0.02)), label: None, anchor: block });
        }
        let navigation: Vec<Rect> = sheet.all(Role::Navigation).into_iter().map(|e| e.rect).collect();
        if navigation.len() >= 3
            && let Some(block) = union_of(navigation)
        {
            parts.push(CapturePart { kind: PartKind::Navigation, rect: whole(block.inset(-0.02, -0.02)), label: None, anchor: block });
        }
        // A part much like another (the title block holding the instruction's visual…) once.
        let mut kept: Vec<CapturePart> = Vec::new();
        for part in parts {
            if !kept.iter().any(|k| overlap(&k.rect, &part.rect) > 0.6) {
                kept.push(part);
            }
        }
        kept
    }

    /// A window of `aspect` showing `rect` that cuts as few lines of text as it can (moved or
    /// grown a little), 0…1 of an image of `pixels`.
    pub fn framed(rect: Rect, aspect: f64, pixels: [f64; 2], lines: &[Rect]) -> Rect {
        let base = CaptureParts::shaped(rect, aspect, pixels);
        let cuts = |window: &Rect| {
            lines
                .iter()
                .filter(|line| match line.intersection(window) {
                    Some(shared) if shared.w > 0.001 && shared.h > 0.001 => !window.inset(-0.002, -0.002).contains(line),
                    _ => false,
                })
                .count() as f64
        };
        let wanted = rect.clipped(&base);
        let mut best = base;
        let mut best_score = cuts(&base) * 10.0;
        for grow in [1.0, 1.12, 1.25, 1.4, 1.6] {
            let mut width = base.w * pixels[0] * grow;
            let mut height = width / aspect;
            if width > pixels[0] {
                width = pixels[0];
                height = width / aspect;
            }
            if height > pixels[1] {
                height = pixels[1];
                width = height * aspect;
            }
            let size = [width / pixels[0], height / pixels[1]];
            for dx in [-0.3, -0.15, 0.0, 0.15, 0.3] {
                for dy in [-0.3, -0.15, 0.0, 0.15, 0.3] {
                    let x = (base.mid_x() - size[0] / 2.0 + dx * size[0]).max(0.0).min(1.0 - size[0]);
                    let y = (base.mid_y() - size[1] / 2.0 + dy * size[1]).max(0.0).min(1.0 - size[1]);
                    let window = Rect::new(x, y, size[0], size[1]);
                    if !window.inset(-0.002, -0.002).contains(&wanted) {
                        continue;
                    }
                    let score = cuts(&window) * 10.0 + (grow - 1.0) * 4.0 + (f64::abs(dx) + f64::abs(dy)) * 0.5;
                    if score < best_score {
                        best = window;
                        best_score = score;
                    }
                }
            }
        }
        best
    }

    /// `rect` (0…1 of an image of `pixels`) grown or trimmed to `aspect` (width / height),
    /// around its center, inside the image.
    pub fn shaped(rect: Rect, aspect: f64, pixels: [f64; 2]) -> Rect {
        let mut width = rect.w * pixels[0];
        let mut height = rect.h * pixels[1];
        if width / height.max(1.0) < aspect {
            width = height * aspect;
        } else {
            height = width / aspect;
        }
        if width > pixels[0] {
            width = pixels[0];
            height = width / aspect;
        }
        if height > pixels[1] {
            height = pixels[1];
            width = height * aspect;
        }
        let (cx, cy) = (rect.mid_x() * pixels[0], rect.mid_y() * pixels[1]);
        let x = (cx - width / 2.0).max(0.0).min(pixels[0] - width);
        let y = (cy - height / 2.0).max(0.0).min(pixels[1] - height);
        Rect::new(x / pixels[0], y / pixels[1], width / pixels[0], height / pixels[1])
    }
}

// MARK: - Bento

/// The capture's useful parts as a grid of rounded cards of different sizes: the whole on the
/// left, the parts that tell the story on the right.
pub fn bento(base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis) -> Option<Composition> {
    let sheet = analysis.sheet.as_ref()?;
    let featured = analysis.plan.as_ref().map(|p| p.featured.as_slice()).unwrap_or_default();
    let parts: Vec<CapturePart> = CaptureParts::of_featured(sheet, featured).into_iter().take(4).collect();
    if parts.len() < 2 {
        return None;
    }
    let mut config = original.clone();
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 0.0;
    let canvas = [1200.0, 675.0];
    let size = base.image_size();
    let cells = grid(canvas, size[0] / size[1].max(1.0), parts.len());
    let visible = Rect::from_array(base.crop.pixel_rect(base.image.pixel_size()));
    let lines = text_lines(sheet);
    // The whole capture in the big card, its parts zoomed in the others.
    let mut whole_card = base.clone();
    card_style(&mut whole_card);
    place(&mut whole_card, cells[0], &config, canvas);
    let mut items = vec![whole_card];
    for (index, cell) in cells.iter().skip(1).enumerate() {
        let Some(part) = parts.get(index) else { break };
        let area = CaptureParts::framed(part.rect, cell.w / cell.h, [visible.w, visible.h], &lines);
        let mut card = cropped(base, area);
        card_style(&mut card);
        card.z_index = (index + 1) as f64;
        place(&mut card, *cell, &config, canvas);
        items.push(card);
    }
    let first = analysis.palette.first();
    Some(Composition { config, items, marks: Vec::new(), background: Background::paper(first, analysis.palette.last()), wallpaper: None })
}

fn card_style(card: &mut CanvasItem) {
    card.style.mockup = Mockup::None;
    card.style.corner_radius = 18.0;
    card.style.shadow = shadow(26.0, 0.26, 12.0);
}

/// The cards (canvas points): the capture's at its own shape, as large as leaves room for the
/// others — a column on its right and, when there's height left, a row under it.
pub fn grid(canvas: [f64; 2], aspect: f64, parts: usize) -> Vec<Rect> {
    let (margin, gap) = (34.0, 16.0);
    let inner = Rect::new(margin, margin, canvas[0] - margin * 2.0, canvas[1] - margin * 2.0);
    let width = (inner.w * 0.64).min(inner.h * aspect);
    let height = width / aspect;
    let main = Rect::new(inner.min_x(), inner.min_y(), width, height);
    let below = inner.h - height - gap;
    let row_count = if below >= 120.0 { parts.saturating_sub(2).min(2) } else { 0 };
    let column_count = (parts - row_count).min(3);
    let mut cells = vec![main];
    let column_x = main.max_x() + gap;
    let row_height = (inner.h - gap * (column_count as f64 - 1.0)) / column_count as f64;
    for row in 0..column_count {
        cells.push(Rect::new(column_x, inner.min_y() + row as f64 * (row_height + gap), inner.max_x() - column_x, row_height));
    }
    if row_count > 0 {
        let cell_width = (width - gap * (row_count as f64 - 1.0)) / row_count as f64;
        for column in 0..row_count {
            cells.push(Rect::new(inner.min_x() + column as f64 * (cell_width + gap), main.max_y() + gap, cell_width, below));
        }
    } else {
        // No row: the capture's card centered on the height.
        cells[0].y = inner.mid_y() - height / 2.0;
    }
    cells
}

/// Sizes and moves `item` to fill `cell` (canvas points) on a canvas preset.
pub fn place(item: &mut CanvasItem, cell: Rect, config: &CanvasStyle, canvas: [f64; 2]) {
    let fitted = CanvasGeometry::new(config, std::slice::from_ref(item)).layer_size(item);
    item.scale = (cell.w / fitted[0].max(1.0) * 100.0).max(10.0);
    item.offset = [(cell.mid_x() - canvas[0] / 2.0).round(), (cell.mid_y() - canvas[1] / 2.0).round()];
}

// MARK: - Relief

/// The capture, and its key parts lifting off it: each part, a little larger, framed in white,
/// floats right above where it is, with a deep shadow.
pub fn relief(base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis) -> Option<Composition> {
    let sheet = analysis.sheet.as_ref()?;
    let featured = analysis.plan.as_ref().map(|p| p.featured.as_slice()).unwrap_or_default();
    let parts: Vec<CapturePart> =
        CaptureParts::of_featured(sheet, featured).into_iter().filter(|p| p.kind != PartKind::Navigation && p.kind != PartKind::Fields).take(2).collect();
    if parts.is_empty() {
        return None;
    }
    let mut config = original.clone();
    config.canvas_preset_id = None;
    let mut item = base.clone();
    glass(&mut item.style);
    item.style.frame_width = 18.0;
    config.padding = (item.framed_size()[0] * 0.1).round();
    let geometry = CanvasGeometry::new(&config, std::slice::from_ref(&item));
    let frame = Rect::from_array(geometry.image_frame(&item, 1.0));
    let center = [geometry.canvas_size[0] / 2.0, geometry.canvas_size[1] / 2.0];
    let mut items = vec![item];
    for (index, part) in parts.iter().enumerate() {
        let mut lifted = cropped(base, part.rect);
        white_border(&mut lifted.style);
        lifted.style.frame_width = 4.0;
        lifted.style.corner_radius = 12.0;
        lifted.style.shadow = shadow(46.0, 0.5, 26.0);
        lifted.z_index = (index + 1) as f64;
        // Right over its place in the capture, 12% larger, a little up and to the left.
        let source = image_rect(part.rect, frame);
        let natural = lifted.framed_size();
        lifted.scale = (source.w * 1.12 / (natural[0] - 8.0).max(1.0) * 100.0).max(10.0);
        let lift = [-frame.w * 0.012, -frame.h * 0.02];
        lifted.offset = [(source.mid_x() + lift[0] - center[0]).round(), (source.mid_y() + lift[1] - center[1]).round()];
        items.push(lifted);
    }
    let first = analysis.palette.first();
    Some(Composition { config, items, marks: Vec::new(), background: Background::deep(first, analysis.palette.last()), wallpaper: None })
}
