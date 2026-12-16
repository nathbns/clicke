//! The editor's modes (`ScreenshotEditorViewModel+Modes.swift`, the `EditorModeSession`
//! protocol of `Studio.swift`): Style (the default), Crop and Select Text (views over the
//! composed canvas, here), and the registration point of the modes that run a session on a layer
//! with their own canvas and inspector (Redact, Annotate…: [`SESSION_MODES`]).
//!
//! Entering or leaving Crop and Select Text never adds an undo step nor counts as an edit; only
//! applying a crop changes the document. A session's work is applied when it finishes (another
//! mode, Copy, Save, another layer, closing), as one undo step: "Applying…" shows meanwhile, and
//! requests wait for it ([`ModeTransitions`]).

use std::sync::Arc;

use clicke_core::document::modes::{ModeId, ModeItem, ModeTransitions, Step, catalog};
use clicke_core::document::{LayerCrop, LayerImage};
use clicke_core::image::Bitmap;
use rune::{Cx, El, KeyEvent, Tx};

use super::{crop, document_changed, live_text, prune_images};
use crate::app::Clicke;

/// A mode that runs a session on a layer (`EditorModeSession`). Its state lives in its own
/// module; these functions show and drive it. Register it in [`SESSION_MODES`].
pub struct ModeSpec {
    /// Its place in the picker, its symbol, title and help.
    pub item: ModeItem,
    /// Starts a session on `run`'s layer (the layer's bitmap and crop as they are now). `false`:
    /// it can't, and the editor stays in Style.
    pub start: fn(&mut Clicke, &ModeRun, &mut Tx) -> bool,
    /// The main area while the mode runs, `size` points large (the mode brings its own zoom and
    /// scrolling).
    pub canvas: fn(&Clicke, &mut Cx<Clicke>, [f32; 2]) -> El,
    /// The inspector's content: every option of the mode on one page, its Done button included.
    pub inspector: fn(&Clicke, &mut Cx<Clicke>) -> El,
    /// Extra toolbar items, before Copy and Share (`None`: none).
    pub toolbar: Option<fn(&Clicke, &mut Cx<Clicke>) -> El>,
    /// Whether leaving now would change the layer.
    pub has_changes: fn(&Clicke) -> bool,
    /// Leaving the mode: put the work in the layer with [`land_layer_pixels`] unless `discarding`,
    /// then call [`finished`] (later, if rendering takes time). Called once per run.
    pub finish: fn(&mut Clicke, bool, &mut Tx),
    /// Undo and Redo while the mode is current (⌘Z comes here first): `true` when it took them.
    pub undo: Option<fn(&mut Clicke, &mut Tx) -> bool>,
    pub redo: Option<fn(&mut Clicke, &mut Tx) -> bool>,
    /// Keys while the mode is current, before the editor's: `true` when it took the key.
    pub handle_key: Option<fn(&mut Clicke, &KeyEvent, &mut Tx) -> bool>,
}

/// The modes that run a session on a layer, besides Style, Crop and Select Text. Later waves
/// add theirs here (one line each: `&redact::MODE`).
pub static SESSION_MODES: &[&ModeSpec] = &[&crate::redact::MODE, &crate::annotate::MODE];

/// A mode running on a layer, with the pixels it started from (`EditorModeRun`).
#[derive(Clone)]
#[allow(dead_code)] // Read by the session modes of later waves (Redact, Annotate).
pub struct ModeRun {
    pub id: ModeId,
    pub item_id: u64,
    /// The layer's bitmap and crop when the mode started: what the mode applies replaces them.
    pub source: Arc<LayerImage>,
    pub crop: LayerCrop,
}

#[allow(dead_code)] // For the session modes of later waves.
impl ModeRun {
    /// The pixels the mode works on: the visible part of the layer's bitmap.
    pub fn image(&self) -> Bitmap { self.source.cropped(&self.crop) }
}

/// Where a requested mode starts (`EditorModeStart`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// The layer; `None` for the selected (or front-most) one.
    pub item_id: Option<u64>,
    /// Starts the mode over even on the same layer.
    pub restarts: bool,
}

/// Work waiting for a mode change to complete (an export after the mode applied its work…).
type Waiting = Box<dyn FnOnce(&mut Clicke, &mut Tx)>;

