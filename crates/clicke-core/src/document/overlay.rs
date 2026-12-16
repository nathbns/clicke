//! A mode's work over the whole image (`EditorCanvasOverlay.swift`): Annotate's objects kept in
//! the document, so they're undone, redone, exported and edited again like the layers. The
//! editor never reads them: Annotate draws them over the composition, on the canvas and in every
//! export.
//!
//! **Alignment.** The objects are in the points of the canvas they were made on
//! (`canvas_size`, origin at the top left). When the canvas changes afterwards, the overlay stays
//! anchored to the canvas's center and scales with its content ([`OverlayFrame`]): a new
//! background or more padding leaves it where it was around the center; a canvas size (a preset)
//! scales it with the layers; moving a layer by hand doesn't move it.
//!
//! Swift keeps an opaque JSON payload (`{"version": 1, "document": AnnotationDocument}`); here
//! the payload is the parsed objects, and [`CanvasOverlay::payload_json`] writes Swift's shape.

use std::sync::Arc;

use serde_json::{Value, json};

use super::geometry::{CanvasGeometry, reference_item};
use super::modes::ModeId;
use super::{CanvasItem, Document};
use crate::annotate::object::{AnnotationDocument, AnnotationKind, AnnotationObject};
use crate::image::Bitmap;

/// Annotations over the whole image.
#[derive(Clone, Debug)]
pub struct CanvasOverlay {
    /// The mode that made it and edits it.
    pub mode: ModeId,
    /// In the points of a canvas of `canvas_size`, back to front.
    pub objects: Arc<Vec<AnnotationObject>>,
    /// The canvas the objects' coordinates describe, in its points.
    pub canvas_size: [f64; 2],
    /// That canvas's content scale ([`OverlayFrame::content_scale`]).
    pub content_scale: f64,
    /// The composition under the objects when they were applied (covering `canvas_size`), for
    /// those that read the pixels under them: hidden areas and magnifiers. `None` when none do.
    pub backdrop: Option<Arc<Bitmap>>,
}

impl PartialEq for CanvasOverlay {
    fn eq(&self, other: &CanvasOverlay) -> bool {
        let same_backdrop = match (&self.backdrop, &other.backdrop) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self.mode == other.mode
            && (Arc::ptr_eq(&self.objects, &other.objects) || self.objects == other.objects)
            && self.canvas_size == other.canvas_size
            && self.content_scale == other.content_scale
            && same_backdrop
    }
}

/// Where an overlay goes on a canvas (`EditorCanvasOverlay.Placement`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Canvas points per overlay point.
    pub scale: f64,
    /// Overlay point `p` is at `p × scale + offset` on the canvas.
    pub offset: [f64; 2],
    /// The canvas, in overlay coordinates (what's visible of the overlay): x, y, width, height.
    pub canvas_rect: [f64; 4],
}

impl Placement {
    /// The overlay on the canvas it was made on.
    pub fn identity(canvas_size: [f64; 2]) -> Placement { Placement { scale: 1.0, offset: [0.0, 0.0], canvas_rect: [0.0, 0.0, canvas_size[0], canvas_size[1]] } }

    /// An overlay point on the canvas.
    pub fn point(&self, p: [f64; 2]) -> [f64; 2] { [p[0] * self.scale + self.offset[0], p[1] * self.scale + self.offset[1]] }
}

/// What an overlay is aligned to (`CanvasOverlayFrame`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayFrame {
    /// In canvas points.
    pub canvas_size: [f64; 2],
    /// Canvas points per layer point of the largest layer, its own scale (the user's resizing)
    /// left out: 1 for an automatic canvas; for a preset, the factor that fits the largest layer.
    pub content_scale: f64,
}

impl OverlayFrame {
    pub fn new(geometry: &CanvasGeometry, items: &[CanvasItem]) -> OverlayFrame {
        let content_scale = reference_item(items).map_or(1.0, |reference| geometry.layer_scale(reference) / (reference.scale.max(1.0) / 100.0));
        OverlayFrame { canvas_size: geometry.canvas_size, content_scale }
    }

    pub fn of(doc: &Document) -> OverlayFrame { OverlayFrame::new(&doc.geometry(), &doc.items) }
}

impl CanvasOverlay {
    /// How far the content scale may change before the overlay stops following it (a canvas a
    /// hundred times smaller is a mistake to survive, not to follow).
    pub const SCALE_RANGE: (f64, f64) = (0.05, 20.0);

    /// Annotate's overlay of `objects`.
    pub fn annotations(objects: Vec<AnnotationObject>, canvas_size: [f64; 2], content_scale: f64) -> CanvasOverlay {
        CanvasOverlay { mode: ModeId::ANNOTATE, objects: Arc::new(objects), canvas_size, content_scale, backdrop: None }
    }

    /// Where the overlay goes on `frame`'s canvas: anchored to its center, scaled by how much
    /// its content scale changed.
    pub fn placement(&self, frame: &OverlayFrame) -> Placement {
        let ratio = if self.content_scale > 0.0 && frame.content_scale > 0.0 { frame.content_scale / self.content_scale } else { 1.0 };
        let scale = ratio.clamp(Self::SCALE_RANGE.0, Self::SCALE_RANGE.1);
        let offset = [frame.canvas_size[0] / 2.0 - self.canvas_size[0] / 2.0 * scale, frame.canvas_size[1] / 2.0 - self.canvas_size[1] / 2.0 * scale];
        let visible = [frame.canvas_size[0] / scale, frame.canvas_size[1] / scale];
        let canvas_rect = [self.canvas_size[0] / 2.0 - visible[0] / 2.0, self.canvas_size[1] / 2.0 - visible[1] / 2.0, visible[0], visible[1]];
        Placement { scale, offset, canvas_rect }
    }

