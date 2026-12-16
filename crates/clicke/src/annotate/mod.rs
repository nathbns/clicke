//! Annotate (`ProAnnotate.swift`, `AnnotateModeSession.swift`): the Studio mode that draws on a
//! layer with arrows, lines, shapes, text, highlights, numbered steps, spotlights, hidden areas,
//! freehand strokes and magnifiers.
//!
//! The model is `clicke_core::annotate` (the document, gestures, styles, undo); here are its
//! canvas (zoom and scroll, pointer and keys, the selection's chrome, the text field), its
//! inspector, the renderer the canvas and the export share, and the session. It works on the
//! whole image by default ([`Scope::Canvas`]): over the composition rendered at full resolution,
//! its annotations kept editable in the document as Annotate's overlay ([`overlay`]), drawn over
//! the composition on the canvas and in every export. On a layer ([`Scope::Layer`]) they're
//! applied to its pixels at full resolution as one undo step when the mode ends; layers
//! annotated in this run keep their original and editable annotations, which come back when
//! the layer is annotated again ([`SessionCache`]).
//!
// Not ported yet: rendering ahead while idle (`AnnotationRenderCache`): Done renders then.
// Not ported yet: starting over on the whole image when the composition changes under it
// (`compositionDidChange`); the canvas is fixed while Annotate runs.

mod canvas;
mod chrome;
mod export;
mod font_picker;
pub mod glyphs;
mod inspector;
mod keys;
pub mod overlay;
mod patches;
pub mod render;
pub mod scenes;
mod text_inspector;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use clicke_core::annotate::geometry::{self, Point};
use clicke_core::annotate::highlighter;
use clicke_core::annotate::model::{AnnotationModel, SettingsStore, Timer, Timers};
use clicke_core::annotate::session_cache::{self, SessionCache};
use clicke_core::annotate::settings::AnnotateSettings;
use clicke_core::annotate::tool::AnnotationTool;
use clicke_core::annotate::viewport::{Insets, Viewport};
use clicke_core::annotate::AnnotationObject;
use clicke_core::cancel::Cancel;
use clicke_core::document::modes::{ModeId, ModeItem};
use clicke_core::document::overlay::{CanvasOverlay, OverlayFrame, Placement};
use clicke_core::image::Bitmap;
use clicke_core::raster;
use clicke_core::text::TextRecognitionOptions;
use rune::{Pixels, TextEdit, Tx};

use crate::app::Clicke;
use crate::editor::canvas::pixels_of;
use crate::editor::render::{ExportError, ExportInput};
use crate::editor::modes::{self, ModeRun, ModeSpec};
use crate::i18n::tr_pro;

/// The mode, for `editor::modes::SESSION_MODES`.
pub static MODE: ModeSpec = ModeSpec {
    item: ModeItem { id: ModeId::ANNOTATE, title: "Annotate", symbol: "pencil.tip.crop.circle", order: 10, help: "Arrows, shapes, text, highlights, numbered steps and blur" },
    start,
    canvas: canvas::view,
    inspector: inspector::view,
    toolbar: None,
    has_changes,
    finish,
    undo: Some(undo),
    redo: Some(redo),
    handle_key: Some(keys::handle_key),
};

/// The canvas shows a copy at most this large (longest side, in pixels) until zoomed past it.
pub const PREVIEW_MAX_PIXEL_SIZE: u32 = 4096;

/// Room kept free around the image, in view points (`AnnotationCanvasView.margins`).
pub const MARGINS: Insets = Insets { top: 24.0, left: 28.0, bottom: 76.0, right: 28.0 };

/// Annotate's state (`s.annotate`).
#[derive(Default)]
pub struct Annotate {
    /// The image being annotated, while the mode runs.
    pub session: Option<Box<Session>>,
    /// The annotations applied to layers in this run (their originals, to edit them again).
    pub applied: SessionCache,
    /// The font picker's search, while it's open.
    pub fonts: Option<font_picker::Picker>,
    /// The color well whose picker is open.
    pub open_well: Option<&'static str>,
    /// What the mode works on, kept until changed (`modeScopes`).
    pub scope: Scope,
    /// Counts the whole image's renders, so a late one is dropped.
    preparing: u64,
}