/// The modes' state (`s.editor.studio.modes`).
#[derive(Default)]
pub struct Modes {
    transitions: ModeTransitions,
    pending_start: Start,
    after_change: Vec<Waiting>,
    /// The session mode running on a layer, if any.
    pub run: Option<ModeRun>,
}

/// The registered mode with this id.
pub fn spec(id: ModeId) -> Option<&'static ModeSpec> { SESSION_MODES.iter().copied().find(|m| m.item.id == id) }

// MARK: - Current mode

/// The mode the editor is in.
pub fn current(s: &Clicke) -> ModeId {
    if let Some(run) = &s.editor.studio.modes.run {
        return run.id;
    }
    if s.editor.session.as_ref().is_some_and(|session| session.crop.is_some()) {
        return ModeId::CROP;
    }
    if s.editor.studio.text.is_some() {
        return ModeId::TEXT;
    }
    ModeId::STYLE
}

/// The mode the picker shows: the one being entered while the current one finishes.
pub fn displayed(s: &Clicke) -> ModeId { s.editor.studio.modes.transitions.displayed(current(s)) }

/// The current mode is applying its work: commands wait.
pub fn is_finishing(s: &Clicke) -> bool { s.editor.studio.modes.transitions.is_finishing() }

/// The layer the current mode works on.
pub fn current_item_id(s: &Clicke) -> Option<u64> {
    let studio = &s.editor.studio;
    studio
        .modes
        .run
        .as_ref()
        .map(|r| r.item_id)
        .or_else(|| s.editor.session.as_ref().and_then(|session| session.crop.as_ref()).map(|c| c.item_id))
        .or_else(|| studio.text.as_ref().map(|t| t.item_id))
}

/// The running mode's extra toolbar items, if it has some.
pub fn running_toolbar(s: &Clicke, cx: &mut Cx<Clicke>) -> Option<El> {
    let run = s.editor.studio.modes.run.as_ref()?;
    let toolbar = spec(run.id)?.toolbar?;
    Some(toolbar(s, cx))
}

/// Whether the running mode keeps an undo history of its own (Undo and Redo stay enabled).
pub fn running_handles_history(s: &Clicke) -> bool {
    s.editor.studio.modes.run.as_ref().and_then(|r| spec(r.id)).is_some_and(|spec| spec.undo.is_some())
}

/// Every mode, in picker order.
pub fn items() -> Vec<ModeItem> {
    let added: Vec<ModeItem> = SESSION_MODES.iter().map(|m| m.item).collect();
    catalog::items(&[catalog::STYLE, catalog::CROP, catalog::TEXT], &added)
}

/// Whether `mode` can start now (there's a layer).
pub fn can_enter(s: &Clicke, mode: ModeId) -> bool {
    mode == ModeId::STYLE || s.editor.session.as_ref().is_some_and(|session| !session.doc.items.is_empty())
}

// MARK: - Choosing a mode

/// The picker, a shortcut or a menu chose `mode`: it starts where `start` says (the selected
/// or front-most layer by default). Beeps when it can't.
pub fn select(s: &mut Clicke, mode: ModeId, start: Start, tx: &mut Tx) {
    if !can_enter(s, mode) {
        crate::settings::beep();
        return;
    }
    request(s, mode, start, tx);
}

/// ⌘K, ⇧⌘T…: enters `mode`, or goes back to Style if it's the current one.
pub fn toggle(s: &mut Clicke, mode: ModeId, tx: &mut Tx) { select(s, ModeTransitions::toggled(mode, displayed(s)), Start::default(), tx) }

/// Goes to `target`: the current mode finishes first (its work becomes one undo step), then
/// `target` starts where `start` says.
pub fn request(s: &mut Clicke, target: ModeId, start: Start, tx: &mut Tx) {
    let restarting = start.restarts || (start.item_id.is_some() && start.item_id != current_item_id(s));
    let current = current(s);
    match s.editor.studio.modes.transitions.request(target, current, restarting) {
        Step::Stay => complete_change(s, tx),
        Step::Wait => s.editor.studio.modes.pending_start = start,
        Step::Enter(mode) => {
            start_mode(s, mode, start, tx);
            complete_change(s, tx);
        }
        Step::FinishCurrent => {
            s.editor.studio.modes.pending_start = start;
            finish_current(s, tx);
        }
    }
}

