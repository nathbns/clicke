//! The state of an image being annotated (`AnnotationEditorModel.swift`): the document, the
//! selection, the tool and its style, undo, and every gesture as a small state machine fed with
//! image-point coordinates (so it's tested without a window).
//!
//! Bursts (nudges, `[` `]`, a color panel's stream) end after a pause, settings are written
//! after a pause and custom colors remembered once the picking pauses: the model says when a
//! pause should be timed ([`Timers`]) and the app calls [`AnnotationModel::fire`] when it's over.

use std::collections::{HashMap, HashSet};

use super::color::AnnotationColor;
use super::geometry::{self, AnnotationHandle, Point, Rect};
use super::highlighter::TextLine;
use super::history::AnnotationHistory;
use super::object::{AnnotationDocument, AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape, Arrangement, style_unit};
use super::settings::{AnnotateSettings, Changes};
use super::style::{AnnotationFill, AnnotationStyle, ArrowStyle, CensorMode, CounterStyle, SpotlightShape};
use super::text::TextLayout;
use super::tool::AnnotationTool;
use super::typography::FontFamily;

/// Keyboard modifiers that change a gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// 45° angles, squares and circles, proportional resizing, straight strokes.
    pub shift: bool,
    /// Draw or resize from the center; duplicate while moving.
    pub option: bool,
    pub command: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { shift: false, option: false, command: false };
    pub const SHIFT: Modifiers = Modifiers { shift: true, option: false, command: false };
    pub const OPTION: Modifiers = Modifiers { shift: false, option: true, command: false };

    pub fn is_empty(self) -> bool { !self.shift && !self.option && !self.command }
}

/// Distances that depend on the zoom, in image points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerMetrics {
    /// How far from a thin stroke a click still selects it.
    pub tolerance: f64,
    /// How far from a handle a click still grabs it.
    pub handle_radius: f64,
    /// How far the pointer must move before a press becomes a drag.
    pub drag_threshold: f64,
    /// Image points per screen point (1 / zoom).
    pub points_per_screen_point: f64,
}

impl Default for PointerMetrics {
    fn default() -> Self { PointerMetrics { tolerance: 5.0, handle_radius: 8.0, drag_threshold: 3.0, points_per_screen_point: 1.0 } }
}

impl PointerMetrics {
    pub fn for_zoom(zoom: f64) -> PointerMetrics {
        let unit = 1.0 / zoom.max(0.01);
        PointerMetrics { tolerance: 5.0 * unit, handle_radius: 8.0 * unit, drag_threshold: 3.0 * unit, points_per_screen_point: unit }
    }
}

/// What the canvas must do after a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerResult {
    None,
    /// Show the text field over this text annotation.
    EditText(AnnotationId),
}

/// Where the settings are remembered (`None` in tests: nowhere).
pub trait SettingsStore {
    fn load(&self) -> AnnotateSettings;
    fn save(&self, settings: &AnnotateSettings);
}

/// Pauses to time: each is a token; the app calls [`AnnotationModel::fire`] with it once the
/// pause is over (a newer token cancels the older).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timers {
    /// Ends a burst (700 ms).
    pub commit: Option<u64>,
    /// Writes the settings (400 ms).
    pub settings: Option<u64>,
    /// Remembers a custom color (700 ms).
    pub custom_color: Option<u64>,
}

/// Which pause ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    Commit,
    Settings,
    CustomColor,
}

impl Timer {
    pub fn delay_ms(self) -> u64 {
        match self {
            Timer::Commit | Timer::CustomColor => 700,
            Timer::Settings => 400,
        }
    }
}

// MARK: - Gestures

#[derive(Clone, Debug)]
pub enum Drag {
    Creating(Creation),
    Moving(Move),
    Resizing(Resize),
    Marquee(Marquee),
}