/// What Annotate works on (`EditorModeScope`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The whole composed image; the annotations stay editable (the document's overlay).
    #[default]
    Canvas,
    /// The selected layer's pixels; the annotations become part of them.
    Layer,
}

/// Where a session's annotations go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// Into the layer's pixels.
    Layer,
    /// Into the document's overlay, in the points of the canvas being edited (the session's
    /// image), with that canvas's content scale.
    Canvas { content_scale: f64 },
}

/// One image being annotated.
pub struct Session {
    pub run: ModeRun,
    pub target: Target,
    pub model: AnnotationModel,
    /// The image the annotations are applied onto, at full resolution.
    pub base: Bitmap,
    /// What the canvas shows: the image, or a copy at most 4096 pixels large.
    pub preview: Bitmap,
    pub preview_pixels: Pixels,
    pub base_pixels: Pixels,
    pub viewport: Viewport,
    /// The canvas's size at its last layout, in points.
    pub view_size: Cell<[f64; 2]>,
    /// Hidden areas' patches, made as the canvas asks for them.
    pub patches: RefCell<patches::Patches>,
    /// The text field over the text being typed.
    pub field: TextEdit,
    /// Space is held: the canvas pans (or moves the shape being drawn).
    pub space_down: bool,
    /// A pan in progress (Space or the middle button): the last pointer position.
    pub pan: Option<[f64; 2]>,
    /// The pointer over the canvas, in view points (cursors).
    pub pointer: Option<[f64; 2]>,
    /// The pauses already timed.
    scheduled: Timers,
    /// Vision has looked (or is looking) for text, for the highlighter.
    finding_text: bool,
}

impl Session {
    fn new(run: ModeRun, target: Target, base: Bitmap, objects: Vec<AnnotationObject>) -> Session {
        let canvas_size = base.point_size();
        let preview = raster::downsample(&base, PREVIEW_MAX_PIXEL_SIZE).unwrap_or_else(|| base.clone());
        let store: Box<dyn SettingsStore> = Box::new(PrefsStore);
        let model = AnnotationModel::new(canvas_size, objects, Some(store));
        let viewport = Viewport::new(canvas_size, [900.0, 600.0], MARGINS);
        Session {
            run,
            target,
            model,
            preview_pixels: pixels_of(&preview),
            base_pixels: pixels_of(&base),
            preview,
            base,
            viewport,
            view_size: Cell::new([900.0, 600.0]),
            patches: RefCell::new(patches::Patches::default()),
            field: TextEdit::default(),
            space_down: false,
            pan: None,
            pointer: None,
            scheduled: Timers::default(),
            finding_text: false,
        }
    }

    /// Starts over with `objects` (the tool and the settings stay).
    pub fn load(&mut self, objects: Vec<AnnotationObject>) {
        let tool = self.model.tool();
        let store: Box<dyn SettingsStore> = Box::new(PrefsStore);
        self.model = AnnotationModel::new(self.model.canvas_size(), objects, Some(store));
        self.model.select_tool(tool);
        self.patches.borrow_mut().prune(&Default::default());
    }

    /// The viewport at the canvas's current size.
    pub fn viewport(&self) -> Viewport {
        let mut viewport = self.viewport;
        viewport.resize(self.view_size.get(), MARGINS);
        viewport
    }

    /// Follows the canvas's size (before using the viewport in an event).
    pub fn fit_view(&mut self) {
        let size = self.view_size.get();
        self.viewport.resize(size, MARGINS);
        self.model.metrics = clicke_core::annotate::model::PointerMetrics::for_zoom(self.viewport.zoom());
    }

    /// A view point (in the canvas) as an image point.
    pub fn image_point(&self, view: [f64; 2]) -> Point { self.viewport().image_point(Point::new(view[0], view[1])) }
}