/// Leaves the current mode (applying its work), then runs `next` once the result is in its
/// layer.
pub fn leave_then(s: &mut Clicke, next: impl FnOnce(&mut Clicke, &mut Tx) + 'static, tx: &mut Tx) {
    s.editor.studio.modes.after_change.push(Box::new(next));
    request(s, ModeId::STYLE, Start::default(), tx);
}

/// Before an export: a crop being edited is applied, and a mode with work to apply finishes
/// (back to Style). Select Text and a mode with nothing to apply stay.
pub fn settle_for_export(s: &mut Clicke, export: impl FnOnce(&mut Clicke, &mut Tx) + 'static, tx: &mut Tx) {
    let unchanged_run = s.editor.studio.modes.run.as_ref().and_then(|r| spec(r.id)).is_some_and(|spec| !(spec.has_changes)(s));
    if !is_finishing(s) && (current(s) == ModeId::TEXT || unchanged_run) {
        export(s, tx);
    } else {
        leave_then(s, export, tx);
    }
}

/// Runs what waited for the mode change, once no mode is finishing.
fn complete_change(s: &mut Clicke, tx: &mut Tx) {
    if is_finishing(s) || s.editor.studio.modes.after_change.is_empty() {
        return;
    }
    let waiting = std::mem::take(&mut s.editor.studio.modes.after_change);
    for work in waiting {
        work(s, tx);
    }
}

/// Applies the current mode's work, then goes where the transition waits to go.
fn finish_current(s: &mut Clicke, tx: &mut Tx) {
    if let Some(run) = &s.editor.studio.modes.run {
        match spec(run.id) {
            // The mode calls `finished` once its work landed.
            Some(spec) => return (spec.finish)(s, false, tx),
            None => s.editor.studio.modes.run = None,
        }
    }
    if current(s) == ModeId::CROP {
        crop::apply(s, tx);
    }
    if current(s) == ModeId::TEXT {
        live_text::end(s, tx);
    }
    after_finish(s, tx);
}

/// The running mode's work is in its layer (a [`ModeSpec::finish`] calls it): the editor goes
/// on to the mode that was requested.
#[allow(dead_code)] // Called by the session modes of later waves.
pub fn finished(s: &mut Clicke, tx: &mut Tx) {
    s.editor.studio.modes.run = None;
    if is_finishing(s) {
        after_finish(s, tx);
    }
}

fn after_finish(s: &mut Clicke, tx: &mut Tx) {
    let start = std::mem::take(&mut s.editor.studio.modes.pending_start);
    if let Some(next) = s.editor.studio.modes.transitions.finished() {
        start_mode(s, next, start, tx);
    }
    complete_change(s, tx);
}

/// Throws away the work of the mode running on a layer (closing, Don’t Save, its layer was
/// removed).
pub fn discard_run(s: &mut Clicke, tx: &mut Tx) {
    let Some(run) = s.editor.studio.modes.run.take() else { return };
    if let Some(spec) = spec(run.id) {
        (spec.finish)(s, true, tx);
    }
    s.editor.studio.modes.run = None;
}

/// Ends every mode without applying anything (the document was replaced or closed).
pub fn reset(s: &mut Clicke) {
    let studio = &mut s.editor.studio;
    studio.modes = Modes::default();
    studio.text = None;
    studio.crop_gesture = None;
}

fn start_mode(s: &mut Clicke, mode: ModeId, start: Start, tx: &mut Tx) {
    let Some(session) = &s.editor.session else { return };
    let item_id = start.item_id.filter(|id| session.doc.item(*id).is_some()).or_else(|| session.target_item().map(|i| i.id));
    match mode {
        ModeId::STYLE => {}
        ModeId::CROP => crop::begin(s, item_id, tx),
        ModeId::TEXT => live_text::begin(s, item_id, tx),
        other => {
            let (Some(spec), Some(id)) = (spec(other), item_id) else { return };
            let Some(session) = &mut s.editor.session else { return };
            let Some(item) = session.doc.item(id) else { return };
            let run = ModeRun { id: other, item_id: id, source: item.image.clone(), crop: item.crop };
            // Whatever was being edited becomes its own undo step, before the mode's.
            session.commit();
            session.selected = Some(id);
            if (spec.start)(s, &run, tx) {
                s.editor.studio.modes.run = Some(run);
            }
        }
    }
}