#[derive(Clone, Debug)]
pub struct Creation {
    pub id: AnnotationId,
    pub tool: AnnotationTool,
    pub anchor: Point,
    pub current: Point,
    /// The last pointer position (Space moves the shape by the difference).
    pub last: Point,
    /// Freehand points.
    pub points: Vec<Point>,
    pub modifiers: Modifiers,
    /// A curved arrow.
    pub curves: bool,
    /// The pointer has moved far enough to draw.
    pub is_started: bool,
}

#[derive(Clone, Debug)]
pub struct Move {
    pub start: Point,
    pub originals: HashMap<AnnotationId, AnnotationObject>,
    pub duplicates: bool,
    pub has_moved: bool,
    /// A text to edit if the press ends without moving.
    pub edits_on_click: Option<AnnotationId>,
}

#[derive(Clone, Debug)]
pub struct Resize {
    pub id: AnnotationId,
    pub handle: AnnotationHandle,
    pub original: AnnotationObject,
}

#[derive(Clone, Debug)]
pub struct Marquee {
    pub start: Point,
    pub current: Point,
    pub initial: HashSet<AnnotationId>,
}

// MARK: - Model

pub struct AnnotationModel {
    /// Multiplies default sizes on large images.
    pub style_unit: f64,
    pub(super) document: AnnotationDocument,
    /// The annotations as last copied, saved or applied.
    exported_objects: Vec<AnnotationObject>,
    /// Increases with every change of the document.
    pub revision: u64,
    pub(super) selection: HashSet<AnnotationId>,
    pub(super) tool: AnnotationTool,
    pub(super) settings: AnnotateSettings,
    store: Option<Box<dyn SettingsStore>>,
    settings_changes: Changes,
    /// The tool whose controls the inspector shows (the selection's, else the current tool's),
    /// and the style it shows.
    pub(super) style_tool: Option<AnnotationTool>,
    pub(super) style: AnnotationStyle,
    pub(super) history: AnnotationHistory,
    timers: Timers,
    next_token: u64,
    pending_custom_color: Option<AnnotationColor>,
    pub(super) editing_text_id: Option<AnnotationId>,
    /// The annotation under the pointer (outlined on the canvas).
    pub hovered_id: Option<AnnotationId>,
    pub metrics: PointerMetrics,
    pub(super) drag: Option<Drag>,
    pub(super) is_space_down: bool,
    /// The marquee being dragged, in image points.
    pub(super) marquee: Option<Rect>,
    /// The lines of text in the image (found in the background): highlights snap to them.
    pub text_lines: Vec<TextLine>,
}

impl AnnotationModel {
    /// A model for an image of `canvas_size` points, starting with `objects` (restored from the
    /// session cache); `store` remembers the tool styles (`None`: nowhere, for tests).
    pub fn new(canvas_size: [f64; 2], objects: Vec<AnnotationObject>, store: Option<Box<dyn SettingsStore>>) -> AnnotationModel {
        let settings = store.as_ref().map(|s| s.load()).unwrap_or_default();
        let mut model = AnnotationModel {
            style_unit: style_unit(canvas_size),
            exported_objects: objects.clone(),
            document: AnnotationDocument::new(canvas_size, objects),
            revision: 0,
            selection: HashSet::new(),
            tool: settings.last_tool,
            settings,
            store,
            settings_changes: Changes::default(),
            style_tool: None,
            style: AnnotationStyle::default(),
            history: AnnotationHistory::default(),
            timers: Timers::default(),
            next_token: 0,
            pending_custom_color: None,
            editing_text_id: None,
            hovered_id: None,
            metrics: PointerMetrics::default(),
            drag: None,
            is_space_down: false,
            marquee: None,
            text_lines: Vec::new(),
        };
        model.refresh_style_target();
        model
    }