/// The settings, under Swift's key.
struct PrefsStore;

impl SettingsStore for PrefsStore {
    fn load(&self) -> AnnotateSettings { AnnotateSettings::from_data(clicke_mac::prefs::data(AnnotateSettings::DEFAULTS_KEY).as_deref()) }
    fn save(&self, settings: &AnnotateSettings) { clicke_mac::prefs::set_data(AnnotateSettings::DEFAULTS_KEY, &settings.to_data()) }
}

/// Core Text lays text annotations out (once per run).
pub fn install_text_engine() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| clicke_core::annotate::text::install(clicke_mac::annotation_text::engine()));
}

// MARK: - Starting and finishing

fn start(s: &mut Clicke, run: &ModeRun, tx: &mut Tx) -> bool {
    install_text_engine();
    s.annotate.fonts = None;
    s.annotate.open_well = None;
    s.annotate.preparing += 1;
    match s.annotate.scope {
        Scope::Canvas => start_on_canvas(s, run, tx),
        Scope::Layer => start_on_layer(s, run, tx),
    }
}

/// On the layer's visible pixels, or what they were made of if they were annotated in this run.
fn start_on_layer(s: &mut Clicke, run: &ModeRun, tx: &mut Tx) -> bool {
    let image = run.image();
    // Annotated in this run already: the original and its annotations, at once.
    let (base, objects) = match s.annotate.applied.entry_identical_to(&image) {
        Some(entry) if entry.base.width == image.width && entry.base.height == image.height => (entry.base.clone(), entry.objects.clone()),
        _ => (image.clone(), Vec::new()),
    };
    let restored = !objects.is_empty();
    s.annotate.session = Some(Box::new(Session::new(run.clone(), Target::Layer, base, objects)));
    // The same pixels may have been annotated (a copy of the layer): its annotations come back
    // if nothing was drawn meanwhile.
    if !restored && !s.annotate.applied.is_empty() {
        restore_by_hash(s, image);
    }
    changed(s, tx);
    tx.focus(canvas::CANVAS_KEY, false);
    true
}

/// On the whole image: the composition (without the annotations) is rendered at full
/// resolution off the UI thread, then the document's annotations come back over it, in the
/// coordinates of the canvas as it is now (`startCanvasSession`).
fn start_on_canvas(s: &mut Clicke, run: &ModeRun, tx: &mut Tx) -> bool {
    let Some(document) = &s.editor.session else { return false };
    let doc = &document.doc;
    let frame = OverlayFrame::of(doc);
    let existing = doc.overlay(ModeId::ANNOTATE);
    let placement = existing.map_or(Placement::identity(frame.canvas_size), |o| o.placement(&frame));
    let content_scale = existing.map_or(frame.content_scale, |o| o.content_scale);
    let [x, y, w, _] = placement.canvas_rect;
    let objects: Vec<AnnotationObject> = existing.map(|o| o.objects.iter().map(|object| geometry::translated(object, [-x, -y])).collect()).unwrap_or_default();
    let mut input = ExportInput::new(doc, || s.editor.desktop_picture(), clicke_mac::wallpaper::system_is_dark());
    input.overlay = None;
    s.annotate.session = None;
    let token = s.annotate.preparing;
    let run = run.clone();
    // The backdrop's points are the overlay's (the canvas may have grown or shrunk since).
    let backdrop = move |result: Result<Bitmap, ExportError>| {
        result.map(|mut image| {
            image.scale = image.width as f64 / w.max(1e-6);
            image
        })
    };
    let Some(handle) = crate::editor::worker_handle(s).cloned() else {
        // Headless: at once.
        return match backdrop(crate::editor::render::render(input)) {
            Ok(image) => {
                s.annotate.session = Some(Box::new(Session::new(run, Target::Canvas { content_scale }, image, objects)));
                changed(s, tx);
                true
            }
            Err(_) => {
                s.annotate.scope = Scope::Layer;
                start_on_layer(s, &run, tx)
            }
        };
    };
    let _ = rune::task::spawn("annotate-backdrop", move || {
        let result = backdrop(crate::editor::render::render(input));
        handle.update(move |s, tx| {
            if s.annotate.preparing != token || s.annotate.session.is_some() {
                return;
            }
            match result {
                Ok(image) => {
                    s.annotate.session = Some(Box::new(Session::new(run, Target::Canvas { content_scale }, image, objects)));
                    changed(s, tx);
                    tx.focus(canvas::CANVAS_KEY, false);
                }
                Err(_) => {
                    crate::toast::show(s, tx, crate::toast::Toast::error(tr_pro("Couldn’t Show the Whole Image")));
                    s.annotate.scope = Scope::Layer;
                    modes::select(s, ModeId::ANNOTATE, modes::Start { item_id: Some(run.item_id), restarts: true }, tx);
                }
            }
        });
    });
    true
}

