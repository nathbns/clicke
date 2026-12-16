//! Focus (`TemplateFocus.swift`): the one thing that matters in the capture — its main button,
//! its key figure, what's shown for an instruction — framed in the accent color, the rest dimmed
//! by a spotlight.

use super::analysis::ScreenshotAnalysis;
use super::background::Background;
use super::compose::{Composition, accent_for, image_rect};
use super::marks::{MarkKind, MarkShape, MarkStyle, TemplateMark};
use super::rect::Rect;
use super::sheet::{CaptureSheet, Kind, Role};
use super::template::{Frame, Template};
use crate::document::{CanvasGeometry, CanvasItem};
use crate::style::CanvasStyle;

/// What to put in the light (0…1 of the visible image), if the capture says.
pub fn target(sheet: &CaptureSheet) -> Option<Rect> {
    match sheet.kind {
        Kind::Dashboard if sheet.first(Role::Figure).is_some() => return sheet.first(Role::Figure).map(|e| e.rect),
        Kind::Tutorial if sheet.first(Role::Visual).is_some() => return sheet.first(Role::Visual).map(|e| e.rect),
        _ => {}
    }
    [Role::PrimaryButton, Role::Figure, Role::Visual].into_iter().find_map(|role| sheet.first(role)).map(|e| e.rect)
}

pub fn compose(base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis, look: Frame) -> Composition {
    let mut config = original.clone();
    let mut item = base.clone();
    Template::dress(&mut item.style, look, 40.0);
    config.padding = (item.framed_size()[0] * 0.09).round();
    let first = analysis.palette.first();
    let background = Background::deep(first, analysis.palette.second());
    let featured = analysis.plan.as_ref().and_then(|p| p.featured.first()).and_then(|&i| analysis.sheet.as_ref()?.element(i)).map(|e| e.rect);
    let Some(target) = analysis.sheet.as_ref().and_then(|sheet| featured.or_else(|| target(sheet))) else {
        return Composition { config, items: vec![item], marks: Vec::new(), background, wallpaper: None };
    };
    let frame = Rect::from_array(CanvasGeometry::new(&config, std::slice::from_ref(&item)).image_frame(&item, 1.0));
    let rect = image_rect(target, frame);
    let margin = (rect.w.min(rect.h) * 0.35).max(10.0);
    let lit = rect.inset(-margin, -margin);
    let accent = accent_for(first);
    let spotlight = MarkStyle { color: accent, ..MarkStyle::default_for(MarkKind::Spotlight) };
    let outline = MarkStyle { color: accent, size: 4.0, ..MarkStyle::default_for(MarkKind::Rectangle) };
    let marks = vec![
        TemplateMark::new(MarkKind::Spotlight, MarkShape::Box(lit), spotlight),
        TemplateMark::new(MarkKind::Rectangle, MarkShape::Box(lit.inset(-2.0, -2.0)), outline),
    ];
    Composition { config, items: vec![item], marks, background, wallpaper: None }
}