    pub fn canvas_size(&self) -> [f64; 2] { self.document.canvas_size }
    pub fn document(&self) -> &AnnotationDocument { &self.document }
    pub fn objects(&self) -> &[AnnotationObject] { &self.document.objects }
    pub fn selection(&self) -> &HashSet<AnnotationId> { &self.selection }
    pub fn tool(&self) -> AnnotationTool { self.tool }
    pub fn settings(&self) -> &AnnotateSettings { &self.settings }
    pub fn style_tool(&self) -> Option<AnnotationTool> { self.style_tool }
    pub fn style(&self) -> &AnnotationStyle { &self.style }
    pub fn editing_text_id(&self) -> Option<AnnotationId> { self.editing_text_id }
    pub fn marquee(&self) -> Option<Rect> { self.marquee }
    pub fn drag(&self) -> Option<&Drag> { self.drag.as_ref() }
    pub fn timers(&self) -> Timers { self.timers }
    pub fn can_undo(&self) -> bool { self.history.can_undo() }
    pub fn can_redo(&self) -> bool { self.history.can_redo() }
    pub fn has_unexported_changes(&self) -> bool { self.document.objects != self.exported_objects }
    pub fn selected_objects(&self) -> Vec<AnnotationObject> { self.document.objects.iter().filter(|o| self.selection.contains(&o.id)).cloned().collect() }

    /// The single selected annotation, if exactly one is selected.
    pub fn single_selection(&self) -> Option<&AnnotationObject> {
        if self.selection.len() != 1 {
            return None;
        }
        let id = *self.selection.iter().next()?;
        self.document.object(id)
    }

    /// Changes the selection (the inspector follows).
    pub fn set_selection(&mut self, ids: HashSet<AnnotationId>) {
        if ids != self.selection {
            self.selection = ids;
            self.refresh_style_target();
        }
    }

    /// A copy, save or apply of `objects` was made.
    pub fn mark_exported(&mut self, objects: Vec<AnnotationObject>) { self.exported_objects = objects; }

    /// What changed between two object lists: the painted bounds of each annotation added,
    /// removed or changed, and of the magnifiers that enlarge any of it. `None` (everything)
    /// when the stacking order or a spotlight changed.
    pub fn changed_area(old: &[AnnotationObject], new: &[AnnotationObject]) -> Option<Rect> {
        let common: HashSet<AnnotationId> = old.iter().map(|o| o.id).filter(|id| new.iter().any(|n| n.id == *id)).collect();
        let order_old: Vec<AnnotationId> = old.iter().map(|o| o.id).filter(|id| common.contains(id)).collect();
        let order_new: Vec<AnnotationId> = new.iter().map(|o| o.id).filter(|id| common.contains(id)).collect();
        if order_old != order_new {
            return None;
        }
        let before: HashMap<AnnotationId, &AnnotationObject> = old.iter().map(|o| (o.id, o)).collect();
        let after: HashMap<AnnotationId, &AnnotationObject> = new.iter().map(|o| (o.id, o)).collect();
        let mut area = Rect::NULL;
        let all: HashSet<AnnotationId> = before.keys().chain(after.keys()).copied().collect();
        for id in all {
            let (b, a) = (before.get(&id), after.get(&id));
            if b == a {
                continue;
            }
            for object in [b, a].into_iter().flatten() {
                if object.kind == AnnotationKind::Spotlight {
                    return None;
                }
                area = area.union(geometry::painted_bounds(object));
            }
        }
        if area.is_null() {
            return Some(area);
        }
        // A loupe shows what's around its center, enlarged: it changes too, out to its edge.
        let mut loupes = Rect::NULL;
        for magnifier in new.iter().filter(|o| o.kind == AnnotationKind::Magnifier) {
            if geometry::magnified_area(magnifier).is_some_and(|m| m.intersects(area)) {
                loupes = loupes.union(geometry::painted_bounds(magnifier));
            }
        }
        Some(area.union(loupes))
    }

    // MARK: Changing the Document

