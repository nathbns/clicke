//! Crop mode (`CropSession.swift`, `CropEditorOverlay.swift`, `CropInspector` in
//! `ModeInspectors.swift`): the layer's whole image, straight and without its frame, over the
//! canvas, with the part outside the crop dimmed, a frame with eight handles and the rule of
//! thirds while adjusting. The canvas zooms out so the whole image shows.
//!
//! Drag a handle to resize (⇧ keeps the ratio), inside to move, elsewhere on the image to draw
//! a new frame; double-click, Return or Done applies (one undo step), Esc or Cancel leaves the
//! crop as it was. Editing the frame never changes the document.

use clicke_core::document::crop::{self as geometry, CropHandle};
use clicke_core::document::modes::ModeId;
use clicke_core::document::{CanvasGeometry, CanvasItem, CropSession, LayerCrop};
use rune::{Color, Cursor, Drag, El, Key, KeyEvent, Phase, Tx, el};

use super::inspector::controls::{self as c, Ink, Segment};
use super::inspector::mode_page;
use super::{document_changed, glyphs, has_unexported_changes, modes};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;

/// Smallest frame side, in view points (zoom in to crop smaller).
const MINIMUM_FRAME_SIDE: f64 = 32.0;
/// Hit areas of the handles: corner squares, edge strips.
const CORNER_SIZE: f64 = 24.0;
const EDGE_THICKNESS: f64 = 14.0;

/// What a drag on the crop editor does.
#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    /// Draws a new frame from where the drag started (image pixels).
    Draw { anchor: [f64; 2] },
    Move { start: [f64; 4] },
    /// Resizes from a handle; `ratio`: the frame's width / height when it started (⇧ keeps it).
    Resize { handle: CropHandle, start: [f64; 4], ratio: f64 },
}

// MARK: - Session

/// Starts cropping `item_id` (the selected or front-most layer): the crop it has, at its
/// canvas size's ratio when one is chosen.
pub fn begin(s: &mut Clicke, item_id: Option<u64>, _tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    let Some(item) = item_id.and_then(|id| session.doc.item(id)) else { return };
    let ratio = session.doc.config.canvas_preset().map(|p| (p.aspect_ratio(), p.ratio.to_string()));
    let crop = CropSession::new(item.id, item.image.pixel_size(), item.crop, ratio);
    let id = item.id;
    // Whatever was being edited becomes its own undo step, before the crop's.
    session.commit();
    session.selected = Some(id);
    session.crop = Some(crop);
    s.editor.studio.crop_gesture = None;
}

/// Applies the crop being edited (one undo step) and leaves Crop mode.
pub fn apply(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    if session.crop.is_none() {
        return;
    }
    session.apply_crop();
    s.editor.studio.crop_gesture = None;
    document_changed(s, tx);
}

/// Leaves Crop mode without changing the layer.
pub fn cancel(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    session.crop = None;
    s.editor.studio.crop_gesture = None;
    tx.set_document_edited(has_unexported_changes(s));
}

/// Changes the frame being edited.
fn edit(s: &mut Clicke, tx: &mut Tx, change: impl FnOnce(&mut CropSession)) {
    let Some(crop) = s.editor.session.as_mut().and_then(|session| session.crop.as_mut()) else { return };
    change(crop);
    tx.set_document_edited(has_unexported_changes(s));
}

/// Return applies, Esc cancels, the arrows move the frame (⇧: 10 pixels); ⌫ does nothing (the
/// layer isn't deleted while cropping).
pub fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let m = key.mods;
    if m.cmd || m.alt || m.ctrl {
        return false;
    }
    let step = if m.shift { 10.0 } else { 1.0 };
    match key.key {
        Key::Enter => modes::select(s, ModeId::STYLE, modes::Start::default(), tx),
        Key::Escape => cancel(s, tx),
        Key::Backspace | Key::Delete => {}
        Key::Left => edit(s, tx, |c| c.nudge(-step, 0.0)),
        Key::Right => edit(s, tx, |c| c.nudge(step, 0.0)),
        Key::Up => edit(s, tx, |c| c.nudge(0.0, -step)),
        Key::Down => edit(s, tx, |c| c.nudge(0.0, step)),
        _ => return false,
    }
    true
}

