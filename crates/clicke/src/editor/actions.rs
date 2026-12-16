//! What the user does to the document outside the inspector: select, arrange and delete layers,
//! undo, copy and save (`ScreenshotEditorViewModel`'s layer and export actions,
//! `LayerContextMenu.swift`, `EditorWindow`'s plain keys).

use std::path::PathBuf;

use clicke_core::document::LayerCrop;
use clicke_core::image::Bitmap;
use clicke_core::style::ExportFormat;
use rune::{FileDialogOptions, Key, KeyEvent, MessageButton, MessageDialog, PointerPress, PopupItem, PopupMenu, SaveFileDialogResult, Tx};

use clicke_core::document::modes::ModeId;
use clicke_core::tools::{ToolCategory, ToolSurfaces};

use super::render::{self, ExportError, ExportInput};
use super::{document_changed, has_unexported_changes, modes, prune_images};
use crate::app::Clicke;
use crate::i18n::{tr_app as tr, trf_app as trf};
use crate::toast::{self, Toast};

// MARK: - Layers

/// Selects a layer (`None`: deselects). The modes follow the selection.
pub fn select(s: &mut Clicke, id: Option<u64>, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    let before = session.selected;
    session.selected = id.filter(|id| session.doc.item(*id).is_some());
    if session.selected != before {
        modes::selection_did_change(s, tx);
    }
}

/// Deletes the selected layer (never the last one).
pub fn delete_selected(s: &mut Clicke, tx: &mut Tx) -> bool {
    let Some(session) = &mut s.editor.session else { return false };
    if !session.can_delete_selection() {
        return false;
    }
    session.remove_selected();
    prune_images(s);
    document_changed(s, tx);
    modes::layers_did_change(s, tx);
    true
}

pub fn bring_to_front(s: &mut Clicke, id: u64, tx: &mut Tx) {
    if let Some(session) = &mut s.editor.session {
        session.selected = Some(id);
        session.change(|doc, _| doc.bring_to_front(id));
        document_changed(s, tx);
    }
}

pub fn send_to_back(s: &mut Clicke, id: u64, tx: &mut Tx) {
    if let Some(session) = &mut s.editor.session {
        session.selected = Some(id);
        session.change(|doc, _| doc.send_to_back(id));
        document_changed(s, tx);
    }
}

/// Removes a layer's crop (its own undo step).
pub fn reset_crop(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    if session.doc.item(id).is_none_or(|i| i.crop.is_full()) {
        return;
    }
    session.apply(|doc, _| {
        if let Some(item) = doc.item_mut(id) {
            item.crop = LayerCrop::FULL;
        }
    });
    document_changed(s, tx);
}

/// Moves the selected layer by `dx`, `dy` canvas points.
pub fn nudge_selection(s: &mut Clicke, dx: f64, dy: f64, tx: &mut Tx) -> bool {
    let Some(session) = &mut s.editor.session else { return false };
    let Some(id) = session.selected else { return false };
    if !session.change(|doc, _| doc.nudge(id, dx, dy)) {
        return false;
    }
    document_changed(s, tx);
    true
}

/// Undoes the document's last step (a crop being edited is thrown away first). A mode with an
/// undo of its own takes ⌘Z first: see [`super::undo`].
pub fn undo(s: &mut Clicke, tx: &mut Tx) -> bool {
    let done = s.editor.session.as_mut().is_some_and(|session| session.undo());
    if done {
        prune_images(s);
        tx.set_document_edited(has_unexported_changes(s));
        modes::layers_did_change(s, tx);
    }
    done
}

pub fn redo(s: &mut Clicke, tx: &mut Tx) -> bool {
    let done = s.editor.session.as_mut().is_some_and(|session| session.redo());
    if done {
        prune_images(s);
        tx.set_document_edited(has_unexported_changes(s));
        modes::layers_did_change(s, tx);
    }
    done
}

