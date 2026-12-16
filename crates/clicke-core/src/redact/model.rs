//! The state and editing logic of Redact (`RedactionEditorModel.swift`): marked areas, what
//! "Find Sensitive Information" found, the selection, the undo history and the pointer
//! interactions. Pure and synchronous: the app runs the detection, the preview and the final
//! render around it ([`super::effects`]).
//!
//! Geometry is in the image's pixels (top-left origin), so it doesn't depend on how large the
//! image is displayed.

use std::collections::HashMap;

use crate::text::Rect;

use super::kind::{RedactionKind, RedactionProposal};
use super::region::{RedactionFill, RedactionRegion, RedactionStyle, RedactionToolSettings};
use super::viewport::{CanvasLayout, CanvasTransform};

/// The id of the region being drawn (never a committed region's).
pub const DRAFT_ID: u64 = 0;
const MAXIMUM_UNDO_STEPS: usize = 100;

// MARK: - Supporting types

/// A corner of a region, for the resize handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

    /// The corner's position in `rect` (top-left origin).
    pub fn point(self, rect: &Rect) -> [f64; 2] {
        match self {
            Corner::TopLeft => [rect.min_x(), rect.min_y()],
            Corner::TopRight => [rect.max_x(), rect.min_y()],
            Corner::BottomLeft => [rect.min_x(), rect.max_y()],
            Corner::BottomRight => [rect.max_x(), rect.max_y()],
        }
    }

    pub fn opposite(self) -> Corner {
        match self {
            Corner::TopLeft => Corner::BottomRight,
            Corner::TopRight => Corner::BottomLeft,
            Corner::BottomLeft => Corner::TopRight,
            Corner::BottomRight => Corner::TopLeft,
        }
    }
}

/// What a press on the canvas lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    /// A resize handle of the selected region.
    Handle(u64, Corner),
    /// The body of a region.
    Region(u64),
    /// The image, outside any region: starts drawing a new one.
    Image,
    /// The backdrop around the image.
    Outside,
}

impl HitTarget {
    /// The region under the pointer, if any.
    pub fn region(self) -> Option<u64> {
        match self {
            HitTarget::Handle(id, _) | HitTarget::Region(id) => Some(id),
            HitTarget::Image | HitTarget::Outside => None,
        }
    }
}

/// The pointer interaction in progress, as far as the interface is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractionKind {
    Drawing,
    Moving,
    Resizing(Corner),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Interaction {
    Drawing { anchor: [f64; 2] },
    Moving { id: u64, start: Rect, start_point: [f64; 2] },
    Resizing { id: u64, corner: Corner, anchor: [f64; 2] },
}

/// Feedback about a search or the final render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedactionStatus {
    Found(usize),
    AlreadyHidden(usize),
    NothingFound,
    DetectionFailed,
    ApplyFailed,
}

impl RedactionStatus {
    pub fn is_error(self) -> bool { matches!(self, RedactionStatus::DetectionFailed | RedactionStatus::ApplyFailed) }

    /// What "Find Sensitive Information" found (or that it found nothing).
    pub fn is_detection_result(self) -> bool { matches!(self, RedactionStatus::Found(_) | RedactionStatus::AlreadyHidden(_) | RedactionStatus::NothingFound) }

    /// The English source text (the localization key) and the count it inflects, if any.
    pub fn message_key(self) -> (&'static str, Option<usize>) {
        match self {
            RedactionStatus::Found(n) => ("Found ^[%lld item](inflect: true). Review the image to make sure nothing was missed.", Some(n)),
            RedactionStatus::AlreadyHidden(n) => ("Found ^[%lld item](inflect: true), all already hidden. Review the image to make sure nothing was missed.", Some(n)),
            RedactionStatus::NothingFound => ("Nothing sensitive found. Review the image to make sure.", None),
            RedactionStatus::DetectionFailed => ("Couldn’t read the text in this image.", None),
            RedactionStatus::ApplyFailed => ("Couldn’t apply the changes. Try again.", None),
        }
    }
}