// MARK: - Canvas

/// The zoom and the canvas's top-left in the viewport while cropping: the canvas and the
/// layer's whole image both fit (`revealsCroppedImage`), centered together.
pub fn reveal(geometry: &CanvasGeometry, item: &CanvasItem, viewport: [f64; 2]) -> (f64, [f64; 2]) {
    let [fx, fy, fw, fh] = geometry.uncropped_image_frame(item, 1.0);
    let [cw, ch] = geometry.canvas_size;
    let (x0, y0) = (fx.min(0.0), fy.min(0.0));
    let (x1, y1) = ((fx + fw).max(cw), (fy + fh).max(ch));
    let zoom = super::stage::fit_zoom([x1 - x0, y1 - y0], viewport);
    let origin = [(viewport[0] - (x1 - x0) * zoom) / 2.0 - x0 * zoom, (viewport[1] - (y1 - y0) * zoom) / 2.0 - y0 * zoom];
    (zoom, origin)
}

/// The crop editor over the canvas (in the canvas's coordinates, not clipped to it).
pub fn editor(s: &Clicke, crop: &CropSession, item: &CanvasItem, geometry: &CanvasGeometry, zoom: f64, device_scale: f64) -> El {
    let frame = geometry.uncropped_image_frame(item, zoom);
    let [fx, fy, fw, fh] = frame;
    let pixels_per_point = if fw > 0.0 { crop.image_pixel_size[0] / fw } else { 1.0 };
    let minimum = (MINIMUM_FRAME_SIDE * pixels_per_point).max(4.0);
    let rect = view_rect(crop.pixel_rect, crop.image_pixel_size, [fw, fh]);
    let bitmap = item.image.bitmap_for_display(fw * device_scale, &LayerCrop::FULL);
    let pixels = s.editor.images.pixels(&item.image, bitmap);
    let image = el().size(fw as f32, fh as f32).pixels(&pixels).inert();
    // Dragging anywhere on the image draws a new frame.
    let draw = el()
        .key("crop-draw")
        .absolute(0.0, 0.0)
        .size(fw as f32, fh as f32)
        .cursor(Cursor::Crosshair)
        .on_drag(move |s: &mut Clicke, d: &mut Drag, tx: &mut Tx| draw_frame(s, d, pixels_per_point, minimum, tx));
    let dim = dimming([fw, fh], rect);
    let mover = el()
        .key("crop-move")
        .absolute(rect[0] as f32, rect[1] as f32)
        .size(rect[2].max(1.0) as f32, rect[3].max(1.0) as f32)
        .cursor(if matches!(s.editor.studio.crop_gesture, Some(Gesture::Move { .. })) { Cursor::Grabbing } else { Cursor::Grab })
        .on_drag(move |s: &mut Clicke, d: &mut Drag, tx: &mut Tx| move_frame(s, d, pixels_per_point, tx));
    let handles = CropHandle::ALL.map(|handle| handle_area(handle, rect, pixels_per_point, minimum));
    el().key("crop-editor")
        .absolute(fx as f32, fy as f32)
        .size(fw as f32, fh as f32)
        .role("group")
        .label(tr("Crop Area"))
        .child(image)
        .child(draw)
        .children(dim)
        .child(mover)
        .child(decoration(rect, crop.is_adjusting))
        .children(handles)
}

/// `pixel_rect` (image pixels) in an image drawn `size` points large.
fn view_rect(pixel_rect: [f64; 4], image_pixels: [f64; 2], size: [f64; 2]) -> [f64; 4] {
    if image_pixels[0] <= 0.0 || image_pixels[1] <= 0.0 {
        return [0.0, 0.0, size[0], size[1]];
    }
    let (sx, sy) = (size[0] / image_pixels[0], size[1] / image_pixels[1]);
    [pixel_rect[0] * sx, pixel_rect[1] * sy, pixel_rect[2] * sx, pixel_rect[3] * sy]
}