/// A layer's actions, on right-click (`LayerContextMenu`): Copy, the modes that work on a
/// layer (Redact once registered, Crop, Select Text), its tools, its place, Delete.
pub fn layer_menu(s: &mut Clicke, id: u64, at: PointerPress, tx: &mut Tx) {
    let Some(session) = &mut s.editor.session else { return };
    let Some(item) = session.doc.item(id) else { return };
    let cropped = !item.crop.is_full();
    let several = session.doc.items.len() > 1;
    let before = session.selected;
    session.selected = Some(id);
    if before != Some(id) {
        modes::selection_did_change(s, tx);
    }
    let mut menu = PopupMenu::new().item(PopupItem::new("copy", tr("Copy")));
    if modes::spec(ModeId::REDACT).is_some() {
        menu = menu.item(PopupItem::new("mode:redact", tr("Redact")));
    }
    menu = menu.item(PopupItem::new("mode:crop", tr("Crop")));
    if cropped {
        menu = menu.item(PopupItem::new("reset-crop", tr("Reset Crop")));
    }
    menu = menu.item(PopupItem::new("mode:text", tr("Select Text")));
    let tools: Vec<_> = crate::tools::descriptors().into_iter().filter(|t| t.surfaces.contains(ToolSurfaces::LAYER_MENU)).collect();
    if !tools.is_empty() {
        let mut submenu = PopupMenu::new();
        let categories: Vec<ToolCategory> = ToolCategory::ALL.into_iter().filter(|c| tools.iter().any(|t| t.category == *c)).collect();
        for (i, category) in categories.iter().enumerate() {
            if i > 0 {
                submenu = submenu.separator();
            }
            for tool in tools.iter().filter(|t| t.category == *category) {
                submenu = submenu.item(PopupItem::new(format!("tool:{}", tool.id), tr(tool.title)).symbol(tool.symbol));
            }
        }
        menu = menu.submenu(tr("Tools"), submenu);
    }
    menu = menu
        .separator()
        .item(PopupItem::new("front", tr("Bring to Front")))
        .item(PopupItem::new("back", tr("Send to Back")))
        .separator()
        .item(PopupItem::new("delete", tr("Delete Layer")).destructive(true).enabled(several));
    tx.popup_menu(menu, at, move |s: &mut Clicke, pick: Option<&str>, tx: &mut Tx| {
        let start = modes::Start { item_id: Some(id), restarts: false };
        match pick {
            Some("copy") => copy(s, tx),
            Some("mode:redact") => modes::request(s, ModeId::REDACT, start, tx),
            Some("mode:crop") => modes::request(s, ModeId::CROP, start, tx),
            Some("mode:text") => modes::request(s, ModeId::TEXT, start, tx),
            Some("reset-crop") => reset_crop(s, id, tx),
            Some("front") => bring_to_front(s, id, tx),
            Some("back") => send_to_back(s, id, tx),
            Some("delete") => {
                select(s, Some(id), tx);
                delete_selected(s, tx);
            }
            Some(other) => {
                if let Some(tool) = other.strip_prefix("tool:") {
                    select(s, Some(id), tx);
                    super::share::run_tool(s, tool.to_string(), tx);
                }
            }
            None => {}
        }
    });
}

/// Arrows nudge the selected layer (⇧ for 10 points), Esc deselects, ⌫ / ⌦ delete it; ⌘C
/// copies, ⌘S saves, ⌘Z and ⇧⌘Z undo and redo.
pub fn handle_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    if s.editor.session.is_none() {
        return false;
    }
    let m = key.mods;
    if m.cmd && !m.alt && !m.ctrl {
        return match &key.key {
            Key::Command('c') if !m.shift => {
                copy(s, tx);
                true
            }
            Key::Command('s') if !m.shift => {
                save(s, tx);
                true
            }
            Key::Command('z') if m.shift => super::redo(s, tx),
            Key::Command('z') => super::undo(s, tx),
            _ => false,
        };
    }
    if m.cmd || m.alt || m.ctrl {
        return false;
    }
    let step = if m.shift { 10.0 } else { 1.0 };
    match key.key {
        Key::Backspace | Key::Delete => delete_selected(s, tx),
        Key::Escape => {
            let selected = s.editor.session.as_ref().is_some_and(|session| session.selected.is_some());
            if selected {
                select(s, None, tx);
            }
            selected
        }
        Key::Left => nudge_selection(s, -step, 0.0, tx),
        Key::Right => nudge_selection(s, step, 0.0, tx),
        Key::Down => nudge_selection(s, 0.0, step, tx),
        Key::Up => nudge_selection(s, 0.0, -step, tx),
        _ => false,
    }
}