/// Something a search or a privacy check found. It's hidden while a region with its id is
/// marked, so hiding it or showing it again is part of the undo history.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RedactionFinding {
    pub id: u64,
    pub kind: RedactionKind,
    /// Image pixels, top-left origin.
    pub rect: Rect,
    /// Hidden with a solid fill (secrets, card numbers, phone numbers…).
    pub prefers_solid_fill: bool,
}

/// The findings of one kind, for the list of what was found.
#[derive(Clone, Debug, PartialEq)]
pub struct FindingGroup {
    pub kind: RedactionKind,
    /// In the order they were found.
    pub findings: Vec<RedactionFinding>,
}

/// An area found by a detector or proposed by the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedArea {
    pub rect: Rect,
    pub kind: RedactionKind,
    pub prefers_solid_fill: bool,
}

impl From<&RedactionProposal> for DetectedArea {
    fn from(p: &RedactionProposal) -> Self { DetectedArea { rect: p.rect, kind: p.kind, prefers_solid_fill: p.prefers_solid_fill() } }
}

/// How a list names a region or a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Title {
    /// "Email address", or "Email address 2" when several were found.
    Item { kind: RedactionKind, number: Option<usize> },
    /// "Area 1", "Area 2"… for the ones drawn by hand.
    Area(usize),
}

// MARK: - Model

/// Redact's state: see the module documentation.
#[derive(Clone, Debug)]
pub struct RedactionEditor {
    pixel_size: [f64; 2],
    pixels_per_point: f64,
    can_edit: bool,
    regions: Vec<RedactionRegion>,
    draft: Option<RedactionRegion>,
    selected: Option<u64>,
    /// A region or finding pointed at in a list (or on the canvas), outlined on the image.
    pub highlighted: Option<u64>,
    settings: RedactionToolSettings,
    interaction: Option<Interaction>,
    minimum_side: f64,
    findings: Vec<RedactionFinding>,
    /// The areas of findings the user showed again, so hiding them again restores their shape
    /// and style.
    shown_finding_regions: HashMap<u64, RedactionRegion>,
    undo_stack: Vec<Vec<RedactionRegion>>,
    redo_stack: Vec<Vec<RedactionRegion>>,
    /// Regions before a coalesced change (drag, slider) began.
    pending_undo: Option<Vec<RedactionRegion>>,
    /// Areas proposed by the caller, marked once the image is ready, and the pixel size of the
    /// image they were found in.
    initial: Vec<DetectedArea>,
    initial_pixel_size: Option<[f64; 2]>,
    is_detecting: bool,
    is_applying: bool,
    status: Option<RedactionStatus>,
    next_id: u64,
}

impl RedactionEditor {
    /// - `proposals`: areas to hide from the start (a privacy check's review), in the pixels of
    ///   `proposals_pixel_size` (or of this image when `None`); marked by [`Self::ready`].
    pub fn new(pixel_size: [f64; 2], pixels_per_point: f64, proposals: &[RedactionProposal], proposals_pixel_size: Option<[f64; 2]>) -> RedactionEditor {
        RedactionEditor {
            pixel_size,
            pixels_per_point: pixels_per_point.max(1.0),
            can_edit: false,
            regions: Vec::new(),
            draft: None,
            selected: None,
            highlighted: None,
            settings: RedactionToolSettings::default(),
            interaction: None,
            minimum_side: 1.0,
            findings: Vec::new(),
            shown_finding_regions: HashMap::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            pending_undo: None,
            initial: proposals.iter().map(DetectedArea::from).collect(),
            initial_pixel_size: proposals_pixel_size,
            is_detecting: false,
            is_applying: false,
            status: None,
            next_id: DRAFT_ID + 1,
        }
    }