/// The parts that will be cut away, darkened.
fn dimming(size: [f64; 2], r: [f64; 4]) -> Vec<El> {
    let shade = Color::BLACK.alpha(0.55);
    let (right, bottom) = (r[0] + r[2], r[1] + r[3]);
    [
        [0.0, 0.0, size[0], r[1]],
        [0.0, bottom, size[0], size[1] - bottom],
        [0.0, r[1], r[0], r[3]],
        [right, r[1], size[0] - right, r[3]],
    ]
    .into_iter()
    .filter(|p| p[2] > 0.0 && p[3] > 0.0)
    .map(|p| el().absolute(p[0] as f32, p[1] as f32).size(p[2] as f32, p[3] as f32).fill(shade).inert())
    .collect()
}

/// The frame: a thin outline, corner and edge marks, the thirds grid while adjusting.
fn decoration(r: [f64; 4], grid: bool) -> El {
    let white = Color::WHITE;
    let halo = Color::BLACK.alpha(0.4);
    let mut out = el().absolute(0.0, 0.0).w_full().h_full().inert();
    if grid {
        for third in [1.0, 2.0] {
            let x = r[0] + r[2] * third / 3.0;
            let y = r[1] + r[3] * third / 3.0;
            out = out
                .child(el().absolute((x - 0.375) as f32, r[1] as f32).size(0.75, r[3] as f32).fill(white.alpha(0.6)))
                .child(el().absolute(r[0] as f32, (y - 0.375) as f32).size(r[2] as f32, 0.75).fill(white.alpha(0.6)));
        }
    }
    out = out.child(el().absolute(r[0] as f32, r[1] as f32).size(r[2] as f32, r[3] as f32).border(1.0, white.alpha(0.95)));
    // The marks are centered on the outline's outer edge.
    let arm = 16f64.min(r[2] / 3.0).min(r[3] / 3.0);
    let o = [r[0] - 1.5, r[1] - 1.5, r[2] + 3.0, r[3] + 3.0];
    let bar = |x: f64, y: f64, w: f64, h: f64| el().absolute(x as f32, y as f32).size(w as f32, h as f32).fill(white).shadow(0.0, 3.0, halo);
    for handle in CropHandle::ALL {
        let [ux, uy] = handle.unit_position();
        let (px, py) = (o[0] + o[2] * ux, o[1] + o[3] * uy);
        let (h, v) = (handle.horizontal() as f64, handle.vertical() as f64);
        if handle.is_corner() {
            // Two arms meeting at the corner, 3 points thick, pointing inward.
            let x = if h < 0.0 { px - 1.5 } else { px - arm };
            let y = if v < 0.0 { py - 1.5 } else { py - arm };
            out = out.child(bar(x, py - 1.5, arm + 1.5, 3.0)).child(bar(px - 1.5, y, 3.0, arm + 1.5));
        } else if h != 0.0 {
            out = out.child(bar(px - 1.5, py - arm / 2.0, 3.0, arm));
        } else {
            out = out.child(bar(px - arm / 2.0, py - 1.5, arm, 3.0));
        }
    }
    out
}

/// A handle's hit area: a square on corners, a strip along the edge between them.
fn handle_area(handle: CropHandle, r: [f64; 4], pixels_per_point: f64, minimum: f64) -> El {
    let [ux, uy] = handle.unit_position();
    let (cx, cy) = (r[0] + r[2] * ux, r[1] + r[3] * uy);
    let (w, h) = if handle.is_corner() {
        (CORNER_SIZE, CORNER_SIZE)
    } else if handle.horizontal() != 0 {
        (EDGE_THICKNESS, (r[3] - CORNER_SIZE).max(0.0))
    } else {
        ((r[2] - CORNER_SIZE).max(0.0), EDGE_THICKNESS)
    };
    let cursor = match (handle.horizontal(), handle.vertical()) {
        (0, _) => Cursor::ResizeNs,
        (_, 0) => Cursor::ResizeEw,
        (h, v) if h == v => Cursor::ResizeNwse,
        _ => Cursor::ResizeNesw,
    };
    el().key(format!("crop-handle-{handle:?}").to_lowercase())
        .absolute((cx - w / 2.0) as f32, (cy - h / 2.0) as f32)
        .size(w as f32, h as f32)
        .cursor(cursor)
        .on_drag(move |s: &mut Clicke, d: &mut Drag, tx: &mut Tx| resize_frame(s, handle, d, pixels_per_point, minimum, tx))
}