// MARK: - Export

/// The export of the open document, gathered now (its look as it is), or `None` (no document,
/// an export running, or too large: the user is told).
pub(super) fn begin_export(s: &mut Clicke, tx: &mut Tx) -> Option<ExportInput> {
    let session = s.editor.session.as_ref()?;
    if s.editor.is_exporting || session.doc.items.is_empty() {
        return None;
    }
    let geometry = session.doc.geometry();
    if !geometry.is_within_export_limits() {
        let detail = trf(
            "It would be %@, and exports are limited to 16,384 pixels per side and 200 megapixels. Reduce the padding or the size of the images, or choose a canvas size.",
            &[&geometry.pixel_size_description()],
        );
        present_alert(s, tx, &tr("This image is too large to export."), Some(&detail));
        return None;
    }
    let input = ExportInput::new(&session.doc, || s.editor.desktop_picture(), clicke_mac::wallpaper::system_is_dark());
    s.editor.is_exporting = true;
    Some(input)
}

/// Renders `input` off the UI thread, then hands the result to `done` on it (synchronously
/// when headless).
pub(super) fn render_then(s: &mut Clicke, input: ExportInput, done: impl FnOnce(&mut Clicke, Result<Bitmap, ExportError>, &mut Tx) + Send + 'static, tx: &mut Tx) {
    match super::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-export", move || {
                let result = render::render(input);
                handle.update(move |s, tx| {
                    s.editor.is_exporting = false;
                    done(s, result, tx);
                });
            });
        }
        None => {
            let result = render::render(input);
            s.editor.is_exporting = false;
            done(s, result, tx);
        }
    }
}

/// Copies the result to the clipboard (PNG and TIFF). Counts as exported right away, so closing
/// just after ⌘C doesn't ask; a failure takes that back. A crop being edited is applied first.
pub fn copy(s: &mut Clicke, tx: &mut Tx) { modes::settle_for_export(s, copy_now, tx) }

fn copy_now(s: &mut Clicke, tx: &mut Tx) {
    let Some(input) = begin_export(s, tx) else { return };
    let Some(session) = &mut s.editor.session else { return };
    let previously = session.exported().cloned();
    session.mark_exported();
    let exported = session.doc.clone();
    tx.set_document_edited(false);
    render_then(
        s,
        input,
        move |s, result, tx| {
            let result = result.and_then(|image| if clicke_mac::pasteboard::write_image(&image) { Ok(()) } else { Err(ExportError::PasteboardRefused) });
            match result {
                Ok(()) => toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill")),
                Err(error) => {
                    if let Some(session) = &mut s.editor.session
                        && session.exported() == Some(&exported)
                    {
                        session.set_exported(previously);
                    }
                    tx.set_document_edited(has_unexported_changes(s));
                    present_error(s, tx, error, "The image couldn’t be copied.");
                }
            }
        },
        tx,
    );
}

/// Shows a Save panel and writes the result in the chosen format (a crop being edited is
/// applied first).
pub fn save(s: &mut Clicke, tx: &mut Tx) { modes::settle_for_export(s, |s, tx| save_then(s, tx, |_, _, _| {}), tx) }