    /// The image is ready: editing starts, and the proposed areas become findings and regions
    /// (one undo step).
    pub fn ready(&mut self) {
        if self.can_edit {
            return;
        }
        self.can_edit = true;
        let initial = std::mem::take(&mut self.initial);
        if !initial.is_empty() {
            let source = self.initial_pixel_size.unwrap_or(self.pixel_size);
            let target = self.pixel_size;
            self.add_detected_areas(initial.into_iter().map(|a| DetectedArea { rect: scaled_rect(&a.rect, source, target), ..a }).collect());
        }
    }

    // MARK: Queries

    pub fn pixel_size(&self) -> [f64; 2] { self.pixel_size }
    pub fn pixels_per_point(&self) -> f64 { self.pixels_per_point }
    pub fn can_edit(&self) -> bool { self.can_edit }
    pub fn regions(&self) -> &[RedactionRegion] { &self.regions }
    pub fn draft(&self) -> Option<&RedactionRegion> { self.draft.as_ref() }
    pub fn selected_id(&self) -> Option<u64> { self.selected }
    pub fn settings(&self) -> RedactionToolSettings { self.settings }
    pub fn findings(&self) -> &[RedactionFinding] { &self.findings }
    pub fn is_detecting(&self) -> bool { self.is_detecting }
    pub fn is_applying(&self) -> bool { self.is_applying }
    pub fn status(&self) -> Option<RedactionStatus> { self.status }

    pub fn selected_region(&self) -> Option<&RedactionRegion> { self.selected.and_then(|id| self.region(id)) }

    pub fn region(&self, id: u64) -> Option<&RedactionRegion> { self.regions.iter().find(|r| r.id == id) }

    /// Regions from bottom to top, in rendering order.
    pub fn ordered_regions(&self) -> Vec<&RedactionRegion> { RedactionRegion::compositing_order(&self.regions) }

    /// Regions to preview, the one being drawn included, in rendering order.
    pub fn preview_regions(&self) -> Vec<&RedactionRegion> { RedactionRegion::compositing_order(self.regions.iter().chain(self.draft.as_ref())) }

    pub fn interaction_kind(&self) -> Option<InteractionKind> {
        self.interaction.map(|i| match i {
            Interaction::Drawing { .. } => InteractionKind::Drawing,
            Interaction::Moving { .. } => InteractionKind::Moving,
            Interaction::Resizing { corner, .. } => InteractionKind::Resizing(corner),
        })
    }

    pub fn can_undo(&self) -> bool { !self.undo_stack.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }

    /// Whether there are marked areas (or proposals about to be marked) that leaving without
    /// applying would discard.
    pub fn has_unapplied_changes(&self) -> bool { !self.regions.is_empty() || !self.initial.is_empty() }

    /// Whether to explain how to get started.
    pub fn shows_hint(&self) -> bool { self.can_edit && self.regions.is_empty() && self.draft.is_none() && self.status.is_none() && !self.is_detecting }

    /// Regions can't change while the image isn't ready or the result is being rendered.
    fn is_locked(&self) -> bool { !self.can_edit || self.is_applying }

    /// Whether the selection can be deleted now (Delete, Edit ▸ Delete).
    pub fn can_delete_selection(&self) -> bool { self.selected.is_some() && !self.is_applying }

