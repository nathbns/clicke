//! An editing session on a document: the selection, undo history, the style new layers get and
//! what was last exported (`ScreenshotEditorViewModel.swift`, minus the UI).
//!
//! Every change goes through [`Session::change`] (coalesced into the transaction in progress) or
//! [`Session::apply`] (an undo step of its own). The app commits the transaction in progress
//! after a short pause ([`Session::COMMIT_DELAY_MS`]) unless an interaction (a drag, a slider) is
//! in progress ([`Session::begin_interaction`]).

use std::sync::Arc;

use crate::style::{EditorLook, LayerStyle};

use super::{CanvasItem, CropSession, Document, EditorHistory, LayerImage};

#[derive(Clone, Debug)]
pub struct Session {
    pub doc: Document,
    pub selected: Option<u64>,
    /// A crop being edited (Crop mode): view state, applied as one undo step.
    pub crop: Option<CropSession>,
    history: EditorHistory<Document>,
    /// Style given to new layers: the last one edited in this editor.
    layer_style_template: LayerStyle,
    /// The document as last copied or saved (or as it opened).
    exported: Option<Document>,
    interaction_depth: u32,
}

impl Session {
    /// Changes are committed as an undo step after this pause without changes.
    pub const COMMIT_DELAY_MS: u64 = 600;

    /// A new document with `look`, and `images` as its first layers. The initial layers aren't an
    /// undoable change, nor an edit (the document counts as exported).
    pub fn new(look: &EditorLook, images: Vec<Arc<LayerImage>>) -> Session {
        let mut session = Session {
            doc: Document::new(look.canvas.clone()),
            selected: None,
            crop: None,
            history: EditorHistory::new(),
            layer_style_template: look.layer.clone(),
            exported: None,
            interaction_depth: 0,
        };
        for image in images {
            session.add_initial_layer(image);
        }
        session.exported = Some(session.doc.clone());
        session
    }

    pub fn history(&self) -> &EditorHistory<Document> { &self.history }

    pub fn layer_style_template(&self) -> &LayerStyle { &self.layer_style_template }

    pub fn selected_item(&self) -> Option<&CanvasItem> { self.selected.and_then(|id| self.doc.item(id)) }

    /// The layer commands apply to: the selected one, else the front-most.
    pub fn target_item(&self) -> Option<&CanvasItem> { self.selected_item().or_else(|| self.doc.top_item()) }

    // MARK: Changes

