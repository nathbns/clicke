//! Redact, a mode of the Studio (`RedactionModeSession.swift`): the selected layer's visible
//! pixels with the areas to hide, fitted in the main area (zoom and scroll to mark small text),
//! and the redaction options in the inspector. Nothing is hidden until the mode finishes: the
//! marked areas are then baked into the layer's pixels off the UI thread, as one undo step.
//!
//! The editing model is `clicke_core::redact::model` (`RedactionEditorModel.swift`); this module
//! runs what's around it: the working copy and the live preview, "Find Sensitive Information"
//! (the privacy detectors, on this Mac), the final render, and redaction reviews (a tool's
//! proposals, marked when Redact starts).
//!
//! - [`canvas`]: `RedactionCanvasView.swift`;
//! - [`inspector`]: `RedactionInspectorView.swift`.
//!
//! Not ported yet: the marked areas as VoiceOver elements on the canvas (the inspector's list
//! selects and removes them), and labels written in solid areas (no caller sets one).

mod canvas;
pub(crate) mod glyphs;
mod inspector;
mod scenes;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use clicke_core::cancel::Cancel;
use clicke_core::document::modes::{ModeId, catalog};
use clicke_core::document::{LayerCrop, LayerImage};
use clicke_core::image::Bitmap;
use clicke_core::redact::effects::{self, PREVIEW_MAX_DIMENSION, PatchKey, PreviewPatch, WorkingCopy};
use clicke_core::redact::model::{DRAFT_ID, DetectedArea, RedactionEditor, RedactionStatus};
use clicke_core::redact::viewport::{CanvasLayout, Viewport};
use clicke_core::redact::{DetectionError, RedactionProposal, SensitiveContentScanOptions};
use rune::{Key, KeyEvent, Pixels, Tx};

use crate::app::Clicke;
use crate::editor::canvas::pixels_of;
use crate::editor::modes::{self, ModeRun, ModeSpec, Start};
use crate::editor::worker_handle;
use crate::i18n::tr;

pub use scenes::SCENES;

/// Redact, registered in the editor's [`modes::SESSION_MODES`].
pub static MODE: ModeSpec = ModeSpec {
    item: catalog::REDACT,
    start,
    canvas: canvas::view,
    inspector: inspector::view,
    toolbar: None,
    has_changes,
    finish,
    undo: Some(undo),
    redo: Some(redo),
    handle_key: Some(handle_key),
};

// MARK: - State

/// Redact's state (`s.redact`).
#[derive(Default)]
pub struct Redact {
    /// The session while Redact runs on a layer.
    pub session: Option<Session>,
    /// A review waiting for Redact to start on its layer.
    pending_review: Option<Review>,
    next_session: u64,
}

/// Areas a tool proposed on a layer, marked when Redact starts on it.
struct Review {
    item_id: u64,
    proposals: Vec<RedactionProposal>,
    pixel_size: Option<[f64; 2]>,
}

/// One run of Redact on a layer.
pub struct Session {
    /// Results of background work for an older session are dropped.
    id: u64,
    run: ModeRun,
    pub editor: RedactionEditor,
    /// The layer's visible pixels, at full resolution.
    image: Bitmap,
    /// Displayed when zoomed in further than the working copy can show (or until it's ready).
    full: Pixels,
    /// The downscaled copy that is displayed and previewed, once ready.
    copy: Option<Arc<WorkingCopy>>,
    display: Option<Pixels>,
    /// The rendered preview of each region's effect.
    patches: HashMap<u64, Patch>,
    preview_busy: bool,
    preview_stale: bool,
    pub viewport: Viewport,
    /// The canvas's size, as last laid out (for the zoom and scroll commands).
    container: Cell<[f64; 2]>,
    /// What the pointer is over on the canvas.
    hover: Option<clicke_core::redact::model::HitTarget>,
    detection: Option<Cancel>,
    /// Leaving was asked while a search ran: Redact finishes once it ends.
    finish_after_detection: bool,
    /// The kinds whose findings are listed one by one in the inspector.
    expanded: Vec<clicke_core::redact::RedactionKind>,
    /// Bumped each time a status shows: only the latest one is hidden after a while.
    status_generation: u64,
}

