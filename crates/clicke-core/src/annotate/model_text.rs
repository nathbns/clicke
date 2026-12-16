//! Text editing and typography of [`AnnotationModel`] (`AnnotationEditorModel+Typography.swift`):
//! the text field's lifecycle, presets, fonts, sizes, decorations, spacing, colors and effects.

use std::collections::HashSet;

use super::color::AnnotationColor;
use super::model::{AnnotationModel, fit};
use super::object::{AnnotationId, AnnotationKind};
use super::text;
use super::tool::AnnotationTool;
use super::typography::{AnnotationTypography, BackgroundShape, FontFamily, FontWeight, TextAlignment, TextCase, TextEffect, TextPreset};

impl AnnotationModel {
    // MARK: Text Editing

    /// Starts editing a text annotation (one undo step for all the typing).
    pub fn begin_text_editing(&mut self, id: AnnotationId) {
        if !self.document.object(id).is_some_and(|o| o.kind == AnnotationKind::Text) {
            return;
        }
        if self.editing_text_id != Some(id) {
            self.end_text_editing();
        }
        self.flush_pending_commit();
        self.history.begin(&self.document.objects);
        self.editing_text_id = Some(id);
        self.set_selection(HashSet::from([id]));
    }

    /// The text field changed.
    pub fn update_editing_text(&mut self, text: &str) {
        let Some(id) = self.editing_text_id else { return };
        let Some(mut object) = self.document.object(id).cloned() else { return };
        object.text = text.to_string();
        fit(&mut object);
        let mut copy = self.document.clone();
        copy.update(object);
        self.set_objects(copy.objects);
    }

    /// Ends editing: an empty text is removed.
    pub fn end_text_editing(&mut self) {
        let Some(id) = self.editing_text_id.take() else { return };
        if self.document.object(id).is_some_and(|o| o.text.trim().is_empty()) {
            let mut copy = self.document.clone();
            copy.remove(&HashSet::from([id]));
            self.set_objects(copy.objects);
            let mut selection = self.selection.clone();
            selection.remove(&id);
            self.set_selection(selection);
        }
        self.commit();
    }

    // MARK: Typography

    /// Changes the typography of the texts the style applies to (other annotations of a mixed
    /// selection keep theirs).
    pub fn update_typography(&mut self, coalescing: bool, body: impl Fn(&mut AnnotationTypography)) {
        self.update_style(coalescing, |style, tool| {
            if tool == AnnotationTool::Text {
                body(&mut style.typography);
            }
        });
    }

    /// A look of the Text Styles gallery (the texts keep their color, size and alignment).
    pub fn set_text_preset(&mut self, preset: TextPreset) {
        self.update_style(false, |style, tool| {
            if tool == AnnotationTool::Text {
                *style = preset.applied(style);
            }
        });
    }

    /// A font family; the weight moves to the family's nearest.
    pub fn set_font_family(&mut self, family: FontFamily) {
        let weights = text::available_weights(&family);
        self.update_typography(false, |typography| {
            typography.family = family.clone();
            if !weights.is_empty() && !weights.contains(&typography.weight) {
                let current = typography.weight.value();
                if let Some(nearest) = weights.iter().min_by(|a, b| (a.value() - current).abs().total_cmp(&(b.value() - current).abs())) {
                    typography.weight = *nearest;
                }
            }
        });
        self.remember_font(family);
    }

    pub fn set_font_weight(&mut self, weight: FontWeight) { self.update_typography(false, |t| t.weight = weight); }

    /// The text size, in points (the image's: the style unit applies). `coalescing`: a slider
    /// sends a stream: one undo step.
    pub fn set_text_size(&mut self, points: f64, coalescing: bool) {
        if !points.is_finite() {
            return;
        }
        let range = AnnotationTool::Text.size_range();
        let size = points.clamp(range.0, range.1) * self.style_unit;
        self.update_style(coalescing, |style, tool| {
            if tool == AnnotationTool::Text {
                style.size = size;
            }
        });
    }

    pub fn set_italic(&mut self, on: bool) { self.update_typography(false, |t| t.is_italic = on); }
    pub fn set_underlined(&mut self, on: bool) { self.update_typography(false, |t| t.is_underlined = on); }
    pub fn set_struck_through(&mut self, on: bool) { self.update_typography(false, |t| t.is_struck_through = on); }
    pub fn set_text_case(&mut self, text_case: TextCase) { self.update_typography(false, |t| t.text_case = text_case); }
    pub fn set_text_alignment(&mut self, alignment: TextAlignment) { self.update_typography(false, |t| t.alignment = alignment); }

    /// `coalescing`: a slider sends a stream: one undo step.
    pub fn set_letter_spacing(&mut self, spacing: f64, coalescing: bool) {
        let (low, high) = AnnotationTypography::LETTER_SPACING_RANGE;
        self.update_typography(coalescing, |t| t.letter_spacing = spacing.clamp(low, high));
    }

    /// `coalescing`: a slider sends a stream: one undo step.
    pub fn set_line_height(&mut self, line_height: f64, coalescing: bool) {
        let (low, high) = AnnotationTypography::LINE_HEIGHT_RANGE;
        self.update_typography(coalescing, |t| t.line_height = line_height.clamp(low, high));
    }

    /// The text's own color (`None`: automatic, from the annotation's color).
    pub fn set_text_color(&mut self, color: Option<AnnotationColor>, coalescing: bool) {
        self.update_typography(coalescing, |t| t.text_color = color);
        if let Some(color) = color.filter(|c| !AnnotationColor::PALETTE.contains(c)) {
            self.remember_custom_color(color);
        }
    }

    /// An effect, with its usual size and opacity and an automatic color.
    pub fn set_text_effect(&mut self, effect: TextEffect) {
        self.update_typography(false, |t| {
            if t.effect != effect {
                t.effect = effect;
                t.effect_amount = effect.default_amount();
                t.effect_opacity = effect.default_opacity();
                t.effect_color = None;
            }
        });
    }

    /// The effect's color (`None`: automatic).
    pub fn set_text_effect_color(&mut self, color: Option<AnnotationColor>, coalescing: bool) {
        self.update_typography(coalescing, |t| t.effect_color = color);
        if let Some(color) = color.filter(|c| !AnnotationColor::PALETTE.contains(c)) {
            self.remember_custom_color(color);
        }
    }

    pub fn set_text_effect_amount(&mut self, amount: f64, coalescing: bool) { self.update_typography(coalescing, |t| t.effect_amount = amount.clamp(0.0, 1.0)); }
    pub fn set_text_effect_opacity(&mut self, opacity: f64, coalescing: bool) { self.update_typography(coalescing, |t| t.effect_opacity = opacity.clamp(0.0, 1.0)); }
    pub fn set_text_background_shape(&mut self, shape: BackgroundShape) { self.update_typography(false, |t| t.background_shape = shape); }
}