/// [`save`], then `done` with whether the file was written (`false`: cancelled or failed).
pub fn save_then(s: &mut Clicke, tx: &mut Tx, done: impl FnOnce(&mut Clicke, bool, &mut Tx) + Send + 'static) {
    if s.editor.session.as_ref().is_none_or(|session| session.doc.items.is_empty()) || s.editor.is_exporting {
        return done(s, false, tx);
    }
    let (format, quality) = render::saved_format();
    let name = render::document_name(s.editor.document_date);
    // The format pop-up of the panel: the saved format first.
    let formats = if format == ExportFormat::Jpeg { [ExportFormat::Jpeg, ExportFormat::Png] } else { [ExportFormat::Png, ExportFormat::Jpeg] };
    let mut options = FileDialogOptions::new();
    options.file_name = Some(format!("{name}.{}", format.extension()));
    for f in formats {
        options = options.filter(f.title(), &[f.extension()]);
    }
    tx.save_file_with_filter(options, move |s: &mut Clicke, answer: SaveFileDialogResult, tx: &mut Tx| {
        let Ok(Some(choice)) = answer else { return done(s, false, tx) };
        let format = choice.filter_index.and_then(|i| formats.get(i).copied()).unwrap_or(format);
        if format != render::saved_format().0 {
            render::save_format(format);
        }
        let path = with_extension(choice.path, format);
        let Some(input) = begin_export(s, tx) else { return done(s, false, tx) };
        let exported = s.editor.session.as_ref().map(|session| session.doc.clone());
        render_then(
            s,
            input,
            move |s, result, tx| match result.and_then(|image| render::write(&image, &path, format, quality)) {
                Ok(()) => {
                    if let Some(session) = &mut s.editor.session {
                        session.set_exported(exported);
                    }
                    tx.set_document_edited(has_unexported_changes(s));
                    let folder = render::folder_display_name(&path);
                    toast::show(s, tx, Toast::success(trf("Saved to “%@”", &[&folder]), "checkmark.circle.fill"));
                    done(s, true, tx);
                }
                Err(error) => {
                    present_error(s, tx, error, "The image couldn’t be saved.");
                    done(s, false, tx);
                }
            },
            tx,
        );
    });
}

/// The path with the format's extension (the panel may leave the other one).
fn with_extension(path: PathBuf, format: ExportFormat) -> PathBuf {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let matches = match format {
        ExportFormat::Png => ext == "png",
        ExportFormat::Jpeg => ext == "jpg" || ext == "jpeg",
    };
    if matches { path } else { path.with_extension(format.extension()) }
}

// MARK: - Alerts

/// What to do with changes nobody exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangesAnswer {
    Save,
    Cancel,
    DontSave,
}

/// "Do you want to save the changes you made to this screenshot?" (blocking).
pub fn ask_about_changes() -> ChangesAnswer {
    let answer = MessageDialog::warning(tr("Do you want to save the changes you made to this screenshot?"))
        .detail(tr("Your changes will be lost if you don’t save or copy them."))
        .button(MessageButton::default_action(tr("Save…")))
        .button(MessageButton::cancel(tr("Cancel")))
        .button(MessageButton::destructive(tr("Don’t Save")))
        .show();
    match answer {
        Some(0) => ChangesAnswer::Save,
        Some(2) => ChangesAnswer::DontSave,
        _ => ChangesAnswer::Cancel,
    }
}

/// An alert on the editor, or a toast when its window isn't shown.
pub fn present_alert(s: &mut Clicke, tx: &mut Tx, message: &str, detail: Option<&str>) {
    let visible = s.handle.as_ref().is_some_and(|h| h.is_visible());
    if !visible {
        toast::show(s, tx, Toast::error(message.to_string()));
        return;
    }
    let mut dialog = MessageDialog::warning(message);
    if let Some(detail) = detail {
        dialog = dialog.detail(detail);
    }
    dialog.show();
}

pub(super) fn present_error(s: &mut Clicke, tx: &mut Tx, error: ExportError, message: &str) {
    if error == ExportError::TooLarge {
        return present_alert(s, tx, &tr("This image is too large to export."), None);
    }
    eprintln!("clické: {message} ({error:?})");
    let detail = error.description().map(tr);
    present_alert(s, tx, &tr(message), detail.as_deref());
}