struct Patch {
    preview: PreviewPatch,
    pixels: Pixels,
}

impl Session {
    /// The canvas's layout in its last known size.
    fn layout(&self) -> CanvasLayout {
        self.viewport.layout(self.editor.pixel_size(), self.editor.pixels_per_point(), self.container.get())
    }
}

/// The session while Redact runs.
fn session_mut(s: &mut Clicke) -> Option<&mut Session> { s.redact.session.as_mut() }

// MARK: - Mode

fn start(s: &mut Clicke, run: &ModeRun, tx: &mut Tx) -> bool {
    let review = s.redact.pending_review.take().filter(|r| r.item_id == run.item_id);
    let image = run.image();
    let pixel_size = [image.width as f64, image.height as f64];
    let (proposals, proposals_size) = review.map_or((Vec::new(), None), |r| (r.proposals, r.pixel_size));
    let editor = RedactionEditor::new(pixel_size, image.scale, &proposals, proposals_size);
    s.redact.next_session += 1;
    let id = s.redact.next_session;
    let full = pixels_of(&image);
    s.redact.session = Some(Session {
        id,
        run: run.clone(),
        editor,
        image: image.clone(),
        full,
        copy: None,
        display: None,
        patches: HashMap::new(),
        preview_busy: false,
        preview_stale: false,
        viewport: Viewport::default(),
        container: Cell::new([800.0, 600.0]),
        hover: None,
        detection: None,
        finish_after_detection: false,
        expanded: Vec::new(),
        status_generation: 0,
    });
    // The working copy is made off the UI thread: large images take a moment to scale down.
    let work = move || Arc::new(WorkingCopy::new(&image, PREVIEW_MAX_DIMENSION, image.scale));
    match worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-redact-prepare", move || {
                let copy = work();
                handle.update(move |s, tx| prepared(s, id, copy, tx));
            });
        }
        None => prepared(s, id, work(), tx),
    }
    changed(s, tx);
    true
}

/// The working copy is ready: editing starts, and the proposed areas are marked.
fn prepared(s: &mut Clicke, id: u64, copy: Arc<WorkingCopy>, tx: &mut Tx) {
    let Some(session) = session_mut(s).filter(|x| x.id == id) else { return };
    session.display = Some(if copy.scale < 1.0 { pixels_of(&copy.image) } else { session.full.clone() });
    session.copy = Some(copy);
    session.editor.ready();
    status_shown(s, tx);
    changed(s, tx);
}

fn has_changes(s: &Clicke) -> bool { s.redact.session.as_ref().is_some_and(|x| x.editor.has_unapplied_changes()) }

/// Leaving Redact: waits for a search in progress (so nothing it finds is left out), then
/// renders the marked areas into the pixels off the UI thread and puts them in the layer,
/// unless `discarding` or nothing is marked. If that fails, the layer stays as it was and the
/// user is told.
fn finish(s: &mut Clicke, discarding: bool, tx: &mut Tx) {
    let Some(session) = session_mut(s) else {
        if !discarding {
            modes::finished(s, tx);
        }
        return;
    };
    if discarding {
        if let Some(cancel) = session.detection.take() {
            cancel.cancel();
        }
        s.redact.session = None;
        return;
    }
    if session.editor.is_detecting() {
        session.finish_after_detection = true;
        return;
    }
    // Leaving before the image was ready still hides the proposed areas.
    session.editor.ready();
    session.editor.begin_applying();
    let regions = session.editor.regions().to_vec();
    if regions.is_empty() {
        s.redact.session = None;
        modes::finished(s, tx);
        return;
    }
    let (id, image, ppp) = (session.id, session.image.clone(), session.editor.pixels_per_point());
    let work = move || effects::redact(&image, &regions, ppp);
    match worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-redact-apply", move || {
                let result = work();
                handle.update(move |s, tx| applied(s, id, result, tx));
            });
        }
        None => applied(s, id, work(), tx),
    }
}