    /// Replaces the objects (undo, redo, gestures). Keeps the selection to what still exists.
    pub(super) fn set_objects(&mut self, objects: Vec<AnnotationObject>) {
        if objects == self.document.objects {
            return;
        }
        self.document.objects = objects;
        self.revision += 1;
        let ids: HashSet<AnnotationId> = self.document.objects.iter().map(|o| o.id).collect();
        if !self.selection.is_subset(&ids) {
            self.selection.retain(|id| ids.contains(id));
        }
        if self.editing_text_id.is_some_and(|id| !ids.contains(&id)) {
            self.editing_text_id = None;
        }
        self.refresh_style_target();
    }

    /// Makes one change as one undo step.
    pub(super) fn change(&mut self, body: impl FnOnce(&mut AnnotationDocument)) {
        self.flush_pending_commit();
        self.history.begin(&self.document.objects);
        let mut copy = self.document.clone();
        body(&mut copy);
        self.set_objects(copy.objects);
        self.commit();
    }

    /// Makes a change that joins the transaction in progress (drags, typing, bursts).
    pub(super) fn update(&mut self, body: impl FnOnce(&mut AnnotationDocument)) {
        self.history.begin(&self.document.objects);
        let mut copy = self.document.clone();
        body(&mut copy);
        self.set_objects(copy.objects);
    }

    pub(super) fn commit(&mut self) { self.history.commit(&self.document.objects); }

    fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    /// Ends a burst (nudges, `[` `]`) after a short pause.
    pub(super) fn schedule_commit(&mut self) { self.timers.commit = Some(self.token()); }

    pub(super) fn flush_pending_commit(&mut self) {
        if self.timers.commit.take().is_none() {
            return;
        }
        if self.drag.is_none() && self.editing_text_id.is_none() {
            self.commit();
        }
    }

    /// A pause the model asked for is over.
    pub fn fire(&mut self, timer: Timer, token: u64) {
        match timer {
            Timer::Commit if self.timers.commit == Some(token) => self.flush_pending_commit(),
            Timer::Settings if self.timers.settings == Some(token) => self.save_settings_now(),
            Timer::CustomColor if self.timers.custom_color == Some(token) => {
                self.timers.custom_color = None;
                if let Some(color) = self.pending_custom_color.take() {
                    self.settings.remember_custom_color(color);
                    self.settings_changes.custom_colors.push(color);
                    self.save_settings();
                }
            }
            _ => {}
        }
    }

    // MARK: Undo

    /// `false` when there was nothing to undo (the app beeps).
    pub fn undo(&mut self) -> bool {
        self.end_text_editing();
        self.cancel_drag();
        self.flush_pending_commit();
        let Some(objects) = self.history.undo(&self.document.objects) else { return false };
        self.set_objects(objects);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_text_editing();
        self.cancel_drag();
        self.flush_pending_commit();
        let Some(objects) = self.history.redo(&self.document.objects) else { return false };
        self.set_objects(objects);
        true
    }

    // MARK: Tools

    pub fn select_tool(&mut self, tool: AnnotationTool) {
        self.end_text_editing();
        self.cancel_drag();
        self.tool = tool;
        if tool != AnnotationTool::Select {
            self.selection.clear();
        }
        self.settings.last_tool = tool;
        self.settings_changes.last_tool = true;
        self.save_settings();
        self.refresh_style_target();
    }

    /// The style a tool draws with in this document (sizes scaled for large images).
    pub fn drawing_style(&self, tool: AnnotationTool) -> AnnotationStyle {
        let mut style = self.settings.style(tool);
        style.size *= self.style_unit;
        style
    }

    /// Writes the settings after a short pause.
    fn save_settings(&mut self) {
        if self.store.is_some() {
            self.timers.settings = Some(self.token());
        }
    }

    /// Writes the settings at once (the mode is ending). Only what changed here is written over
    /// the stored settings; what another session saved meanwhile is kept, and used from now on.
    pub fn save_settings_now(&mut self) {
        self.timers.settings = None;
        let Some(store) = &self.store else { return };
        if self.settings_changes.is_empty() {
            return;
        }
        let merged = store.load().merging(&self.settings_changes, &self.settings);
        self.settings_changes = Changes::default();
        store.save(&merged);
        if merged != self.settings {
            self.settings = merged;
            self.refresh_style_target();
        }
    }

