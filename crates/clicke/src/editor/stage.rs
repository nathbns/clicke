//! The editor's main area (`ScreenshotPreviewCanvas.swift`): the live canvas fitted on a neutral
//! workspace, with layer selection, dragging and resizing. The canvas stays where it is, fitted
//! to the window: only the layers move on it. Crop zooms out to show the whole image being
//! cropped; Select Text shows its layer straight with the text over it.

use std::borrow::Cow;

use clicke_core::document::CanvasItem;
use clicke_core::document::modes::ModeId;
use clicke_core::style::BackgroundType;
use rune::{Color, Cursor, Cx, Drag, El, Phase, PointerPress, Spring, Tx, el};

use super::assets::{self, Background};
use super::canvas::{self, Paint, gray};
use super::{actions, crop, document_changed, live_text, modes};
use crate::app::Clicke;

/// The workspace element's key (its size is the canvas's viewport).
pub const WORKSPACE_KEY: &str = "editor-workspace";
/// Space kept around the fitted canvas, in points.
const MARGIN: f64 = 32.0;
/// Zoom range (`ScreenshotEditorViewModel.zoomRange`).
const ZOOM_RANGE: (f64, f64) = (0.05, 8.0);

/// A layer being moved or resized with the pointer.
#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    Move { id: u64, start: [f64; 2], zoom: f64 },
    Resize { id: u64, start_scale: f64, corner: [f64; 2], center: [f64; 2], moved: bool },
}

/// The zoom that fits a `canvas`-point canvas in `viewport` with a margin, never above 1.
pub fn fit_zoom(canvas: [f64; 2], viewport: [f64; 2]) -> f64 {
    if viewport[0] <= MARGIN * 2.0 || viewport[1] <= MARGIN * 2.0 || canvas[0] <= 0.0 || canvas[1] <= 0.0 {
        return 1.0;
    }
    let fit = ((viewport[0] - MARGIN * 2.0) / canvas[0]).min((viewport[1] - MARGIN * 2.0) / canvas[1]).min(1.0);
    fit.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1)
}

pub fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    let dark = cx.system_dark();
    let kit = crate::ui::kit(cx);
    let chrome = Chrome { accent: kit.c.bg_accent, edge: kit.c.border_base };
    let viewport = cx.layout_size(WORKSPACE_KEY).map(|[w, h]| [w as f64, h as f64]).unwrap_or_else(|| {
        let (w, h) = cx.window_size();
        [w as f64, h as f64]
    });
    let device_scale = cx.env().scale.max(1.0) as f64;
    let mode = modes::current(s);
    // Clicks on the workspace (and the canvas's empty areas) deselect, or end Crop and Select Text.
    let workspace = el()
        .key(WORKSPACE_KEY)
        .w_full()
        .h_full()
        .clip_rounded(0.0)
        .role("group")
        .label(crate::i18n::tr_app("Canvas"))
        .on_press(modes::workspace_clicked);
    if s.editor.session.is_none() {
        return workspace;
    }
    // A mode running on a layer draws its own canvas.
    let content = match modes::spec(mode).filter(|_| s.editor.studio.modes.run.is_some()) {
        Some(spec) => (spec.canvas)(s, cx, [viewport[0] as f32, viewport[1] as f32]),
        None => stage(s, viewport, device_scale, dark, chrome),
    };
    // Each mode's canvas fades into the next one's.
    workspace.child(
        el().key(format!("stage-{}", mode.0))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .transition_motion(super::studio::crossfade(), super::studio::crossfade())
            .child(content),
    )
}

/// The stage's own colors: the selection's accent and the canvas's hairline.
#[derive(Clone, Copy)]
struct Chrome {
    accent: Color,
    edge: Color,
}