/// The marked areas are baked into `result`: it replaces the layer's pixels (one undo step).
fn applied(s: &mut Clicke, id: u64, result: Option<Bitmap>, tx: &mut Tx) {
    // Closed or discarded meanwhile: nothing lands.
    let Some(session) = s.redact.session.take_if(|x| x.id == id) else { return };
    let landed = result.is_some_and(|image| modes::land_layer_pixels(s, &session.run, image, tx));
    if !landed {
        crate::tools::show_message(s, tr("The redaction couldn’t be applied."), "exclamationmark.triangle.fill", true, tx);
    }
    modes::finished(s, tx);
}

fn undo(s: &mut Clicke, tx: &mut Tx) -> bool { history_step(s, tx, true) }

fn redo(s: &mut Clicke, tx: &mut Tx) -> bool { history_step(s, tx, false) }

fn history_step(s: &mut Clicke, tx: &mut Tx, back: bool) -> bool {
    let Some(session) = session_mut(s) else { return false };
    let editor = &mut session.editor;
    if editor.is_applying() || !(if back { editor.can_undo() } else { editor.can_redo() }) {
        return false;
    }
    if back { editor.undo() } else { editor.redo() }
    changed(s, tx);
    true
}

/// Delete removes the selected area, Esc deselects (with nothing selected it leaves Redact),
/// the arrows move the selected area by a point (⇧: ten), ⌘+, ⌘−, ⌘0 and ⌘9 zoom. The layer
/// underneath is never deleted nor moved meanwhile.
fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(session) = s.redact.session.as_ref() else { return false };
    let m = key.mods;
    if let Key::Command(c) = key.key {
        let command = match c {
            _ if !m.cmd || m.alt || m.ctrl => return false,
            '+' | '=' => Zoom::In,
            '-' => Zoom::Out,
            '0' if !m.shift => Zoom::ActualSize,
            '9' if !m.shift => Zoom::Fit,
            _ => return false,
        };
        zoom(s, tx, command);
        return true;
    }
    if m.cmd || m.alt || m.ctrl {
        return false;
    }
    let editor = &session.editor;
    let deselects = editor.selected_id().is_some() && editor.interaction_kind().is_none();
    let step = if m.shift { 10.0 } else { 1.0 } * editor.pixels_per_point();
    match key.key {
        Key::Backspace | Key::Delete => edit(s, tx, |e| e.delete_selection()),
        Key::Escape if deselects => edit(s, tx, |e| e.select(None)),
        Key::Escape => modes::select(s, ModeId::STYLE, Start::default(), tx),
        Key::Left => edit(s, tx, |e| e.nudge_selection(-step, 0.0)),
        Key::Right => edit(s, tx, |e| e.nudge_selection(step, 0.0)),
        Key::Up => edit(s, tx, |e| e.nudge_selection(0.0, -step)),
        Key::Down => edit(s, tx, |e| e.nudge_selection(0.0, step)),
        _ => return false,
    }
    true
}

// MARK: - Editing

/// Changes the model, then updates the preview and the window's edited dot.
fn edit(s: &mut Clicke, tx: &mut Tx, change: impl FnOnce(&mut RedactionEditor)) {
    let Some(session) = session_mut(s) else { return };
    change(&mut session.editor);
    changed(s, tx);
}

fn changed(s: &mut Clicke, tx: &mut Tx) {
    set_needs_preview(s);
    tx.set_document_edited(crate::editor::has_unexported_changes(s));
}

/// The zoom commands (the zoom control, View's shortcuts).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zoom {
    In,
    Out,
    Fit,
    ActualSize,
    To(f64),
}

fn zoom(s: &mut Clicke, _tx: &mut Tx, zoom: Zoom) {
    let Some(session) = session_mut(s) else { return };
    let layout = session.layout();
    let (pixels, ppp) = (session.editor.pixel_size(), session.editor.pixels_per_point());
    let viewport = &mut session.viewport;
    match zoom {
        Zoom::In => viewport.step(true, &layout, pixels, ppp),
        Zoom::Out => viewport.step(false, &layout, pixels, ppp),
        Zoom::Fit => viewport.zoom_to_fit(),
        Zoom::ActualSize => viewport.set_zoom(1.0, None, &layout, pixels, ppp),
        Zoom::To(value) => viewport.set_zoom(value, None, &layout, pixels, ppp),
    }
}