    pub(super) fn refresh_style_target(&mut self) {
        if let Some(first) = self.document.objects.iter().find(|o| self.selection.contains(&o.id)) {
            self.style_tool = Some(AnnotationTool::for_object(first));
            self.style = first.style.clone();
        } else if self.tool != AnnotationTool::Select {
            self.style_tool = Some(self.tool);
            self.style = self.drawing_style(self.tool);
        } else {
            self.style_tool = None;
        }
    }

    // MARK: Styles

    /// Changes the style of the selected annotations (one undo step) and the style their tool
    /// (or the current tool) draws with next. While typing, the text being typed changes.
    pub fn update_style(&mut self, coalescing: bool, body: impl Fn(&mut AnnotationStyle, AnnotationTool)) {
        if let Some(editing) = self.editing_text_id
            && let Some(mut object) = self.document.object(editing).cloned()
        {
            body(&mut object.style, AnnotationTool::Text);
            fit(&mut object);
            let style = object.style.clone();
            let mut copy = self.document.clone();
            copy.update(object);
            self.set_objects(copy.objects);
            self.remember(&style, AnnotationTool::Text);
            self.refresh_style_target();
            return;
        }
        let targets = self.selected_objects();
        if targets.is_empty() {
            if self.tool == AnnotationTool::Select {
                return;
            }
            let mut style = self.drawing_style(self.tool);
            body(&mut style, self.tool);
            self.remember(&style, self.tool);
        } else {
            let edit = |document: &mut AnnotationDocument| {
                for mut object in targets {
                    let tool = AnnotationTool::for_object(&object);
                    body(&mut object.style, tool);
                    fit(&mut object);
                    document.update(object);
                }
            };
            if coalescing {
                self.update(edit);
                self.schedule_commit();
            } else {
                self.change(edit);
            }
            if let Some(first) = self.document.objects.iter().find(|o| self.selection.contains(&o.id)).cloned() {
                self.remember(&first.style, AnnotationTool::for_object(&first));
            }
        }
        self.refresh_style_target();
    }

    /// Remembers a style for a tool, its size in the document's scale.
    fn remember(&mut self, style: &AnnotationStyle, tool: AnnotationTool) {
        let mut stored = style.clone();
        stored.size /= self.style_unit;
        self.settings.set_style(stored, tool);
        self.settings_changes.tools.insert(tool);
        if !AnnotationColor::PALETTE.contains(&style.color) && tool.uses_color() {
            self.remember_custom_color(style.color);
        }
        self.save_settings();
    }

    /// Keeps a custom color in the inspector once the user settles on it.
    pub fn remember_custom_color(&mut self, color: AnnotationColor) {
        self.pending_custom_color = Some(color);
        self.timers.custom_color = Some(self.token());
    }

    /// Puts a font first in the font picker's recent fonts.
    pub fn remember_font(&mut self, family: FontFamily) {
        self.settings.remember_font(family.clone());
        self.settings_changes.fonts.push(family);
        self.save_settings();
    }

    /// `coalescing`: a color panel sends a stream of colors: they're one undo step.
    pub fn set_color(&mut self, color: AnnotationColor, coalescing: bool) { self.update_style(coalescing, |s, _| s.color = color); }

    /// Small, medium or large for each annotation's tool.
    pub fn set_size_preset(&mut self, index: usize) {
        let unit = self.style_unit;
        self.update_style(false, |style, tool| {
            if let Some(size) = tool.size_presets().get(index) {
                style.size = size * unit;
            }
        });
    }