/// Puts the annotations in the document as Annotate's overlay, one undo step, in the points of
/// the canvas they were drawn on (none left: the overlay goes away). Those that read the pixels
/// under them keep the composition they were drawn over.
fn apply_overlay(s: &mut Clicke, session: &Session, content_scale: f64, tx: &mut Tx) {
    let objects = session.model.objects().to_vec();
    let overlay = (!objects.is_empty()).then(|| {
        let backdrop = CanvasOverlay::samples_backdrop(&objects).then(|| Arc::new(session.base.clone()));
        CanvasOverlay { backdrop, ..CanvasOverlay::annotations(objects, session.model.canvas_size(), content_scale) }
    });
    if let Some(document) = &mut s.editor.session {
        document.apply(|doc, _| doc.set_overlay(ModeId::ANNOTATE, overlay));
        crate::editor::document_changed(s, tx);
    }
}

/// Finds the image in the session cache by its pixels (hashed off the UI thread).
fn restore_by_hash(s: &mut Clicke, image: Bitmap) {
    let Some(handle) = crate::editor::worker_handle(s).cloned() else { return };
    let item = s.annotate.session.as_ref().map(|x| x.run.item_id);
    let _ = rune::task::spawn("annotate-restore", move || {
        let hash = session_cache::pixel_hash(&image);
        handle.update(move |s, tx| {
            let Some(entry) = s.annotate.applied.entry_with_hash(&hash).cloned() else { return };
            let Some(session) = &mut s.annotate.session else { return };
            if Some(session.run.item_id) != item || session.model.revision != 0 || !session.model.objects().is_empty() {
                return;
            }
            if entry.base.width != image.width || entry.base.height != image.height {
                return;
            }
            let run = session.run.clone();
            s.annotate.session = Some(Box::new(Session::new(run, Target::Layer, entry.base, entry.objects)));
            changed(s, tx);
        });
    });
}

fn has_changes(s: &Clicke) -> bool { s.annotate.session.as_ref().is_some_and(|x| x.model.has_unexported_changes()) }

/// Leaving the mode: the annotations are rendered at full resolution and put in the layer.
fn finish(s: &mut Clicke, discarding: bool, tx: &mut Tx) {
    s.annotate.fonts = None;
    s.annotate.open_well = None;
    s.annotate.preparing += 1;
    let Some(mut session) = s.annotate.session.take() else {
        if !discarding {
            modes::finished(s, tx);
        }
        return;
    };
    session.model.end_text_editing();
    session.model.save_settings_now();
    if discarding {
        return;
    }
    if !session.model.has_unexported_changes() {
        return modes::finished(s, tx);
    }
    if let Target::Canvas { content_scale } = session.target {
        apply_overlay(s, &session, content_scale, tx);
        return modes::finished(s, tx);
    }
    let objects = session.model.objects().to_vec();
    let (run, base) = (session.run.clone(), session.base.clone());
    if objects.is_empty() {
        // Every annotation was removed: the original comes back.
        modes::land_layer_pixels(s, &run, base, tx);
        return modes::finished(s, tx);
    }
    let land = move |s: &mut Clicke, result: Result<Bitmap, ()>, tx: &mut Tx| {
        match result {
            Ok(image) => {
                if modes::land_layer_pixels(s, &run, image.clone(), tx) {
                    remember(s, image, base, objects);
                }
            }
            Err(()) => crate::toast::show(s, tx, crate::toast::Toast::error(tr_pro("Couldn’t Apply the Annotations"))),
        }
        modes::finished(s, tx);
    };
    let (render_base, render_objects) = (session.base.clone(), session.model.objects().to_vec());
    match crate::editor::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("annotate-apply", move || {
                let result = export::render(&render_base, &render_objects).map_err(|_| ());
                handle.update(move |s, tx| land(s, result, tx));
            });
        }
        None => {
            let result = export::render(&render_base, &render_objects).map_err(|_| ());
            land(s, result, tx);
        }
    }
}