    /// The findings by kind, in a stable order of kinds.
    pub fn finding_groups(&self) -> Vec<FindingGroup> {
        RedactionKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let findings: Vec<RedactionFinding> = self.findings.iter().filter(|f| f.kind == kind).copied().collect();
                (!findings.is_empty()).then_some(FindingGroup { kind, findings })
            })
            .collect()
    }

    /// Whether `finding` is hidden (a region with its id is marked).
    pub fn is_hidden(&self, id: u64) -> bool { self.region(id).is_some() }

    pub fn finding(&self, id: u64) -> Option<&RedactionFinding> { self.findings.iter().find(|f| f.id == id) }

    /// How lists name a finding.
    pub fn finding_title(&self, finding: &RedactionFinding) -> Title {
        let same_kind: Vec<u64> = self.findings.iter().filter(|f| f.kind == finding.kind).map(|f| f.id).collect();
        let number = (same_kind.len() > 1).then(|| same_kind.iter().position(|id| *id == finding.id).map(|i| i + 1)).flatten();
        Title::Item { kind: finding.kind, number }
    }

    /// How lists name a region: its finding's name, or "Area 1"… for the ones drawn by hand.
    pub fn region_title(&self, id: u64) -> Title {
        if let Some(finding) = self.finding(id) {
            return self.finding_title(finding);
        }
        let drawn: Vec<u64> = self.regions.iter().filter(|r| self.finding(r.id).is_none()).map(|r| r.id).collect();
        Title::Area(drawn.iter().position(|d| *d == id).unwrap_or(drawn.len()) + 1)
    }

    /// What a press at `point` (canvas points) lands on: the selected region's handles first,
    /// then the top-most region, then the image and the margin around it.
    pub fn hit_target(&self, point: [f64; 2], transform: &CanvasTransform, handle_radius: f64) -> HitTarget {
        if let Some(selected) = self.selected_region() {
            let rect = transform.view_rect(&selected.rect);
            if let Some(corner) = Corner::ALL.into_iter().find(|c| {
                let h = c.point(&rect);
                (h[0] - point[0]).hypot(h[1] - point[1]) <= handle_radius
            }) {
                return HitTarget::Handle(selected.id, corner);
            }
        }
        if let Some(region) = self.ordered_regions().into_iter().rev().find(|r| transform.view_rect(&r.rect).inset(-2.0, -2.0).contains_point(point[0], point[1])) {
            return HitTarget::Region(region.id);
        }
        let margin = CanvasLayout::PADDING / 2.0;
        if transform.image_rect.inset(-margin, -margin).contains_point(point[0], point[1]) { HitTarget::Image } else { HitTarget::Outside }
    }

    // MARK: Pointer interaction

    /// Starts a press on `target` at `point` (image pixels). `minimum_side`: the smallest region
    /// side, in pixels, kept when drawing or resizing.
    pub fn begin_interaction(&mut self, target: HitTarget, point: [f64; 2], minimum_side: f64) {
        if self.is_locked() {
            return;
        }
        self.end_interaction();
        self.minimum_side = minimum_side.max(1.0);
        match target {
            HitTarget::Handle(id, corner) => {
                let Some(region) = self.region(id) else { return };
                let anchor = corner.opposite().point(&region.rect);
                self.begin_change();
                self.interaction = Some(Interaction::Resizing { id, corner, anchor });
            }
            HitTarget::Region(id) => {
                let Some(start) = self.region(id).map(|r| r.rect) else { return };
                self.select(Some(id));
                self.begin_change();
                self.interaction = Some(Interaction::Moving { id, start, start_point: point });
            }
            HitTarget::Image => {
                self.select(None);
                self.interaction = Some(Interaction::Drawing { anchor: self.clamped(point) });
            }
            HitTarget::Outside => self.select(None),
        }
    }

    /// Continues the press with the pointer at `point` (image pixels).
    pub fn update_interaction(&mut self, point: [f64; 2]) {
        match self.interaction {
            Some(Interaction::Drawing { anchor }) => {
                let rect = rect_from(anchor, self.clamped(point));
                self.draft = (rect.w >= 1.0 && rect.h >= 1.0).then(|| RedactionRegion::new(DRAFT_ID, rect, self.settings));
            }
            Some(Interaction::Moving { id, start, start_point }) => {
                let rect = self.kept_in_image(start.offset(point[0] - start_point[0], point[1] - start_point[1])).integral();
                self.update_region(id, |r| r.rect = rect);
            }
            Some(Interaction::Resizing { id, anchor, .. }) => {
                let rect = self.resized_rect(anchor, self.clamped(point));
                self.update_region(id, |r| r.rect = rect);
            }
            None => {}
        }
    }

    /// Finishes the press: the drawn region is committed (its id returned, so its preview can be
    /// kept), or the move or resize becomes one undo step.
    pub fn end_interaction(&mut self) -> Option<u64> {
        let interaction = self.interaction.take()?;
        match interaction {
            Interaction::Drawing { .. } => {
                let draft = self.draft.take()?;
                if draft.rect.w < self.minimum_side || draft.rect.h < self.minimum_side {
                    return None;
                }
                let region = RedactionRegion::new(self.make_id(), draft.rect.integral(), draft.settings());
                let id = region.id;
                self.record_change(|regions| regions.push(region));
                self.selected = Some(id);
                Some(id)
            }
            Interaction::Moving { .. } | Interaction::Resizing { .. } => {
                self.end_change();
                None
            }
        }
    }

    // MARK: Editing

    /// Selects a region (`None`: nothing); the style shown follows the selected region's.
    pub fn select(&mut self, id: Option<u64>) {
        self.selected = id;
        if let Some(region) = self.selected_region() {
            self.settings = region.settings();
        }
    }

    pub fn set_style(&mut self, style: RedactionStyle) {
        if self.is_locked() {
            return;
        }
        self.settings.style = style;
        self.update_selected(|r| r.style = style);
    }

    /// Changes the style of one region (its context menu).
    pub fn set_style_of(&mut self, id: u64, style: RedactionStyle) {
        if self.is_locked() {
            return;
        }
        self.record_change(|regions| {
            if let Some(r) = regions.iter_mut().find(|r| r.id == id) {
                r.style = style;
            }
        });
        if Some(id) == self.selected {
            self.settings.style = style;
        }
    }

    /// Sets the effect strength. Wrap continuous changes in [`Self::begin_change`] and
    /// [`Self::end_change`].
    pub fn set_strength(&mut self, strength: f64) {
        if self.is_locked() {
            return;
        }
        self.settings.strength = strength.clamp(0.0, 1.0);
        let strength = self.settings.strength;
        self.update_selected(|r| r.strength = strength);
    }

    pub fn set_fill(&mut self, fill: RedactionFill) {
        if self.is_locked() {
            return;
        }
        self.settings.fill = fill;
        self.update_selected(|r| r.fill = fill);
    }

    /// Moves the selected region by `dx`, `dy` pixels (arrow keys), kept inside the image.
    pub fn nudge_selection(&mut self, dx: f64, dy: f64) {
        if self.is_locked() || self.interaction.is_some() || self.selected.is_none() {
            return;
        }
        let pixel_size = self.pixel_size;
        self.update_selected(|r| r.rect = kept_in(r.rect.offset(dx, dy), pixel_size));
    }

    pub fn delete(&mut self, id: u64) {
        if self.is_locked() {
            return;
        }
        self.record_change(|regions| regions.retain(|r| r.id != id));
        if self.selected == Some(id) {
            self.selected = None;
        }
    }

    pub fn delete_selection(&mut self) {
        if let Some(id) = self.selected.filter(|_| !self.is_locked()) {
            self.delete(id);
        }
    }

    pub fn clear_all(&mut self) {
        if self.is_locked() {
            return;
        }
        self.end_interaction();
        self.record_change(Vec::clear);
        self.selected = None;
    }

    /// Hides findings (marks their areas) or shows them again, as one undo step.
    pub fn set_hidden(&mut self, hidden: bool, ids: &[u64]) {
        if self.is_locked() {
            return;
        }
        self.end_interaction();
        let before = self.regions.clone();
        for &id in ids {
            if hidden {
                if self.region(id).is_some() {
                    continue;
                }
                let Some(finding) = self.finding(id).copied() else { continue };
                let region = self.shown_finding_regions.remove(&id).unwrap_or_else(|| self.region_for(&finding));
                self.regions.push(region);
            } else if let Some(index) = self.regions.iter().position(|r| r.id == id) {
                let region = self.regions.remove(index);
                self.shown_finding_regions.insert(id, region);
            }
        }
        self.recorded(before);
        self.validate_selection();
    }

    // MARK: Undo

    /// Groups the following changes into one undo step until [`Self::end_change`].
    pub fn begin_change(&mut self) {
        if self.pending_undo.is_none() {
            self.pending_undo = Some(self.regions.clone());
        }
    }

    pub fn end_change(&mut self) {
        let Some(before) = self.pending_undo.take() else { return };
        if before != self.regions {
            self.push_undo(before);
        }
    }

    pub fn undo(&mut self) {
        if self.is_locked() {
            return;
        }
        self.end_interaction();
        self.end_change();
        let Some(previous) = self.undo_stack.pop() else { return };
        self.redo_stack.push(std::mem::replace(&mut self.regions, previous));
        self.validate_selection();
    }

    pub fn redo(&mut self) {
        if self.is_locked() {
            return;
        }
        self.end_interaction();
        self.end_change();
        let Some(next) = self.redo_stack.pop() else { return };
        self.undo_stack.push(std::mem::replace(&mut self.regions, next));
        self.validate_selection();
    }

    fn record_change(&mut self, change: impl FnOnce(&mut Vec<RedactionRegion>)) {
        let before = self.regions.clone();
        change(&mut self.regions);
        self.recorded(before);
    }

    /// The regions were `before` until now: one undo step, unless a coalesced change is open or
    /// nothing changed.
    fn recorded(&mut self, before: Vec<RedactionRegion>) {
        if self.pending_undo.is_none() && before != self.regions {
            self.push_undo(before);
        }
    }

    fn push_undo(&mut self, state: Vec<RedactionRegion>) {
        self.undo_stack.push(state);
        if self.undo_stack.len() > MAXIMUM_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn validate_selection(&mut self) {
        if self.selected.is_some_and(|id| self.region(id).is_none()) {
            self.selected = None;
        }
    }

    // MARK: Sensitive content

    /// A search starts (`false`: one is already running, or the image isn't ready).
    pub fn begin_detection(&mut self) -> bool {
        if self.is_detecting || self.is_locked() {
            return false;
        }
        self.is_detecting = true;
        self.status = None;
        true
    }

    /// The search ended: what it found is listed and hidden, or it failed (`None`).
    pub fn finish_detection(&mut self, found: Option<Vec<DetectedArea>>) {
        self.is_detecting = false;
        match found {
            Some(areas) => self.add_detected_areas(areas),
            None => self.status = Some(RedactionStatus::DetectionFailed),
        }
    }

    /// The search was cancelled (Redact ended): nothing is added nor reported.
    pub fn cancel_detection(&mut self) { self.is_detecting = false; }

    /// Lists each detected area and hides it, as one undo step. An area already listed, or
    /// already hidden by a marked area, isn't added again.
    pub fn add_detected_areas(&mut self, areas: Vec<DetectedArea>) {
        if areas.is_empty() {
            self.status = Some(RedactionStatus::NothingFound);
            return;
        }
        let mut added: Vec<RedactionFinding> = Vec::new();
        for area in &areas {
            let listed = self.findings.iter().chain(&added).any(|f| f.kind == area.kind && is_same_area(&f.rect, &area.rect));
            let covered = self.regions.iter().map(|r| r.rect).chain(added.iter().map(|f| f.rect)).any(|r| coverage(&area.rect, &r) > 0.9);
            if !listed && !covered {
                added.push(RedactionFinding { id: self.make_id(), kind: area.kind, rect: area.rect, prefers_solid_fill: area.prefers_solid_fill });
            }
        }
        self.findings.extend(added.iter().copied());
        if !added.is_empty() {
            let new: Vec<RedactionRegion> = added.iter().map(|f| self.region_for(f)).collect();
            self.record_change(|regions| regions.extend(new));
        }
        let all_hidden = areas.iter().all(|a| self.regions.iter().any(|r| coverage(&a.rect, &r.rect) > 0.9));
        self.status = Some(if added.is_empty() && all_hidden { RedactionStatus::AlreadyHidden(areas.len()) } else { RedactionStatus::Found(areas.len()) });
    }

    /// The region that hides `finding`, with its id: a solid fill when it prefers one, the
    /// current style otherwise.
    fn region_for(&self, finding: &RedactionFinding) -> RedactionRegion {
        let mut style = self.settings;
        if finding.prefers_solid_fill {
            style.style = RedactionStyle::Solid;
        }
        RedactionRegion::new(finding.id, finding.rect, style)
    }

    // MARK: Status and rendering

    /// Shows `status` (or nothing).
    pub fn show(&mut self, status: Option<RedactionStatus>) { self.status = status; }

    /// The final render starts: editing is locked, a press in progress ends and joins the history.
    pub fn begin_applying(&mut self) {
        self.end_interaction();
        self.end_change();
        self.is_applying = true;
        self.status = None;
    }

    /// The final render ended (`failed`: the user is told).
    pub fn finish_applying(&mut self, failed: bool) {
        self.is_applying = false;
        if failed {
            self.status = Some(RedactionStatus::ApplyFailed);
        }
    }

    // MARK: Helpers

    fn make_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn update_region(&mut self, id: u64, change: impl FnOnce(&mut RedactionRegion)) {
        if let Some(region) = self.regions.iter_mut().find(|r| r.id == id) {
            change(region);
        }
    }

    fn update_selected(&mut self, change: impl FnOnce(&mut RedactionRegion)) {
        let Some(id) = self.selected else { return };
        self.record_change(|regions| {
            if let Some(region) = regions.iter_mut().find(|r| r.id == id) {
                change(region);
            }
        });
    }

    fn clamped(&self, point: [f64; 2]) -> [f64; 2] { [point[0].clamp(0.0, self.pixel_size[0]), point[1].clamp(0.0, self.pixel_size[1])] }

    fn kept_in_image(&self, rect: Rect) -> Rect { kept_in(rect, self.pixel_size) }

    /// The rectangle from a fixed anchor to the pointer, at least `minimum_side` wide and tall.
    fn resized_rect(&self, anchor: [f64; 2], point: [f64; 2]) -> Rect {
        let mut end = point;
        for axis in 0..2 {
            if (end[axis] - anchor[axis]).abs() < self.minimum_side {
                end[axis] = anchor[axis] + if end[axis] >= anchor[axis] { self.minimum_side } else { -self.minimum_side };
            }
        }
        rect_from(anchor, self.clamped(end)).integral()
    }
}