    /// Changes the document as part of the transaction in progress (the caller schedules the
    /// commit). Returns what `change` returned.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut Document, &mut Option<u64>) -> T) -> T {
        let before = self.doc.clone();
        let out = change(&mut self.doc, &mut self.selected);
        if self.doc != before {
            self.history.will_change(&before);
            if let Some(style) = self.selected_item().map(|i| i.style.clone())
                && style != self.layer_style_template
            {
                self.layer_style_template = style;
            }
        }
        out
    }

    /// Makes `change` a single undo step of its own (the edit in progress is committed first).
    pub fn apply<T>(&mut self, change: impl FnOnce(&mut Document, &mut Option<u64>) -> T) -> T {
        self.commit();
        let out = self.change(change);
        self.commit();
        out
    }

    /// Ends the undo step in progress, if any. Returns whether a step was added.
    pub fn commit(&mut self) -> bool { self.history.commit(&self.doc) }

    /// Marks the start of a continuous edit (slider or canvas drag): it becomes a single undo step.
    pub fn begin_interaction(&mut self) { self.interaction_depth += 1; }

    /// Ends a continuous edit; the last one commits.
    pub fn end_interaction(&mut self) {
        self.interaction_depth = self.interaction_depth.saturating_sub(1);
        if self.interaction_depth == 0 {
            self.commit();
        }
    }

    pub fn is_interacting(&self) -> bool { self.interaction_depth > 0 }

    // MARK: Undo

    pub fn can_undo(&self) -> bool { self.history.can_undo() || self.crop.is_some() }

    pub fn can_redo(&self) -> bool { self.history.can_redo() }

    /// Undoes the last step (while cropping, throws the crop away). Returns `false` when there's
    /// nothing to undo (the app beeps).
    pub fn undo(&mut self) -> bool {
        if self.crop.take().is_some() {
            return true;
        }
        self.interaction_depth = 0;
        let current = self.doc.clone();
        match self.history.undo(&current) {
            Some(previous) => {
                self.restore(previous);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        self.crop = None;
        self.interaction_depth = 0;
        let current = self.doc.clone();
        match self.history.redo(&current) {
            Some(next) => {
                self.restore(next);
                true
            }
            None => false,
        }
    }

    fn restore(&mut self, doc: Document) {
        self.doc = doc;
        if let Some(id) = self.selected
            && self.doc.item(id).is_none()
        {
            self.selected = self.doc.top_item().map(|i| i.id);
        }
        if let Some(style) = self.selected_item().map(|i| i.style.clone()) {
            self.layer_style_template = style;
        }
    }

    // MARK: Layers

    /// Adds an image as a new, selected layer with the style of the last edited layer (an
    /// undoable change).
    pub fn add_layer(&mut self, image: Arc<LayerImage>) -> u64 {
        let style = self.layer_style_template.clone();
        self.change(|doc, selected| {
            let id = doc.add_layer(image, style);
            *selected = Some(id);
            id
        })
    }

    /// Adds one of the images the editor opened with: not undoable, and not an edit if the
    /// document was exported.
    pub fn add_initial_layer(&mut self, image: Arc<LayerImage>) -> u64 {
        let was_exported = !self.has_unexported_changes();
        let style = self.layer_style_template.clone();
        let id = self.doc.add_layer(image, style);
        self.selected = Some(id);
        if was_exported {
            self.mark_exported();
        }
        id
    }

    /// The selected layer can be deleted (the last layer can't).
    pub fn can_delete_selection(&self) -> bool { self.doc.items.len() > 1 && self.selected_item().is_some() }

    pub fn remove_selected(&mut self) {
        let Some(id) = self.selected.filter(|_| self.can_delete_selection()) else { return };
        if self.crop.as_ref().is_some_and(|c| c.item_id == id) {
            self.crop = None;
        }
        self.change(|doc, selected| {
            doc.remove_layer(id);
            *selected = doc.top_item().map(|i| i.id);
        });
    }

    /// Restores the look a capture opens with (canvas and every layer).
    pub fn reset_style(&mut self, look: &EditorLook) {
        self.change(|doc, _| doc.reset_style(look));
        self.layer_style_template = look.layer.clone();
        self.commit();
    }

    // MARK: Exports

    /// Whether the document changed since it was last copied or saved (a crop being edited counts).
    pub fn has_unexported_changes(&self) -> bool {
        !self.doc.items.is_empty() && (self.exported.as_ref() != Some(&self.doc) || self.crop.as_ref().is_some_and(CropSession::has_changes))
    }

    /// The current document counts as exported.
    pub fn mark_exported(&mut self) { self.exported = Some(self.doc.clone()); }

    /// Sets what counts as exported (a copy that failed puts the previous one back).
    pub fn set_exported(&mut self, exported: Option<Document>) { self.exported = exported; }

    pub fn exported(&self) -> Option<&Document> { self.exported.as_ref() }

    /// The user chose "Don’t Save": the editor can close without asking again.
    pub fn discard_changes(&mut self) {
        self.crop = None;
        self.mark_exported();
    }

    // MARK: Crop

    /// Applies the crop being edited, as one undo step.
    pub fn apply_crop(&mut self) {
        let Some(session) = self.crop.take() else { return };
        let crop = session.crop();
        self.apply(|doc, _| {
            if let Some(item) = doc.item_mut(session.item_id) {
                item.crop = crop;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::LayerCrop;
    use crate::image::Bitmap;
    use crate::style::Mockup;

    fn image() -> Arc<LayerImage> { Arc::new(LayerImage::new(Bitmap::new(20, 10, 1.0, vec![9u8; 800]).unwrap())) }

    #[test]
    fn opening_is_not_an_edit() {
        let mut s = Session::new(&EditorLook::default_look(false), vec![image()]);
        assert!(!s.has_unexported_changes());
        assert!(!s.can_undo());
        assert!(s.selected.is_some());
        s.change(|doc, _| doc.config.padding = 10.0);
        assert!(s.has_unexported_changes());
        s.mark_exported();
        assert!(!s.has_unexported_changes());
        // An empty document never asks.
        let empty = Session::new(&EditorLook::default_look(false), vec![]);
        assert!(!empty.has_unexported_changes());
    }

    #[test]
    fn changes_undo_and_redo() {
        let mut s = Session::new(&EditorLook::default_look(false), vec![image()]);
        let id = s.selected.unwrap();
        s.begin_interaction();
        s.change(|doc, _| doc.set_offset(id, [5.0, 0.0]));
        s.change(|doc, _| doc.set_offset(id, [9.0, 0.0]));
        s.end_interaction();
        assert_eq!(s.history().undo_count(), 1);
        assert!(s.undo());
        assert_eq!(s.doc.item(id).unwrap().offset, [0.0, 0.0]);
        assert!(s.redo());
        assert_eq!(s.doc.item(id).unwrap().offset, [9.0, 0.0]);
        assert!(!s.redo());
    }

    #[test]
    fn new_layers_take_the_last_edited_style() {
        let mut s = Session::new(&EditorLook::default_look(false), vec![image()]);
        let first = s.selected.unwrap();
        s.apply(|doc, _| doc.item_mut(first).unwrap().style.mockup = Mockup::Glass);
        let second = s.add_layer(image());
        assert_eq!(s.doc.item(second).unwrap().style.mockup, Mockup::Glass);
        assert_eq!(s.selected, Some(second));
        s.commit();
        s.remove_selected();
        assert_eq!(s.selected, Some(first));
        s.remove_selected();
        assert_eq!(s.doc.items.len(), 1, "the last layer stays");
        // Undoing the removal brings the layer back; the selection follows what exists.
        s.commit();
        assert!(s.undo());
        assert_eq!(s.doc.items.len(), 2);
    }

    #[test]
    fn crop_is_one_undo_step_and_undo_cancels_it() {
        let mut s = Session::new(&EditorLook::default_look(false), vec![image()]);
        let id = s.selected.unwrap();
        s.crop = Some(CropSession::new(id, [20.0, 10.0], LayerCrop::FULL, None));
        s.crop.as_mut().unwrap().pixel_rect = [0.0, 0.0, 10.0, 10.0];
        assert!(s.has_unexported_changes());
        assert!(s.undo());
        assert!(s.crop.is_none());
        assert!(!s.has_unexported_changes());
        s.crop = Some(CropSession::new(id, [20.0, 10.0], LayerCrop::FULL, None));
        s.crop.as_mut().unwrap().pixel_rect = [0.0, 0.0, 10.0, 10.0];
        s.apply_crop();
        assert_eq!(s.doc.item(id).unwrap().image_size(), [10.0, 10.0]);
        assert_eq!(s.history().undo_count(), 1);
    }
}