/// The canvas, centered, lifted off the workspace: with the layers' handles in Style, under
/// the crop editor in Crop, under the selectable text in Select Text.
fn stage(s: &Clicke, viewport: [f64; 2], device_scale: f64, dark: bool, chrome: Chrome) -> El {
    let Some(session) = &s.editor.session else { return el() };
    let doc = &session.doc;
    let geometry = doc.geometry();
    let mode = modes::current(s);
    let cropping = session.crop.as_ref().filter(|_| mode == ModeId::CROP);
    let cropped_item = cropping.and_then(|c| doc.item(c.item_id));
    let text_item = s.editor.studio.text.as_ref().map(|t| t.item_id).filter(|_| mode == ModeId::TEXT);
    // What the canvas draws: the layer being cropped is drawn by the crop editor; Select Text's
    // layer is straight and in front.
    let shown: Cow<[CanvasItem]> = match (cropped_item, text_item) {
        (Some(item), _) => Cow::Owned(doc.items.iter().filter(|i| i.id != item.id).cloned().collect()),
        (None, Some(id)) => Cow::Owned(live_text::displayed_items(&doc.items, id)),
        _ => Cow::Borrowed(&doc.items),
    };
    let (zoom, origin) = match cropped_item {
        Some(item) => crop::reveal(&geometry, item, viewport),
        None => {
            let zoom = fit_zoom(geometry.canvas_size, viewport);
            (zoom, [(viewport[0] - geometry.canvas_size[0] * zoom) / 2.0, (viewport[1] - geometry.canvas_size[1] * zoom) / 2.0])
        }
    };
    let size = [geometry.canvas_size[0] * zoom, geometry.canvas_size[1] * zoom];
    let background = assets::source(&doc.config, || s.editor.desktop_picture()).and_then(|source| {
        let request = assets::preview_request(source, geometry.canvas_size, doc.config.effects.blur, zoom, device_scale, clicke_mac::wallpaper::system_is_dark());
        Background::wanted(&s.editor.background, &request, super::worker_handle(s))
    });
    let checkerboard = (doc.config.background_type == BackgroundType::Transparent).then(|| s.editor.checkerboard.tile(dark));
    let paint = Paint {
        config: &doc.config,
        items: &shown,
        geometry: &geometry,
        zoom,
        device_scale,
        full_resolution: false,
        images: &s.editor.images,
        background: background.as_ref(),
        checkerboard: checkerboard.as_ref(),
    };
    let mut canvas = el()
        .size(size[0] as f32, size[1] as f32)
        .absolute(origin[0] as f32, origin[1] as f32)
        .motion(Spring::NONE)
        // Lifts the canvas off the workspace (a shape shadow, not a shadow of the content), a
        // hairline around it.
        .fill(if dark { Color::BLACK } else { Color::WHITE })
        .shadow(2.0, 16.0, gray(0.0, if dark { 0.45 } else { 0.1 }))
        .outline(1.0, 0.0, chrome.edge)
        .child(canvas::compose(&paint).absolute(0.0, 0.0));
    // Annotate's work over the whole image.
    if let Some(overlay) = crate::annotate::overlay::view(doc, &geometry, &shown, zoom, device_scale) {
        canvas = canvas.child(overlay.absolute(0.0, 0.0));
    }
    match (cropping, cropped_item, text_item) {
        (Some(crop), Some(item), _) => canvas = canvas.child(crop::editor(s, crop, item, &geometry, zoom, device_scale)),
        (_, _, Some(id)) => {
            if let Some(overlay) = shown.iter().find(|i| i.id == id).and_then(|item| live_text::overlay(s, item, &geometry, zoom, dark)) {
                canvas = canvas.child(overlay);
            }
        }
        _ => {
            let mut items: Vec<&CanvasItem> = doc.items.iter().collect();
            items.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
            let hits: Vec<El> = items.iter().enumerate().map(|(i, item)| layer_hit(&paint, item, i)).collect();
            let handles = session.selected_item().map(|item| selection(&paint, item, chrome.accent));
            canvas = canvas.children(hits).children(handles);
        }
    }
    canvas
}

/// A layer's pointer target, over the drawn layer: click to select, drag to move, right-click
/// for its actions. Keyed `editor-layer-<n>`, `n` counting from the back.
fn layer_hit(p: &Paint, item: &CanvasItem, index: usize) -> El {
    let unit = p.unit(item);
    let framed = item.framed_size();
    let (w, h) = (framed[0] * unit, framed[1] * unit);
    let c = p.geometry.center(item, p.zoom);
    let id = item.id;
    let zoom = p.zoom;
    let target = el()
        .key(format!("editor-layer-{index}"))
        .size(w as f32, h as f32)
        .cursor(Cursor::Grab)
        .on_drag(move |s: &mut Clicke, d: &mut Drag, tx: &mut Tx| drag_layer(s, id, zoom, d, tx))
        .on_secondary_press(move |s: &mut Clicke, at: PointerPress, tx: &mut Tx| actions::layer_menu(s, id, at, tx));
    canvas::transformed(target, item, [w, h]).absolute((c[0] - w / 2.0) as f32, (c[1] - h / 2.0) as f32)
}

/// Starts on mouse down (so a click selects), moves the layer while dragging: one undo step.
fn drag_layer(s: &mut Clicke, id: u64, zoom: f64, d: &mut Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let Some(session) = &mut s.editor.session else { return };
            let Some(item) = session.doc.item(id) else { return };
            let start = item.offset;
            session.selected = Some(id);
            session.begin_interaction();
            s.editor.gesture = Some(Gesture::Move { id, start, zoom });
        }
        Phase::Move => {
            let Some(Gesture::Move { id, start, zoom }) = s.editor.gesture else { return };
            if d.dx.abs() + d.dy.abs() <= 0.0 {
                return;
            }
            let offset = [start[0] + d.dx as f64 / zoom, start[1] + d.dy as f64 / zoom];
            if let Some(session) = &mut s.editor.session {
                session.change(|doc, _| doc.set_offset(id, offset));
            }
        }
        Phase::Up => {
            let Some(Gesture::Move { id, start, .. }) = s.editor.gesture.take() else { return };
            if let Some(session) = &mut s.editor.session {
                if d.cancelled() {
                    session.change(|doc, _| doc.set_offset(id, start));
                }
                session.end_interaction();
            }
            document_changed(s, tx);
        }
    }
}