/// `rect`, in an image of `size` pixels, in the same image at `target` pixels (integral).
pub fn scaled_rect(rect: &Rect, size: [f64; 2], target: [f64; 2]) -> Rect {
    if size == target || size[0] <= 0.0 || size[1] <= 0.0 {
        return *rect;
    }
    let (sx, sy) = (target[0] / size[0], target[1] / size[1]);
    Rect::new(rect.x * sx, rect.y * sy, rect.w * sx, rect.h * sy).integral()
}

fn rect_from(a: [f64; 2], b: [f64; 2]) -> Rect { Rect::new(a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()) }

/// `rect` moved back inside an image of `size` pixels, keeping its size.
fn kept_in(mut rect: Rect, size: [f64; 2]) -> Rect {
    rect.x = rect.x.min(size[0] - rect.w).max(0.0);
    rect.y = rect.y.min(size[1] - rect.h).max(0.0);
    rect
}

/// The fraction of `rect`'s area covered by `other`.
pub fn coverage(rect: &Rect, other: &Rect) -> f64 {
    match rect.intersection(other) {
        Some(i) if rect.w > 0.0 && rect.h > 0.0 => i.area() / rect.area(),
        _ => 0.0,
    }
}

/// Whether two areas are the same one, found again.
fn is_same_area(a: &Rect, b: &Rect) -> bool { coverage(a, b) > 0.9 && coverage(b, a) > 0.9 }

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