    /// Whether the objects read the pixels under them (`AnnotationCanvasOverlay.samplesBackdrop`;
    /// the highlighter multiplies, which the renderer does over whatever is under it).
    pub fn samples_backdrop(objects: &[AnnotationObject]) -> bool { objects.iter().any(|o| matches!(o.kind, AnnotationKind::Censor | AnnotationKind::Magnifier)) }

    /// Swift's payload: `{"version": 1, "document": {"canvasSize", "objects"}}`.
    pub fn payload_json(&self) -> Value { json!({ "version": 1, "document": AnnotationDocument::new(self.canvas_size, self.objects.to_vec()).to_json() }) }

    /// The objects of a Swift payload (or of a bare `AnnotationDocument`).
    pub fn document_from_json(value: &Value) -> Option<AnnotationDocument> { AnnotationDocument::from_json(value.get("document").unwrap_or(value)) }
}

impl Document {
    /// The overlay `mode` made, if any.
    pub fn overlay(&self, mode: ModeId) -> Option<&CanvasOverlay> { self.overlays.iter().find(|o| o.mode == mode) }

    /// Puts `overlay` in place of `mode`'s (`None` removes it).
    pub fn set_overlay(&mut self, mode: ModeId, overlay: Option<CanvasOverlay>) {
        match (self.overlays.iter().position(|o| o.mode == mode), overlay) {
            (Some(index), Some(overlay)) => self.overlays[index] = overlay,
            (Some(index), None) => {
                self.overlays.remove(index);
            }
            (None, Some(overlay)) => self.overlays.push(overlay),
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::geometry::Rect;
    use crate::annotate::object::AnnotationShape;
    use crate::annotate::style::AnnotationStyle;

    fn overlay(canvas: [f64; 2], content_scale: f64) -> CanvasOverlay { CanvasOverlay::annotations(Vec::new(), canvas, content_scale) }

    #[test]
    fn an_overlay_on_its_own_canvas_is_in_place() {
        let o = overlay([300.0, 200.0], 1.0);
        let placement = o.placement(&OverlayFrame { canvas_size: [300.0, 200.0], content_scale: 1.0 });
        assert_eq!(placement, Placement::identity([300.0, 200.0]));
    }

    #[test]
    fn more_padding_keeps_the_overlay_around_the_center() {
        let o = overlay([300.0, 200.0], 1.0);
        let placement = o.placement(&OverlayFrame { canvas_size: [400.0, 300.0], content_scale: 1.0 });
        assert_eq!(placement.scale, 1.0);
        assert_eq!(placement.point([150.0, 100.0]), [200.0, 150.0]);
        assert_eq!(placement.canvas_rect, [-50.0, -50.0, 400.0, 300.0]);
    }

    #[test]
    fn a_preset_scales_the_overlay_with_the_content_and_the_scale_is_bounded() {
        let o = overlay([300.0, 200.0], 1.0);
        let placement = o.placement(&OverlayFrame { canvas_size: [600.0, 400.0], content_scale: 2.0 });
        assert_eq!(placement.scale, 2.0);
        assert_eq!(placement.point([0.0, 0.0]), [0.0, 0.0]);
        assert_eq!(placement.canvas_rect, [0.0, 0.0, 300.0, 200.0]);
        assert_eq!(o.placement(&OverlayFrame { canvas_size: [10.0, 10.0], content_scale: 0.001 }).scale, 0.05);
    }

    #[test]
    fn the_document_holds_one_overlay_per_mode() {
        let mut doc = Document::new(crate::style::CanvasStyle::default());
        assert!(doc.overlay(ModeId::ANNOTATE).is_none());
        doc.set_overlay(ModeId::ANNOTATE, Some(overlay([10.0, 10.0], 1.0)));
        doc.set_overlay(ModeId::ANNOTATE, Some(overlay([20.0, 10.0], 1.0)));
        assert_eq!(doc.overlays.len(), 1);
        assert_eq!(doc.overlay(ModeId::ANNOTATE).map(|o| o.canvas_size), Some([20.0, 10.0]));
        doc.set_overlay(ModeId::ANNOTATE, None);
        assert!(doc.overlays.is_empty());
    }

    #[test]
    fn the_payload_round_trips_in_swifts_shape() {
        let rect = AnnotationObject::new(AnnotationKind::Rectangle, AnnotationShape::Box(Rect::new(1.0, 2.0, 30.0, 40.0)), AnnotationStyle::new(crate::annotate::color::AnnotationColor::RED, 4.0));
        let o = CanvasOverlay::annotations(vec![rect.clone()], [300.0, 200.0], 1.0);
        let json = o.payload_json();
        assert_eq!(json["version"], 1);
        assert_eq!(json["document"]["canvasSize"], json!([300.0, 200.0]));
        let document = CanvasOverlay::document_from_json(&json).expect("a document");
        assert_eq!(document.objects, vec![rect]);
        assert!(CanvasOverlay::document_from_json(&json["document"]).is_some());
        assert!(!CanvasOverlay::samples_backdrop(&document.objects));
    }
}