fn crop_mut(s: &mut Clicke) -> Option<&mut CropSession> { s.editor.session.as_mut().and_then(|session| session.crop.as_mut()) }

/// Ends a gesture: the grid hides; a cancelled one (Esc) puts the frame back.
fn end_gesture(s: &mut Clicke, restore: Option<[f64; 4]>, tx: &mut Tx) {
    s.editor.studio.crop_gesture = None;
    if let Some(crop) = crop_mut(s) {
        crop.is_adjusting = false;
        if let Some(rect) = restore {
            crop.pixel_rect = rect;
        }
    }
    tx.set_document_edited(has_unexported_changes(s));
}

fn draw_frame(s: &mut Clicke, d: &mut Drag, pixels_per_point: f64, minimum: f64, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let anchor = [d.start_x as f64 * pixels_per_point, d.start_y as f64 * pixels_per_point];
            s.editor.studio.crop_gesture = Some(Gesture::Draw { anchor });
        }
        Phase::Move => {
            let Some(Gesture::Draw { anchor }) = s.editor.studio.crop_gesture else { return };
            let Some(crop) = crop_mut(s) else { return };
            let point = [d.x as f64 * pixels_per_point, d.y as f64 * pixels_per_point];
            let rect = geometry::rect_from(anchor, point, crop.bounds(), crop.aspect_ratio());
            // A click (or a tiny drag) keeps the current frame.
            if rect[2] < minimum || rect[3] < minimum {
                return;
            }
            crop.is_adjusting = true;
            crop.pixel_rect = rect;
        }
        Phase::Up => end_gesture(s, None, tx),
    }
}

fn move_frame(s: &mut Clicke, d: &mut Drag, pixels_per_point: f64, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let Some(crop) = crop_mut(s) else { return };
            let start = crop.pixel_rect;
            s.editor.studio.crop_gesture = Some(Gesture::Move { start });
            // A double-click applies.
            if d.clicks >= 2 {
                s.editor.studio.crop_gesture = None;
                modes::select(s, ModeId::STYLE, modes::Start::default(), tx);
            }
        }
        Phase::Move => {
            let Some(Gesture::Move { start }) = s.editor.studio.crop_gesture else { return };
            if d.dx.abs() + d.dy.abs() < 1.0 {
                return;
            }
            let Some(crop) = crop_mut(s) else { return };
            crop.is_adjusting = true;
            crop.pixel_rect = geometry::move_rect(start, [d.dx as f64 * pixels_per_point, d.dy as f64 * pixels_per_point], crop.bounds());
        }
        Phase::Up => {
            let restore = match s.editor.studio.crop_gesture {
                Some(Gesture::Move { start }) if d.cancelled() => Some(start),
                _ => None,
            };
            end_gesture(s, restore, tx);
        }
    }
}

fn resize_frame(s: &mut Clicke, handle: CropHandle, d: &mut Drag, pixels_per_point: f64, minimum: f64, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let Some(crop) = crop_mut(s) else { return };
            let start = crop.pixel_rect;
            let ratio = if start[3] > 0.0 { start[2] / start[3] } else { 1.0 };
            crop.is_adjusting = true;
            s.editor.studio.crop_gesture = Some(Gesture::Resize { handle, start, ratio });
        }
        Phase::Move => {
            let Some(Gesture::Resize { handle, start, ratio }) = s.editor.studio.crop_gesture else { return };
            // ⇧ keeps the ratio the frame had when the drag started.
            let keeps_ratio = tx.mods().shift;
            let Some(crop) = crop_mut(s) else { return };
            let aspect = crop.aspect_ratio().or(keeps_ratio.then_some(ratio));
            let delta = [d.dx as f64 * pixels_per_point, d.dy as f64 * pixels_per_point];
            crop.pixel_rect = geometry::resize(start, handle, delta, crop.bounds(), aspect, minimum);
        }
        Phase::Up => {
            let restore = match s.editor.studio.crop_gesture {
                Some(Gesture::Resize { start, .. }) if d.cancelled() => Some(start),
                _ => None,
            };
            end_gesture(s, restore, tx);
        }
    }
}

// MARK: - Inspector