    /// `[` (smaller) and `]` (larger).
    pub fn adjust_size(&mut self, steps: i32) {
        let unit = self.style_unit;
        self.update_style(true, |style, tool| {
            let range = tool.size_range();
            if range.1 <= 0.0 {
                return;
            }
            let current = style.size / unit;
            let factor = 1.15f64.powi(steps);
            // Half points, and always at least half a point of change (small sizes too).
            let mut size = (current * factor * 2.0).round() / 2.0;
            if size == current {
                size += if steps > 0 { 0.5 } else { -0.5 };
            }
            style.size = size.clamp(range.0, range.1) * unit;
        });
    }

    /// Which preset (0, 1, 2) the shown style's size is, if any.
    pub fn size_preset_index(&self) -> Option<usize> {
        let tool = self.style_tool?;
        let size = self.style.size / self.style_unit;
        tool.size_presets().iter().position(|p| (p - size).abs() < 0.01)
    }

    pub fn set_fill(&mut self, fill: AnnotationFill) { self.update_style(false, |s, _| s.fill = fill); }

    /// Curved arrows bend at once; the other styles straighten curved ones.
    pub fn set_arrow_style(&mut self, arrow_style: ArrowStyle) {
        self.end_text_editing();
        let targets: Vec<AnnotationObject> = self.selected_objects().into_iter().filter(|o| o.kind == AnnotationKind::Arrow).collect();
        if targets.is_empty() {
            return self.update_style(false, |s, _| s.arrow_style = arrow_style);
        }
        self.change(|document| {
            for mut object in targets {
                let was_curved = object.style.arrow_style == ArrowStyle::Curved;
                object.style.arrow_style = arrow_style;
                if let AnnotationShape::Segment { start, end, bend } = object.shape {
                    let mut new_bend = bend;
                    if arrow_style == ArrowStyle::Curved && bend.abs() < 0.5 {
                        new_bend = default_bend(start, end);
                    } else if arrow_style != ArrowStyle::Curved && was_curved {
                        new_bend = 0.0;
                    }
                    object.shape = AnnotationShape::Segment { start, end, bend: new_bend };
                }
                document.update(object);
            }
        });
        if let Some(first) = self.selected_objects().into_iter().find(|o| o.kind == AnnotationKind::Arrow) {
            self.remember(&first.style, AnnotationTool::Arrow);
        }
        self.refresh_style_target();
    }

    pub fn set_counter_style(&mut self, counter_style: CounterStyle) { self.update_style(false, |s, _| s.counter_style = counter_style); }
    pub fn set_censor_mode(&mut self, mode: CensorMode) { self.update_style(false, |s, _| s.censor_mode = mode); }
    pub fn set_spotlight_shape(&mut self, shape: SpotlightShape) { self.update_style(false, |s, _| s.spotlight_shape = shape); }
    /// `coalescing`: a slider sends a stream: one undo step.
    pub fn set_dimming(&mut self, dimming: f64, coalescing: bool) { self.update_style(coalescing, |s, _| s.dimming = dimming); }
    pub fn set_magnification(&mut self, magnification: f64) { self.update_style(false, |s, _| s.magnification = magnification); }
    pub fn set_shadow(&mut self, has_shadow: bool) { self.update_style(false, |s, _| s.has_shadow = has_shadow); }

    // MARK: Editing Commands

    pub fn delete_selection(&mut self) {
        self.end_text_editing();
        if self.selection.is_empty() {
            return;
        }
        let ids = self.selection.clone();
        self.change(|d| d.remove(&ids));
        self.set_selection(HashSet::new());
    }

    pub fn select_all(&mut self) {
        self.end_text_editing();
        let all = geometry::ids(&self.document.objects);
        self.set_selection(all);
    }

    pub fn deselect(&mut self) { self.set_selection(HashSet::new()); }

    /// The duplicate offset: visibly apart, in the document's scale.
    pub fn duplicate_offset(&self) -> [f64; 2] { [16.0 * self.style_unit; 2] }

