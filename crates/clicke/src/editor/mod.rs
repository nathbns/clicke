//! The Studio: the editor window's document, canvas and export.
//!
//! The document (`clicke_core::document::Session`: layers, style, undo, what was exported),
//! the canvas that draws it ([`canvas`], [`stage`]), the export ([`render`]) and opening
//! images; around them the window ([`studio`]): its toolbar, the inspector on the right
//! ([`inspector`]) and the modes ([`modes`]: Style, Crop, Select Text, and the modes other
//! areas register, such as Redact and Annotate).

pub mod actions;
pub mod assets;
pub mod canvas;
pub mod crop;
mod export_card;
pub mod glyphs;
pub mod inspector;
pub mod live_text;
pub mod modes;
mod open;
pub mod render;
mod scenes;
#[cfg(test)]
mod studio_tests;
pub mod shaders;
mod share;
pub mod stage;
pub mod studio;
mod toolbar;

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use clicke_core::document::Session;
use clicke_core::image::Bitmap;
use clicke_core::style::{EditorLook, SONOMA_LANDSCAPE};
use rune::{AppHandle, CloseResponse, Cx, El, KeyEvent, Tx};

use crate::app::Clicke;

pub use scenes::SCENES;

/// The editor's state. `session` is the open document (`None`: the window shows nothing).
#[derive(Default)]
pub struct Editor {
    pub is_open: bool,
    pub session: Option<Session>,
    /// When the document was made, in milliseconds since 1970: its default file name.
    pub document_date: i64,
    /// GPU images of the document's bitmaps.
    pub images: canvas::Images,
    /// The canvas background image.
    pub background: RefCell<assets::Background>,
    pub checkerboard: assets::Checkerboard,
    /// The desktop picture, resolved once while the editor is open (`Some(None)`: none usable).
    desktop_picture: RefCell<Option<Option<PathBuf>>>,
    /// The layer being moved or resized.
    gesture: Option<stage::Gesture>,
    /// Bumped by every change: a pending history commit only lands if nothing came after it.
    commit_generation: u64,
    /// A copy or save is rendering.
    pub is_exporting: bool,
    /// The window around the document: modes, inspector, export card.
    pub studio: studio::Studio,
}

impl Editor {
    /// The desktop picture (resolved on first use, main thread).
    pub fn desktop_picture(&self) -> Option<PathBuf> {
        self.desktop_picture.borrow_mut().get_or_insert_with(clicke_mac::wallpaper::desktop_picture).clone()
    }

    /// The desktop picture, looked up again (the user just chose it: it may have changed).
    pub fn refresh_desktop_picture(&self) -> Option<PathBuf> {
        *self.desktop_picture.borrow_mut() = None;
        self.studio.inspector.forget_desktop();
        self.desktop_picture()
    }
}

/// The handle background work reports back through; `None` in headless runs (scenes, `--snap`),
/// which do the work in place so the first frame shows the result.
pub(crate) fn worker_handle(s: &Clicke) -> Option<&AppHandle<Clicke>> { s.handle.as_ref().filter(|_| !rune::is_headless()) }

/// The look every new document starts from (never the last one's).
pub fn default_look() -> EditorLook { EditorLook::default_look(std::path::Path::new(SONOMA_LANDSCAPE).exists()) }

/// The primary window's content: the Studio (toolbar, canvas, inspector).
pub fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El { studio::view(s, cx) }

/// The window's titlebar: the Studio's toolbar band, with the traffic lights in its middle.
pub fn titlebar() -> rune::Titlebar { rune::Titlebar::new(studio::TOOLBAR_HEIGHT) }

/// Shows the editor window.
pub fn show(s: &mut Clicke, _tx: &mut Tx) {
    s.editor.is_open = true;
    crate::settings::dock::update(s);
    if let Some(handle) = &s.handle {
        handle.open();
        handle.focus();
    }
}

/// Opens a bitmap in the editor (a capture): a new document with the default look, or a new
/// layer of the open one.
pub fn open_image(s: &mut Clicke, image: Bitmap, tx: &mut Tx) { open::open_bitmaps(s, vec![image], tx) }

/// Files from Finder, "Open With", the Dock or the Open panel: the first opens the editor, the
/// next ones (and all of them when a document is open) are added as layers.
pub fn open_files(s: &mut Clicke, paths: &[PathBuf], tx: &mut Tx) { open::open_files(s, paths, tx) }

/// Shows an Open panel for images, then opens the selection.
pub fn present_open_panel(s: &mut Clicke, tx: &mut Tx) { open::present_open_panel(s, tx) }