/// Remembers what an applied image was made of (hashed off the UI thread).
fn remember(s: &mut Clicke, output: Bitmap, base: Bitmap, objects: Vec<AnnotationObject>) {
    match crate::editor::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("annotate-remember", move || {
                let hash = session_cache::pixel_hash(&output);
                handle.update(move |s, _| s.annotate.applied.store_hashed(output, hash, base, objects));
            });
        }
        None => s.annotate.applied.store(output, base, objects),
    }
}

fn undo(s: &mut Clicke, tx: &mut Tx) -> bool { edit(s, tx, |m| m.undo()).unwrap_or(false) }

fn redo(s: &mut Clicke, tx: &mut Tx) -> bool { edit(s, tx, |m| m.redo()).unwrap_or(false) }

// MARK: - Changing the model

/// Changes the model, then follows it (pauses, the text field, patches). `None` without a
/// session.
pub fn edit<R>(s: &mut Clicke, tx: &mut Tx, change: impl FnOnce(&mut AnnotationModel) -> R) -> Option<R> {
    let session = s.annotate.session.as_mut()?;
    let editing = session.model.editing_text_id();
    let result = change(&mut session.model);
    if session.model.editing_text_id() != editing {
        text_editing_changed(s, tx);
    }
    changed(s, tx);
    Some(result)
}

/// The text being typed changed: the field shows the new one, and takes the keyboard.
fn text_editing_changed(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &mut s.annotate.session else { return };
    match session.model.editing_text_id().and_then(|id| session.model.document().object(id)) {
        Some(object) => {
            session.field = TextEdit::new(object.text.clone());
            tx.focus(canvas::FIELD_KEY, false);
        }
        None => {
            session.field = TextEdit::default();
            tx.focus(canvas::CANVAS_KEY, false);
        }
    }
}

/// After any change: times the model's pauses, drops the patches of removed areas, and looks
/// for text once the highlighter is picked.
pub fn changed(s: &mut Clicke, _tx: &mut Tx) {
    let handle = crate::editor::worker_handle(s).cloned();
    let Some(session) = &mut s.annotate.session else { return };
    let ids = clicke_core::annotate::geometry::ids(session.model.objects());
    session.patches.borrow_mut().prune(&ids);
    let timers = session.model.timers();
    let pending = [(Timer::Commit, timers.commit, &mut session.scheduled.commit), (Timer::Settings, timers.settings, &mut session.scheduled.settings), (
        Timer::CustomColor,
        timers.custom_color,
        &mut session.scheduled.custom_color,
    )];
    for (timer, token, scheduled) in pending {
        let Some(token) = token.filter(|t| Some(*t) != *scheduled) else { continue };
        *scheduled = Some(token);
        match &handle {
            Some(handle) => {
                let handle = handle.clone();
                let _ = rune::task::spawn_after("annotate-pause", Duration::from_millis(timer.delay_ms()), move || {
                    handle.update(move |s, tx| {
                        edit(s, tx, |m| m.fire(timer, token));
                    });
                });
            }
            // Headless: nothing waits.
            None => session.model.fire(timer, token),
        }
    }
    if session.model.tool() == AnnotationTool::Highlighter && !session.finding_text {
        session.finding_text = true;
        find_text(session, handle);
    }
}

