//! The Canvas page (`CanvasInspector.swift`): the canvas size (Auto or a platform's size),
//! the export format, and Reset Style.

use clicke_core::document::choices::{self, SliderUnit};
use clicke_core::style::{CanvasPreset, ExportFormat};
use rune::{El, Tx, col, row, text};

use super::controls::{self as c, BODY, Ink, Segment};
use super::edit;
use crate::app::Clicke;
use crate::editor::{default_look, document_changed, glyphs, render};
use crate::i18n::tr_app as tr;

pub fn sections(s: &Clicke, ink: &Ink) -> Vec<El> {
    let Some(session) = &s.editor.session else { return Vec::new() };
    let doc = &session.doc;
    let selected = doc.config.canvas_preset();
    let geometry = doc.geometry();
    let auto_ratio = if selected.is_none() { geometry.canvas_size[0] / geometry.canvas_size[1].max(1.0) } else { 1.0 };
    let detail = selected.as_ref().map_or_else(|| tr("Auto"), |p| format!("{} {}", p.platform, p.name));
    let browsed = s.editor.studio.inspector.browsed_platform.clone();
    // "" is Auto.
    let shown = browsed.unwrap_or_else(|| selected.as_ref().map_or_else(String::new, |p| p.platform.to_string()));
    let mut platforms: Vec<&'static str> = Vec::new();
    for preset in CanvasPreset::all() {
        if !platforms.contains(&preset.platform) {
            platforms.push(preset.platform);
        }
    }
    let mut chips = vec![c::chip(
        ink,
        "platform-auto",
        tr("Auto"),
        Some(c::aspect_glyph(auto_ratio, [13.0, 11.0], c::chip_fg(ink, shown.is_empty()), true)),
        shown.is_empty(),
        None,
        |s, _| s.editor.studio.inspector.browsed_platform = Some(String::new()),
    )];
    for platform in platforms {
        let on = shown == platform;
        let glyph = rune::icon(glyphs::sf(choices::platform_symbol(platform)), 13.0).color(c::chip_fg(ink, on));
        chips.push(c::chip(ink, format!("platform-{}", platform.to_lowercase().replace(' ', "-")), platform.to_string(), Some(glyph), on, None, move |s, _| {
            s.editor.studio.inspector.browsed_platform = Some(platform.to_string())
        }));
    }
    let mut sizes = Vec::new();
    if shown.is_empty() {
        sizes.push(size_row(ink, "size-auto", tr("Auto"), tr("Fits the images"), auto_ratio, true, selected.is_none(), None, None));
    } else {
        for preset in CanvasPreset::all().into_iter().filter(|p| p.platform == shown) {
            let on = selected.as_ref().is_some_and(|p| p.id == preset.id);
            let help = format!("{} {}, {} × {} px", preset.platform, preset.name, preset.width, preset.height);
            sizes.push(size_row(
                ink,
                &format!("size-{}", preset.id),
                preset.name.to_string(),
                choices::dimensions(preset.width, preset.height),
                preset.aspect_ratio(),
                false,
                on,
                Some(help),
                Some(preset.id.clone()),
            ));
        }
    }
    let picker = col()
        .key("canvas-sizes")
        .w_full()
        .gap(10.0)
        .py(4.0)
        .child(c::flow("canvas-platforms", chips).label(tr("Platforms")))
        .child(col().w_full().gap(2.0).children(sizes).label(tr("Canvas Sizes")));
    let size = c::section(ink, "canvas-size", Some(c::header(ink, "Canvas Size", Some(detail))), vec![picker], None);

    let (format, quality) = render::saved_format();
    let formats = [ExportFormat::Png, ExportFormat::Jpeg];
    let format_picker = c::segmented(
        ink,
        "export-format",
        "Format",
        formats.iter().map(|f| Segment::title(f.title().to_string())).collect(),
        formats.iter().position(|f| *f == format),
        false,
        c::CHIP_HEIGHT,
        true,
        move |_, i, _| render::save_format(formats[i]),
    );
    let mut export_rows = vec![c::labeled(ink, "export-format-row", "Format", format_picker)];
    if format == ExportFormat::Jpeg {
        export_rows.push(c::slider(ink, "export-quality", "Quality", quality, (0.3, 1.0), None, SliderUnit::Fraction, Some(0.9), true, |_, v, _, _| render::save_quality(v)));
    }
    export_rows.push(c::labeled(
        ink,
        "export-size",
        "Image size",
        c::value(ink, geometry.pixel_size_description()),
    ));
    let export = c::section(ink, "export", Some(c::header(ink, "Export", None)), export_rows, None);

    let reset = c::section(
        ink,
        "reset-style",
        None,
        vec![row().w_full().justify_end().py(2.0).child(c::button(ink, "reset-style-button", "Reset Style", None, true, None, reset_style))],
        Some(tr("New screenshots always open with the default style. Reset Style brings it back.")),
    );
    vec![size, export, reset]
}

/// A canvas size (`CanvasSizeRow`): its name, its pixels and its shape; raised when chosen.
#[allow(clippy::too_many_arguments)]
fn size_row(ink: &Ink, key: &str, name: String, detail: String, ratio: f64, dashed: bool, selected: bool, help: Option<String>, id: Option<String>) -> El {
    let mut r = row()
        .key(key.to_string())
        .w_full()
        .h(30.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(c::RADIUS)
        .role("radio")
        .checked(selected)
        .label(name.clone())
        .child(text(name).font(if selected { c::BODY_MEDIUM } else { BODY }).color(c::chip_fg(ink, selected)).truncate().grow(1.0).shrink())
        .child(text(detail).font(c::MONO).color(if selected { ink.secondary } else { ink.faint }).nowrap())
        .child(c::aspect_glyph(ratio, [18.0, 14.0], c::chip_fg(ink, selected), dashed));
    if let Some(help) = help {
        r = r.help(help);
    }
    if selected {
        r = r.fill(ink.tile_hover).border(1.0, ink.border_strong);
    } else {
        r = ink.k.interactive(r).on_press(move |s: &mut Clicke, tx: &mut Tx| {
            let id = id.clone();
            s.editor.studio.inspector.browsed_platform = None;
            edit(s, tx, move |doc, _| doc.config.canvas_preset_id = id);
        });
    }
    r
}

/// Reset Style: the look a capture opens with, for the canvas and every layer (one undo step).
fn reset_style(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    session.reset_style(&default_look());
    s.editor.studio.inspector.browsed_platform = None;
    document_changed(s, tx);
}