    /// `false` when nothing is selected (the app beeps).
    pub fn duplicate_selection(&mut self) -> bool {
        self.end_text_editing();
        if self.selection.is_empty() {
            return false;
        }
        let (ids, offset) = (self.selection.clone(), self.duplicate_offset());
        let mut copies = Vec::new();
        self.change(|d| copies = d.duplicate(&ids, offset));
        self.set_selection(copies.into_iter().collect());
        true
    }

    pub fn arrange(&mut self, arrangement: Arrangement) {
        if !self.document.can_arrange(&self.selection, arrangement) {
            return;
        }
        let ids = self.selection.clone();
        self.change(|d| d.arrange(&ids, arrangement));
    }

    pub fn can_arrange(&self, arrangement: Arrangement) -> bool { self.document.can_arrange(&self.selection, arrangement) }

    /// Arrow keys: moves the selection (bursts are one undo step). `false` when nothing is
    /// selected.
    pub fn nudge(&mut self, dx: f64, dy: f64) -> bool {
        if self.selection.is_empty() || self.editing_text_id.is_some() {
            return false;
        }
        let ids = self.selection.clone();
        self.update(|d| d.translate(&ids, [dx, dy]));
        self.schedule_commit();
        true
    }

    /// Tab: selects the next annotation (Shift: the previous one).
    pub fn select_next(&mut self, backward: bool) {
        self.end_text_editing();
        let ids: Vec<AnnotationId> = self.document.objects.iter().map(|o| o.id).collect();
        if ids.is_empty() {
            return;
        }
        let count = ids.len();
        let next = match ids.iter().rposition(|id| self.selection.contains(id)) {
            Some(current) if backward => (current + count - 1) % count,
            Some(current) => (current + 1) % count,
            None if backward => count - 1,
            None => 0,
        };
        self.set_selection(HashSet::from([ids[next]]));
    }

    // MARK: Clipboard

    /// The selected annotations, encoded for the pasteboard, without the seeds of hidden areas.
    pub fn copied_selection(&self) -> Option<Vec<u8>> {
        let objects: Vec<AnnotationObject> = self.selected_objects().into_iter().map(|o| AnnotationObject { seed: 0, ..o }).collect();
        if objects.is_empty() {
            return None;
        }
        Some(AnnotationObject::list_to_json(&objects))
    }

    /// Pastes annotations copied from any image: in front, moved a little if the originals are
    /// here, selected.
    pub fn paste(&mut self, data: &[u8]) -> bool {
        self.end_text_editing();
        let Some(objects) = AnnotationObject::list_from_json(data).filter(|o| !o.is_empty()) else { return false };
        let existing: HashSet<AnnotationShape> = self.document.objects.iter().map(|o| o.shape.clone()).collect();
        let overlaps = objects.iter().any(|o| existing.contains(&o.shape));
        let step = self.duplicate_offset();
        let mut offset = if overlaps { step } else { [0.0, 0.0] };
        // Pasting again keeps stepping.
        while overlaps && objects.iter().any(|o| existing.contains(&geometry::translated_shape(&o.shape, offset))) {
            offset = [offset[0] + step[0], offset[1] + step[1]];
        }
        let mut ids = Vec::new();
        self.change(|d| ids = d.insert_copies(&objects, offset));
        self.set_selection(ids.into_iter().collect());
        true
    }
}

/// The bend a curved arrow is drawn with.
pub fn default_bend(start: Point, end: Point) -> f64 { -start.distance(end) * 0.22 }

/// Re-fits a box to its style: text boxes to their text, counters to their diameter.
pub fn fit(object: &mut AnnotationObject) {
    let AnnotationShape::Box(rect) = object.shape else { return };
    match object.kind {
        AnnotationKind::Text => object.shape = AnnotationShape::Box(TextLayout::rect(&object.text, &object.style, rect.origin())),
        AnnotationKind::Counter => {
            let d = object.style.size;
            object.shape = AnnotationShape::Box(Rect::new(rect.mid_x() - d / 2.0, rect.mid_y() - d / 2.0, d, d));
        }
        _ => {}
    }
}