/// Crop mode's inspector: the aspect ratio as chips, the orientation and the size, Reset Crop,
/// then Cancel and Done.
pub fn inspector(s: &Clicke, ink: &Ink) -> El {
    let Some(crop) = s.editor.session.as_ref().and_then(|session| session.crop.as_ref()) else { return el() };
    let current_ratio = if crop.pixel_rect[3] > 0.0 { crop.pixel_rect[2] / crop.pixel_rect[3] } else { 1.0 };
    let chips = crop
        .available_aspects()
        .into_iter()
        .map(|aspect| {
            let selected = crop.aspect() == aspect;
            // The chosen ratio (and Free) draws the frame itself.
            let ratio = if selected { current_ratio } else { aspect.ratio(crop.image_pixel_size, crop.canvas_ratio).unwrap_or(current_ratio) };
            let glyph = c::aspect_glyph(ratio, [15.0, 12.0], c::chip_fg(ink, selected), false);
            c::chip(ink, format!("crop-aspect-{aspect:?}").to_lowercase(), crop.title(aspect, tr), Some(glyph), selected, None, move |s, tx| {
                edit(s, tx, |c| c.set_aspect(aspect))
            })
        })
        .collect();
    let aspects = c::section(ink, "crop-aspects", Some(c::header(ink, "Aspect Ratio", None)), vec![c::flow("crop-aspect-chips", chips)], None);
    let portrait = crop.pixel_rect[3] > crop.pixel_rect[2];
    let can_swap = crop.aspect().can_swap_orientation();
    let orientation = c::segmented(
        ink,
        "crop-orientation",
        "Orientation",
        vec![Segment::glyph(&glyphs::RECTANGLE, tr("Landscape")), Segment::glyph(&glyphs::RECTANGLE_PORTRAIT, tr("Portrait"))],
        Some(usize::from(portrait)),
        false,
        c::CHIP_HEIGHT,
        can_swap,
        move |s, index, tx| {
            if (index == 1) != portrait {
                edit(s, tx, CropSession::swap_orientation);
            }
        },
    );
    let size = rune::text(crop.pixel_size_description()).font(c::MONO).color(ink.label).nowrap();
    let frame = c::section(
        ink,
        "crop-frame",
        Some(c::header(ink, "Frame", None)),
        vec![
            c::labeled(ink, "crop-orientation-row", "Orientation", orientation).help(tr("Switch between landscape and portrait")),
            c::labeled(ink, "crop-size", "Size", size),
        ],
        Some(tr("Drag the handles on the image, or use the arrow keys to move the frame (⇧ for 10 pixels).")),
    );
    let whole = crop.pixel_rect == crop.bounds();
    let reset = c::section(
        ink,
        "crop-reset",
        None,
        vec![c::button(ink, "crop-reset-button", "Reset Crop", Some(&glyphs::COUNTERCLOCKWISE), !whole, Some("Show the whole image again"), |s, tx| {
            edit(s, tx, CropSession::reset)
        })
        .w_full()],
        None,
    );
    let cancel_button = c::button(ink, "crop-cancel", "Cancel", None, true, Some("Leave the crop as it was (Esc)"), cancel);
    let done = c::prominent(ink, "crop-done", "Done", true, Some("Apply the crop (Return)"), |s, tx| modes::toggle(s, ModeId::CROP, tx));
    mode_page(ink, "crop", vec![aspects, frame, reset], Some(cancel_button), done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_rects_scale_with_the_drawn_image() {
        assert_eq!(view_rect([100.0, 50.0, 200.0, 100.0], [400.0, 200.0], [200.0, 100.0]), [50.0, 25.0, 100.0, 50.0]);
        assert_eq!(view_rect([1.0, 1.0, 1.0, 1.0], [0.0, 0.0], [20.0, 10.0]), [0.0, 0.0, 20.0, 10.0]);
    }

    #[test]
    fn dimming_leaves_the_frame_clear() {
        assert_eq!(dimming([100.0, 100.0], [0.0, 0.0, 100.0, 100.0]).len(), 0);
        assert_eq!(dimming([100.0, 100.0], [10.0, 10.0, 50.0, 50.0]).len(), 4);
    }
}
