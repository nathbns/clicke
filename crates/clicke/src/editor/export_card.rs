//! The export row at the bottom of the inspector (`ExportFooter` in `EditorInspectorView.swift`),
//! under a hairline: a thumbnail of the result to drag into Finder, Mail or Messages, its pixel
//! size and format.
//!
//! The thumbnail is rendered off the UI thread a moment after the document stops changing, and
//! kept until the next change. A drag promises the file "Clické 2026-12-14 at 09.41.07.png":
//! the full export is rendered and written where it's dropped, then the work counts as exported.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use clicke_core::document::Document;
use rune::{Cursor, DragItem, DragOutcome, El, Pixels, SurfaceFit, Tx, col, el, row, text};

use super::inspector::controls::{BODY_MEDIUM, Ink, MONO, PADDING};
use super::render::{self, ExportInput};
use crate::app::Clicke;
use crate::i18n::tr_app as tr;

/// Longest side of the rendered thumbnail, in pixels.
const THUMBNAIL_PIXELS: f64 = 320.0;
/// Size of the thumbnail in the card.
const THUMBNAIL_SIZE: [f32; 2] = [72.0, 46.0];
/// How long the document must stay unchanged before the thumbnail is rendered again.
const DEBOUNCE: Duration = Duration::from_millis(250);

/// The card's state (`s.editor.studio.export_card`).
#[derive(Default)]
pub struct ExportCard {
    thumbnail: RefCell<Thumbnail>,
    /// The document as it was when a drag started (it counts as exported once dropped).
    dragged: Option<Document>,
    pub is_dragging: bool,
}

#[derive(Default)]
struct Thumbnail {
    /// The document the thumbnail shows, and the picture.
    shown: Option<(Document, Pixels)>,
    /// The document being rendered.
    pending: Option<Document>,
    /// Bumped by each request: a render that waited past a newer request is skipped.
    generation: Arc<AtomicU64>,
}

impl ExportCard {
    /// The thumbnail of `doc` (the last one until the new one is rendered); starts rendering it
    /// if needed.
    fn thumbnail(&self, s: &Clicke, doc: &Document) -> Option<Pixels> {
        let mut this = self.thumbnail.borrow_mut();
        let current = this.shown.as_ref().is_some_and(|(d, _)| d == doc);
        if !current && this.pending.as_ref() != Some(doc) {
            this.pending = Some(doc.clone());
            let input = ExportInput::new(doc, || s.editor.desktop_picture(), clicke_mac::wallpaper::system_is_dark());
            let doc = doc.clone();
            match super::worker_handle(s).cloned() {
                Some(handle) => {
                    let generation = this.generation.fetch_add(1, Ordering::SeqCst) + 1;
                    let latest = this.generation.clone();
                    let _ = rune::task::spawn_after("clicke-export-thumbnail", DEBOUNCE, move || {
                        // The document changed again meanwhile: only the last one is rendered.
                        if latest.load(Ordering::SeqCst) != generation {
                            return;
                        }
                        let image = render::render_scaled(input, THUMBNAIL_PIXELS).ok();
                        handle.update(move |s, _| s.editor.studio.export_card.finish(doc, image));
                    });
                }
                None => {
                    let image = render::render_scaled(input, THUMBNAIL_PIXELS).ok();
                    drop(this);
                    self.finish(doc, image);
                    return self.thumbnail.borrow().shown.as_ref().map(|(_, p)| p.clone());
                }
            }
        }
        this.shown.as_ref().map(|(_, p)| p.clone())
    }

    fn finish(&self, doc: Document, image: Option<clicke_core::image::Bitmap>) {
        let mut this = self.thumbnail.borrow_mut();
        if this.pending.as_ref() == Some(&doc) {
            this.pending = None;
        }
        if let Some(image) = image {
            this.shown = Some((doc, super::canvas::pixels_of(&image)));
        }
    }

    /// Forgets the thumbnail (the document was closed).
    pub fn clear(&mut self) {
        *self.thumbnail.borrow_mut() = Thumbnail::default();
        self.dragged = None;
        self.is_dragging = false;
    }
}

/// The card: a draggable thumbnail, "Drag to Export" and "2400 × 1350 px · PNG".
pub fn view(s: &Clicke, ink: &Ink) -> Option<El> {
    let session = s.editor.session.as_ref()?;
    let doc = &session.doc;
    if doc.items.is_empty() {
        return None;
    }
    let card = &s.editor.studio.export_card;
    let (format, _) = render::saved_format();
    let detail = format!("{} · {}", doc.geometry().pixel_size_description(), format.title());
    let [tw, th] = THUMBNAIL_SIZE;
    let mut thumbnail = el().key("export-thumbnail").size(tw, th).radius(4.0).clip_rounded(4.0).fill(ink.tile);
    if let Some(pixels) = card.thumbnail(s, doc) {
        thumbnail = thumbnail.child(el().w_full().h_full().pixels_fit(&pixels, SurfaceFit::Fit));
    }
    let thumbnail = thumbnail
        .child(el().absolute(0.0, 0.0).w_full().h_full().radius(4.0).border(1.0, ink.border).inert())
        .opacity(if card.is_dragging { 0.4 } else { 1.0 })
        .cursor(Cursor::Grab)
        .role("image")
        .label(tr("Drag to Export"))
        .help(tr("Drag the image to Finder, Mail, Messages or any other app"))
        .drag_out(drag_item)
        .on_drag_start(|s: &mut Clicke, _: &mut Tx| {
            let card = &mut s.editor.studio.export_card;
            card.is_dragging = true;
            card.dragged = s.editor.session.as_ref().map(|session| session.doc.clone());
        })
        .on_drag_end(|s: &mut Clicke, outcome: DragOutcome, tx: &mut Tx| {
            let card = &mut s.editor.studio.export_card;
            card.is_dragging = false;
            let dragged = card.dragged.take();
            if matches!(outcome, DragOutcome::Copied | DragOutcome::Moved | DragOutcome::Linked)
                && let Some(session) = &mut s.editor.session
            {
                session.set_exported(dragged);
                tx.set_document_edited(super::has_unexported_changes(s));
            }
        });
    let labels = col()
        .gap(3.0)
        .shrink()
        .child(text(tr("Drag to Export")).font(BODY_MEDIUM).color(ink.label).nowrap())
        .child(text(detail).font(MONO).color(ink.secondary).truncate());
    Some(
        row().key("export-card")
            .w_full()
            .px(PADDING)
            .py(12.0)
            .gap(12.0)
            .items_center()
            .border_sides([1.0, 0.0, 0.0, 0.0], ink.separator)
            .child(thumbnail)
            .child(labels),
    )
}

/// What the thumbnail drags: the full export as a promised file, rendered once dropped.
fn drag_item(s: &Clicke) -> Option<DragItem> {
    let session = s.editor.session.as_ref()?;
    if session.doc.items.is_empty() || !session.doc.geometry().is_within_export_limits() {
        return None;
    }
    let (format, quality) = render::saved_format();
    let name = format!("{}.{}", render::document_name(s.editor.document_date), format.extension());
    let input = ExportInput::new(&session.doc, || s.editor.desktop_picture(), clicke_mac::wallpaper::system_is_dark());
    Some(DragItem::new().promise(name, move |path| {
        let image = render::render(input).map_err(|e| std::io::Error::other(format!("{e:?}")))?;
        render::write(&image, path, format, quality).map_err(|e| std::io::Error::other(format!("{e:?}")))
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_thumbnail_fits_its_tile() {
        assert!(super::THUMBNAIL_PIXELS >= (super::THUMBNAIL_SIZE[0] * 2.0) as f64);
    }
}