/// Selects a region from a list, scrolling it into view when zoomed in.
fn select_region(s: &mut Clicke, id: u64, tx: &mut Tx) {
    edit(s, tx, |e| e.select(Some(id)));
    let Some(session) = session_mut(s) else { return };
    let layout = session.layout();
    if let Some(rect) = session.editor.region(id).map(|r| r.rect) {
        session.viewport.reveal(&layout, &rect);
    }
}

// MARK: - Find Sensitive Information

/// Recognizes the text on this Mac and runs every detector (the free patterns, and Smart
/// Redaction's as Settings set them up); what it finds is listed and hidden.
fn find_sensitive_information(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = session_mut(s) else { return };
    if !session.editor.begin_detection() {
        return;
    }
    let cancel = Cancel::new();
    session.detection = Some(cancel.clone());
    let (id, image) = (session.id, session.image.clone());
    tx.announce(tr("Finding sensitive information"), rune::LiveRegion::Polite);
    let work = move || crate::privacy::scan(&image, SensitiveContentScanOptions::FULL, &cancel);
    match worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-redact-find", move || {
                let result = work();
                handle.update(move |s, tx| detected(s, id, result, tx));
            });
        }
        None => detected(s, id, work(), tx),
    }
}

fn detected(s: &mut Clicke, id: u64, result: Result<clicke_core::privacy::PrivacyReport, DetectionError>, tx: &mut Tx) {
    let Some(session) = session_mut(s).filter(|x| x.id == id) else { return };
    session.detection = None;
    match result {
        Ok(report) => session.editor.finish_detection(Some(report.proposals.iter().map(DetectedArea::from).collect())),
        Err(DetectionError::Cancelled) => session.editor.cancel_detection(),
        Err(error) => {
            // The error, never the text read.
            eprintln!("clické: text recognition failed: {error}");
            session.editor.finish_detection(None);
        }
    }
    let finishing = std::mem::take(&mut session.finish_after_detection);
    status_shown(s, tx);
    changed(s, tx);
    if finishing {
        finish(s, false, tx);
    }
}

/// How long a status shows (`RedactionEditorModel.statusDuration`).
const STATUS_DURATION: Duration = Duration::from_secs(8);

/// The model just set a status (or none): VoiceOver reads it, and it goes away after a few
/// seconds (with VoiceOver, at the next change, so it can be reached).
fn status_shown(s: &mut Clicke, tx: &mut Tx) {
    let handle = worker_handle(s).cloned();
    let Some(session) = session_mut(s) else { return };
    session.status_generation += 1;
    let Some(status) = session.editor.status() else { return };
    tx.announce(status_message(status), rune::LiveRegion::Polite);
    let (Some(handle), id, generation) = (handle, session.id, session.status_generation) else { return };
    if clicke_mac::notch::voice_over_enabled() {
        return;
    }
    let _ = rune::task::spawn_after("clicke-redact-status", STATUS_DURATION, move || {
        handle.update(move |s, _| {
            if let Some(session) = session_mut(s).filter(|x| x.id == id && x.status_generation == generation) {
                session.editor.show(None);
            }
        });
    });
}

/// What a status says.
fn status_message(status: RedactionStatus) -> String {
    let (key, count) = status.message_key();
    match count {
        Some(n) => inflect(key, n),
        None => tr(key),
    }
}