// MARK: - Results

/// Puts a mode's result in its layer (one undo step): `image` replaces the visible part of
/// `run.source`, uncropped. Refused (`false`) when the layer is gone or its pixels changed.
#[allow(dead_code)] // Called by the session modes of later waves.
pub fn land_layer_pixels(s: &mut Clicke, run: &ModeRun, image: Bitmap, tx: &mut Tx) -> bool {
    let Some(session) = &mut s.editor.session else { return false };
    let unchanged = session.doc.item(run.item_id).is_some_and(|i| Arc::ptr_eq(&i.image, &run.source) && i.crop == run.crop);
    if !unchanged {
        return false;
    }
    let image = Arc::new(LayerImage::new(image));
    super::assets::make_previews(vec![image.clone()], super::worker_handle(s));
    let Some(session) = &mut s.editor.session else { return false };
    session.apply(|doc, _| {
        if let Some(item) = doc.item_mut(run.item_id) {
            item.image = image;
            item.crop = LayerCrop::FULL;
        }
    });
    prune_images(s);
    document_changed(s, tx);
    true
}

// MARK: - Following the document

/// The selection changed: a crop in progress on another layer is applied, Select Text follows
/// the selected layer (or ends when nothing is selected), and a mode running on another layer
/// finishes and starts again on the selected one.
pub fn selection_did_change(s: &mut Clicke, tx: &mut Tx) {
    let selected = s.editor.session.as_ref().and_then(|session| session.selected);
    if let (Some(run), Some(selected)) = (&s.editor.studio.modes.run, selected)
        && run.item_id != selected
        && !is_finishing(s)
    {
        let id = run.id;
        request(s, id, Start { item_id: Some(selected), restarts: false }, tx);
    }
    let cropping = s.editor.session.as_ref().and_then(|session| session.crop.as_ref()).map(|c| c.item_id);
    if cropping.is_some_and(|id| Some(id) != selected) {
        crop::apply(s, tx);
    }
    if s.editor.studio.text.is_some() {
        match selected {
            None => live_text::end(s, tx),
            Some(_) => live_text::refresh(s, tx),
        }
    }
}

/// The layers changed (undo, redo, a layer removed…).
pub fn layers_did_change(s: &mut Clicke, tx: &mut Tx) {
    if let Some(session) = &mut s.editor.session
        && let Some(crop) = &session.crop
        && session.doc.item(crop.item_id).is_none()
    {
        session.crop = None;
    }
    let orphan = s.editor.studio.modes.run.as_ref().is_some_and(|run| s.editor.session.as_ref().is_none_or(|session| session.doc.item(run.item_id).is_none()));
    if orphan {
        discard_run(s, tx);
    }
    live_text::refresh(s, tx);
}

/// A click on the empty workspace: finishes Crop or Select Text, or deselects.
pub fn workspace_clicked(s: &mut Clicke, tx: &mut Tx) {
    match current(s) {
        ModeId::CROP => crop::apply(s, tx),
        ModeId::TEXT => live_text::end(s, tx),
        _ => super::actions::select(s, None, tx),
    }
}

/// The keys of the current mode (Crop: Return applies, Esc cancels, the arrows move the frame;
/// Select Text: Esc ends; a session mode's own), before the editor's. `true` when taken.
pub fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    if let Some(run) = &s.editor.studio.modes.run
        && let Some(handle) = spec(run.id).and_then(|spec| spec.handle_key)
        && handle(s, key, tx)
    {
        return true;
    }
    match current(s) {
        ModeId::CROP => crop::handle_key(s, key, tx),
        ModeId::TEXT => live_text::handle_key(s, key, tx),
        _ => false,
    }
}

/// ⌘Z while a session mode is current: the mode's own undo first.
pub fn undo(s: &mut Clicke, tx: &mut Tx) -> Option<bool> {
    let run = s.editor.studio.modes.run.as_ref()?;
    let undo = spec(run.id)?.undo?;
    Some(undo(s, tx))
}

/// ⇧⌘Z while a session mode is current.
pub fn redo(s: &mut Clicke, tx: &mut Tx) -> Option<bool> {
    let run = s.editor.studio.modes.run.as_ref()?;
    let redo = spec(run.id)?.redo?;
    Some(redo(s, tx))
}