/// The corner handles of the selected layer (drag one to resize), and no outline: the layer
/// shows as it will be exported. White squares ringed with the accent, so they show on any image.
fn selection(p: &Paint, item: &CanvasItem, accent: Color) -> El {
    let unit = p.unit(item);
    let framed = item.framed_size();
    let (w, h) = (framed[0] * unit, framed[1] * unit);
    let c = p.geometry.center(item, p.zoom);
    let a = item.rotation.to_radians();
    let corners = [
        ("editor-handle-top-left", 0.0, 0.0, Cursor::ResizeNwse),
        ("editor-handle-top-right", 1.0, 0.0, Cursor::ResizeNesw),
        ("editor-handle-bottom-left", 0.0, 1.0, Cursor::ResizeNesw),
        ("editor-handle-bottom-right", 1.0, 1.0, Cursor::ResizeNwse),
    ];
    let handles = corners.map(|(key, x, y, cursor)| {
        // The corner on the canvas (turned with the layer; the tilt is left out).
        let local = [(x - 0.5) * w, (y - 0.5) * h];
        let corner = [c[0] + local[0] * a.cos() - local[1] * a.sin(), c[1] + local[0] * a.sin() + local[1] * a.cos()];
        let id = item.id;
        el().key(key)
            .size(20.0, 20.0)
            .absolute((x * w - 10.0) as f32, (y * h - 10.0) as f32)
            .cursor(cursor)
            .on_drag(move |s: &mut Clicke, d: &mut Drag, tx: &mut Tx| resize_layer(s, id, corner, c, d, tx))
            .child(
                el().size(8.0, 8.0)
                    .absolute(6.0, 6.0)
                    .radius(1.5)
                    .fill(Color::WHITE)
                    .border(1.5, accent)
                    .shadow(0.5, 2.0, gray(0.0, 0.3)),
            )
    });
    let overlay = el().size(w as f32, h as f32).children(handles);
    canvas::transformed(overlay, item, [w, h]).absolute((c[0] - w / 2.0) as f32, (c[1] - h / 2.0) as f32)
}

/// Resizes proportionally, from the layer's center: the scale follows the pointer's distance to
/// the center.
fn resize_layer(s: &mut Clicke, id: u64, corner: [f64; 2], center: [f64; 2], d: &mut Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let Some(session) = &mut s.editor.session else { return };
            let Some(item) = session.doc.item(id) else { return };
            let start_scale = item.scale;
            s.editor.gesture = Some(Gesture::Resize { id, start_scale, corner, center, moved: false });
        }
        Phase::Move => {
            let Some(Gesture::Resize { id, start_scale, corner, center, moved }) = s.editor.gesture else { return };
            if d.dx.abs() + d.dy.abs() < 1.0 && !moved {
                return;
            }
            let Some(session) = &mut s.editor.session else { return };
            if !moved {
                session.begin_interaction();
                s.editor.gesture = Some(Gesture::Resize { id, start_scale, corner, center, moved: true });
            }
            let start = (corner[0] - center[0]).hypot(corner[1] - center[1]);
            if start <= 1.0 {
                return;
            }
            let now = (corner[0] + d.dx as f64 - center[0]).hypot(corner[1] + d.dy as f64 - center[1]);
            let scale = start_scale * now / start;
            session.change(|doc, _| doc.set_scale(id, if d.cancelled() { start_scale } else { scale }));
        }
        Phase::Up => {
            let Some(Gesture::Resize { id, start_scale, moved, .. }) = s.editor.gesture.take() else { return };
            if !moved {
                return;
            }
            if let Some(session) = &mut s.editor.session {
                if d.cancelled() {
                    session.change(|doc, _| doc.set_scale(id, start_scale));
                }
                session.end_interaction();
            }
            document_changed(s, tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_the_canvas_with_a_margin_never_enlarging() {
        assert_eq!(fit_zoom([1000.0, 500.0], [2000.0, 2000.0]), 1.0);
        assert!((fit_zoom([2000.0, 1000.0], [1064.0, 800.0]) - 0.5).abs() < 1e-9);
        assert_eq!(fit_zoom([100.0, 100.0], [50.0, 50.0]), 1.0);
    }
}