/// A string with Foundation's `^[%lld item](inflect: true)` markup, with `count`: the words in
/// the markup agree with it ("3 items", French "2 éléments" but "1 élément").
fn inflect(key: &str, count: usize) -> String {
    const END: &str = "](inflect: true)";
    let formatted = crate::i18n::trf(key, &[&count]);
    let (Some(start), Some(end)) = (formatted.find("^["), formatted.find(END)) else { return formatted };
    if start > end {
        return formatted;
    }
    let plural = if crate::i18n::is_french() { count >= 2 } else { count != 1 };
    let inner = &formatted[start + 2..end];
    let agreed = if plural {
        inner.split(' ').map(|w| if w.is_empty() || w.starts_with(|c: char| c.is_ascii_digit()) || w.ends_with('s') { w.to_string() } else { format!("{w}s") }).collect::<Vec<_>>().join(" ")
    } else {
        inner.to_string()
    };
    format!("{}{agreed}{}", &formatted[..start], &formatted[end + END.len()..])
}

// MARK: - Preview

/// Re-renders the preview patches that changed. Renders run one at a time; changes made
/// meanwhile are picked up by the next one.
fn set_needs_preview(s: &mut Clicke) {
    let Some(session) = session_mut(s) else { return };
    session.preview_stale = true;
    if !session.preview_busy && session.copy.is_some() {
        render_previews(s);
    }
}

fn render_previews(s: &mut Clicke) {
    let Some(session) = session_mut(s) else { return };
    let Some(copy) = session.copy.clone() else { return };
    session.preview_stale = false;
    let regions = session.editor.preview_regions();
    session.patches.retain(|id, _| regions.iter().any(|r| r.id == *id));
    let requests: Vec<(u64, PatchKey)> = regions
        .iter()
        .filter_map(|r| PatchKey::of(r, &copy).map(|key| (r.id, key)))
        .filter(|(id, key)| session.patches.get(id).is_none_or(|p| p.preview.key != *key))
        .collect();
    if requests.is_empty() {
        return;
    }
    session.preview_busy = true;
    let id = session.id;
    let work = move || effects::render_preview_patches(&requests, &copy);
    match worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-redact-preview", move || {
                let rendered = work();
                handle.update(move |s, _| previews_rendered(s, id, rendered));
            });
        }
        None => previews_rendered(s, id, work()),
    }
}

fn previews_rendered(s: &mut Clicke, id: u64, rendered: Vec<PreviewPatch>) {
    let Some(session) = session_mut(s).filter(|x| x.id == id) else { return };
    session.preview_busy = false;
    for patch in rendered {
        let pixels = pixels_of(&patch.image);
        session.patches.insert(patch.id, Patch { preview: patch, pixels });
    }
    if session.preview_stale {
        render_previews(s);
    }
}

/// A drawn area was committed as region `id`: it keeps the draft's preview, so it doesn't
/// flicker.
fn adopt_draft_patch(session: &mut Session, id: u64) {
    if let Some(mut patch) = session.patches.remove(&DRAFT_ID) {
        patch.preview.id = id;
        session.patches.insert(id, patch);
    }
}

// MARK: - Reviews

/// A tool run on layer `item_id` (`source` shown through `crop` when it started) found areas
/// to hide, in pixels of `pixel_size` (the pixels the tool read; `None`: the layer's visible
/// pixels): Redact starts on that layer with them marked (the mode in progress finishes
/// first). Nothing is hidden until the user leaves Redact. Dropped, with a message, when the
/// layer was deleted or its pixels changed meanwhile.
#[allow(dead_code)] // For the tools that hand back a redaction review (none is ported yet).
pub fn review(s: &mut Clicke, item_id: u64, source: &Arc<LayerImage>, crop: LayerCrop, proposals: Vec<RedactionProposal>, pixel_size: Option<[f64; 2]>, tx: &mut Tx) {
    let item = s.editor.session.as_ref().and_then(|x| x.doc.item(item_id));
    let Some(item) = item else {
        crate::tools::show_message(s, tr("The Layer Was Deleted While the Tool Was Running"), "exclamationmark.triangle.fill", true, tx);
        return;
    };
    if !Arc::ptr_eq(&item.image, source) || item.crop != crop {
        crate::tools::show_message(s, tr("The Layer Changed While the Tool Was Running"), "exclamationmark.triangle.fill", true, tx);
        return;
    }
    s.redact.pending_review = Some(Review { item_id, proposals, pixel_size });
    modes::select(s, ModeId::REDACT, Start { item_id: Some(item_id), restarts: true }, tx);
}