/// Opens the clipboard's image (or the image file copied in Finder).
pub fn open_clipboard_image(s: &mut Clicke, tx: &mut Tx) { open::open_clipboard_image(s, tx) }

/// Opens the most recent capture.
pub fn open_last_capture(s: &mut Clicke, tx: &mut Tx) { open::open_last_capture(s, tx) }

/// Whether the document has changes that were never copied or saved, the work of the mode
/// running on a layer included (Redact's marked areas).
pub fn has_unexported_changes(s: &Clicke) -> bool {
    let running = s.editor.studio.modes.run.as_ref().and_then(|r| modes::spec(r.id)).is_some_and(|spec| (spec.has_changes)(s));
    s.editor.session.as_ref().is_some_and(|session| session.has_unexported_changes() || (running && !session.doc.items.is_empty()))
}

/// Call after changing `s.editor.session`'s document (the inspector, the modes): the change
/// lands in the undo history once edits pause, and the window's edited dot follows.
pub fn document_changed(s: &mut Clicke, tx: &mut Tx) {
    schedule_commit(s);
    tx.set_document_edited(has_unexported_changes(s));
}

/// Commits the pending change to the history after [`Session::COMMIT_DELAY_MS`] without edits
/// (never during a drag). Headless runs commit at once.
fn schedule_commit(s: &mut Clicke) {
    s.editor.commit_generation += 1;
    let generation = s.editor.commit_generation;
    let Some(handle) = worker_handle(s).cloned() else {
        commit_if_idle(s, generation);
        return;
    };
    let _ = rune::task::spawn_after("clicke-commit", Duration::from_millis(Session::COMMIT_DELAY_MS), move || {
        handle.update(move |s, _| commit_if_idle(s, generation));
    });
}

fn commit_if_idle(s: &mut Clicke, generation: u64) {
    if s.editor.commit_generation != generation {
        return;
    }
    if let Some(session) = &mut s.editor.session
        && !session.is_interacting()
    {
        session.commit();
    }
}

/// Replaces the open document with `session` (made `date`), releasing the old one's images.
fn set_session(s: &mut Clicke, session: Option<Session>, date: i64) {
    modes::reset(s);
    s.editor.studio.export_card.clear();
    s.editor.session = session;
    s.editor.document_date = date;
    s.editor.gesture = None;
    s.editor.commit_generation += 1;
    s.editor.background.borrow_mut().clear();
    prune_images(s);
}

/// Forgets the GPU images of bitmaps the document no longer shows (undo makes them again).
fn prune_images(s: &Clicke) {
    let ids: HashSet<u64> = s.editor.session.iter().flat_map(|session| session.doc.items.iter().map(|i| i.image.id)).collect();
    s.editor.images.retain(&ids);
}

/// The window's close button, ⌘W and File ▸ Close: asks first if the work was never exported.
pub fn on_close_request(s: &mut Clicke, tx: &mut Tx) -> CloseResponse {
    if !has_unexported_changes(s) {
        return CloseResponse::Close;
    }
    match actions::ask_about_changes() {
        actions::ChangesAnswer::Save => {
            // A crop being edited or a mode's work is applied first.
            modes::settle_for_export(
                s,
                |s, tx| {
                    actions::save_then(s, tx, |_, saved, tx| {
                        if saved {
                            tx.close_window();
                        }
                    })
                },
                tx,
            );
            CloseResponse::Defer
        }
        actions::ChangesAnswer::DontSave => {
            modes::discard_run(s, tx);
            if let Some(session) = &mut s.editor.session {
                session.discard_changes();
            }
            CloseResponse::Close
        }
        actions::ChangesAnswer::Cancel => CloseResponse::Defer,
    }
}

/// The window closed: the document is released (the window opens empty next time).
pub fn on_close(s: &mut Clicke, _tx: &mut Tx) {
    s.editor.is_open = false;
    set_session(s, None, 0);
    *s.editor.desktop_picture.borrow_mut() = None;
    crate::settings::dock::update(s);
}

/// Plain keys for the canvas (`EditorWindow.handlePlainKey`) and the editor's shortcuts: the
/// tour's, the modes', then the document's.
pub fn on_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool { studio::on_key(s, key, tx) }

/// ⌘Z: the running mode's own undo first, else the document's. `false`: nothing to undo.
pub fn undo(s: &mut Clicke, tx: &mut Tx) -> bool { modes::undo(s, tx).unwrap_or_else(|| actions::undo(s, tx)) }

/// ⇧⌘Z: the running mode's own redo first, else the document's.
pub fn redo(s: &mut Clicke, tx: &mut Tx) -> bool { modes::redo(s, tx).unwrap_or_else(|| actions::redo(s, tx)) }