/// Reads the image's text (Vision, the code profile with word boxes): highlights snap to its
/// lines. Nothing found (or no Vision): highlights simply aren't snapped.
fn find_text(session: &Session, handle: Option<rune::AppHandle<Clicke>>) {
    let Some(handle) = handle else { return };
    let (image, item) = (session.base.clone(), session.run.item_id);
    let _ = rune::task::spawn("annotate-text", move || {
        let Some(vision) = clicke_mac::vision::VisionImage::new(&image) else { return };
        let mut options = TextRecognitionOptions::code();
        options.includes_word_boxes = true;
        let Ok(document) = clicke_mac::vision::recognize_text(&vision, &options, &Cancel::default()) else { return };
        let scale = [image.scale, image.scale];
        let lines = highlighter::lines(&document, scale);
        handle.update(move |s, _| {
            if let Some(session) = &mut s.annotate.session
                && session.run.item_id == item
            {
                session.model.text_lines = lines;
            }
        });
    });
}

// MARK: - The tool

/// "Annotate…" (`annotate.image`, `AnnotatePresentation`): on the Studio's layer it ran on, that
/// layer goes to Annotate; from anywhere else (a capture, the preview, a pin) the image opens in
/// the Studio (a new document, or a layer of the open one), in Annotate.
pub fn present(s: &mut Clicke, image: Bitmap, captured: bool, tx: &mut Tx) {
    if !captured && let Some(item_id) = studio_layer_showing(s, &image) {
        crate::editor::show(s, tx);
        return modes::select(s, ModeId::ANNOTATE, modes::Start { item_id: Some(item_id), restarts: false }, tx);
    }
    // Prepared (bounded) first, so the editor adds it at once and Annotate starts on it.
    match crate::editor::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("annotate-open", move || {
                let prepared = clicke_mac::import::prepare(image.clone()).unwrap_or(image);
                handle.update(move |s, tx| open_in_annotate(s, prepared, tx));
            });
        }
        None => open_in_annotate(s, clicke_mac::import::prepare(image.clone()).unwrap_or(image), tx),
    }
}

/// The Studio's selected (or front-most) layer, if it shows exactly `image`'s pixels.
fn studio_layer_showing(s: &Clicke, image: &Bitmap) -> Option<u64> {
    if !s.editor.is_open {
        return None;
    }
    let item = s.editor.session.as_ref()?.target_item()?;
    let full = &item.image.full;
    let same = |b: &Bitmap| b.width == image.width && b.height == image.height && (Arc::ptr_eq(&b.rgba, &image.rgba) || b.rgba == image.rgba);
    (same(full) && item.crop.is_full() || same(&item.image.cropped(&item.crop))).then_some(item.id)
}

fn open_in_annotate(s: &mut Clicke, image: Bitmap, tx: &mut Tx) {
    let newest = |s: &Clicke| s.editor.session.as_ref().and_then(|x| x.doc.items.iter().map(|i| i.id).max());
    let before = newest(s);
    crate::editor::open_image(s, image, tx);
    // Not added (too large: the editor said so): nothing to annotate.
    let Some(added) = newest(s).filter(|id| Some(*id) != before) else { return };
    if let Some(session) = &mut s.editor.session {
        session.selected = Some(added);
    }
    modes::select(s, ModeId::ANNOTATE, modes::Start { item_id: Some(added), restarts: false }, tx);
}

/// The inspector page, with the Studio's overlay layer (for the color wells and the font
/// picker's popovers).
pub fn inspector_page(s: &Clicke, cx: &mut rune::Cx<Clicke>, ink: &crate::editor::inspector::controls::Ink, overlays: &mut Vec<rune::El>) -> rune::El {
    inspector::page(s, cx, ink, overlays)
}
