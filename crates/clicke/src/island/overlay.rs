//! One island (ports `IslandWindow` and `IslandModel`): the overlay's state. It feeds the state
//! machine with the pointer, clicks, swipes, drags and what the app shows (a capture, an
//! activity), runs its timers on the overlay's clock and switches the overlay's input: none at
//! rest, the island's body while it's out, the whole canvas during a drop.
//!
//! The canvas overlay stays on screen (ordered in on the active Space) and only draws nothing at
//! rest: a window ordered out and in again can come back on the Space it was last shown on, and
//! the island must follow every desktop.

use std::path::PathBuf;
use std::sync::Arc;

use clicke_core::island::{
    ActionStyle, Caption, IslandActivity, IslandConfiguration, IslandEffect, IslandEvent, IslandGeometry, IslandLayout, IslandPhase,
    IslandShapeKind, IslandStateMachine, IslandSwipeTracker, IslandTimer, MetricsFont, Radii,
};
use clicke_core::selection::{Point, Size};
use clicke_core::settings::CaptureMode;
use rune::{AppHandle, GesturePhase, Haptic, ImpactStrength, OverlayHandle, OverlayInput, Pixels, Tx, WheelEvent};

use super::sensor::Sensor;
use crate::app::Clicke;

/// The canvas draws nothing this long after the island went back to rest (it has shrunk).
const CANVAS_HIDE_DELAY: f64 = 0.7;
/// The capture card stays while it animates away.
const CARD_CLEANUP_DELAY: f64 = 0.8;
/// A drag that moves away closes the drop targets after this (not when it brushes the edge).
const DRAG_EXIT_DELAY: f64 = 0.18;
/// After the mouse button went up, a drop on the island is handled first.
const DRAG_END_DELAY: f64 = 0.25;
/// One tap at most this often.
const HAPTIC_INTERVAL: f64 = 0.5;

/// Text widths in the system font (the island's sizes depend on its texts).
pub(super) fn measure(text: &str, font: MetricsFont) -> f64 {
    clicke_mac::notch::text_width(text, font.size, font.weight, font.monospaced_digits)
}

// MARK: - Model

/// A new capture under the notch (`IslandCaptureCard`).
pub(crate) struct CaptureCard {
    pub id: u64,
    pub thumbnail: Pixels,
    /// The thumbnail's size in the card, in points.
    pub thumbnail_size: Size,
    /// The capture's size in pixels.
    pub pixel_size: (u32, u32),
    pub png: Arc<Vec<u8>>,
    /// The PNG written for dragging (once ready).
    pub drag_file: Option<PathBuf>,
    pub hovered: bool,
}

/// Where dropped images can go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropAction {
    Shelf,
    Edit,
    Tool(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DropTarget {
    pub action: DropAction,
    pub title: String,
    pub symbol: &'static str,
}

/// What a quick capture starts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum QuickAction {
    Capture(CaptureMode),
    Tool(String),
}

/// A button of the home panel's quick captures.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QuickItem {
    pub id: String,
    pub title: String,
    pub symbol: String,
    pub shortcut: Option<String>,
    pub action: QuickAction,
}

/// A recent capture in the shelf, as the library hands it over.
#[derive(Clone)]
pub(crate) struct ShelfItem {
    pub id: String,
    pub thumbnail: Option<Pixels>,
    /// "Screenshot, 10:12"
    pub title: String,
    /// "1512 × 982", a recording's length.
    pub detail: Option<String>,
    /// "GIF" or a recording's length, over the thumbnail's corner.
    pub badge: Option<String>,
    pub file: Option<PathBuf>,
}

/// What the home panel shows (rebuilt by the app when it opens and when settings change).
#[derive(Clone, Default)]
pub(crate) struct HomeModel {
    pub captures: Vec<QuickItem>,
    pub tools: Vec<QuickItem>,
    /// "Capture History", when the library has it and something in it.
    pub history: Option<Option<String>>,
    /// The area capture's shortcut, for the empty shelf's hint.
    pub area_shortcut: Option<String>,
    pub shelf: Vec<ShelfItem>,
}

/// A tool of the capture card (Annotate · Pin · Post), when this build has it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardTool {
    pub style: ActionStyle,
    pub id: &'static str,
    /// Its full name, for the menu ("Pin to Screen").
    pub menu_title: String,
}

// MARK: - State

/// The overlay's state.
pub(crate) struct IslandView {
    /// `None` in headless scenes.
    pub(super) app: Option<AppHandle<Clicke>>,
    pub(super) handle: Option<OverlayHandle<IslandView>>,
    pub(super) sensor: Option<OverlayHandle<Sensor>>,
    pub(super) geometry: IslandGeometry,
    pub(super) machine: IslandStateMachine,
    timers: [Option<f64>; 5],
    /// Hidden while Clické captures the screen or the displays sleep.
    pub(super) hidden: bool,
    /// The canvas draws the island (else nothing, letting everything through).
    pub(super) canvas_shown: bool,
    canvas_hide_at: Option<f64>,
    card_cleanup_at: Option<f64>,
    drag_exit_at: Option<f64>,
    drag_end_at: Option<f64>,
    pointer_inside: bool,
    input: OverlayInput,
    sensor_input: OverlayInput,
    refreshing: bool,
    pub(super) card: Option<CaptureCard>,
    /// What `IslandCenter` shows now.
    pub(super) activity: Option<IslandActivity>,
    pub(super) drop_targets: Vec<DropTarget>,
    pub(super) highlighted: Option<usize>,
    /// The name of what's under the pointer, in the strip.
    pub(super) caption: Caption,
    pub(super) home: HomeModel,
    pub(super) card_tools: Vec<CardTool>,
    /// "Desktop": where "Save to “Desktop”" saves.
    pub(super) folder_name: String,
    /// Settings ▸ Notch ▸ Haptic feedback.
    pub(super) haptics: bool,
    last_haptic: f64,
    swipe: IslandSwipeTracker,
    natural_scrolling: bool,
    /// The shape before and after the last change of kind (its corners morph between them).
    pub(super) shape_from: (Size, Radii),
    pub(super) shape_to: (Size, Radii),
    /// Scenes only: a menu bar and a desktop behind the island, to see its outline.
    pub(super) backdrop: bool,
}

impl IslandView {
    pub(super) fn new(geometry: IslandGeometry, configuration: IslandConfiguration, app: Option<AppHandle<Clicke>>) -> IslandView {
        let mut view = IslandView {
            app,
            handle: None,
            sensor: None,
            geometry,
            machine: IslandStateMachine::new(configuration),
            timers: [None; 5],
            hidden: false,
            canvas_shown: false,
            canvas_hide_at: None,
            card_cleanup_at: None,
            drag_exit_at: None,
            drag_end_at: None,
            pointer_inside: false,
            input: OverlayInput::None,
            sensor_input: OverlayInput::None,
            refreshing: false,
            card: None,
            activity: None,
            drop_targets: Vec::new(),
            highlighted: None,
            caption: Caption::default(),
            home: HomeModel::default(),
            card_tools: Vec::new(),
            folder_name: String::new(),
            haptics: true,
            last_haptic: f64::NEG_INFINITY,
            swipe: IslandSwipeTracker::default(),
            natural_scrolling: true,
            shape_from: (Size::default(), IslandLayout::CLOSED_RADII),
            shape_to: (Size::default(), IslandLayout::CLOSED_RADII),
            backdrop: false,
        };
        let shape = view.shape();
        view.shape_from = shape;
        view.shape_to = shape;
        view
    }

    pub(super) fn phase(&self) -> IslandPhase {
        self.machine.phase()
    }

    /// What the island draws now, which sets its size (`IslandModel.shapeKind`).
    pub(super) fn shape_kind(&self) -> IslandShapeKind {
        clicke_core::island::shape_kind(
            self.machine.phase(),
            self.geometry.has_notch,
            self.card.as_ref().map(|c| c.thumbnail_size),
            self.drop_targets.len(),
            self.activity.as_ref(),
            super::now(),
            &measure,
        )
    }

    pub(super) fn body_size(&self) -> Size {
        IslandLayout::body_size(self.shape_kind(), self.geometry.notch_size())
    }

    /// The shape's frame (the body and its shoulders) and its corners now.
    fn shape(&self) -> (Size, Radii) {
        let kind = self.shape_kind();
        let body = IslandLayout::body_size(kind, self.geometry.notch_size());
        let radii = IslandLayout::fitted_radii(IslandLayout::radii(kind), body);
        (Size::new(body.width + 2.0 * radii.top, body.height), radii)
    }

    /// The shape as it is, with nothing to morph from (scenes).
    pub(super) fn settle_shape(&mut self) {
        let shape = self.shape();
        self.shape_from = shape;
        self.shape_to = shape;
    }

    /// Remembers where the shape comes from when it changes.
    fn note_shape(&mut self) {
        let shape = self.shape();
        if shape != self.shape_to {
            self.shape_from = self.shape_to;
            self.shape_to = shape;
        }
    }

    /// Runs `action` on the app.
    pub(super) fn app_do(&self, action: impl FnOnce(&mut Clicke, &mut Tx) + Send + 'static) {
        if let Some(app) = &self.app {
            app.update(action);
        }
    }

    // MARK: Events

    /// Feeds the state machine and applies what follows. `true` when the phase changed.
    pub(super) fn send(&mut self, event: IslandEvent, tx: &mut Tx) -> bool {
        let now = tx.clock();
        let previous = self.machine.phase();
        let effects = self.machine.handle(event, now);
        for effect in effects {
            match effect {
                IslandEffect::StartTimer(timer, delay) => {
                    self.timers[timer_index(timer)] = Some(now + delay);
                    tx.wake_at(now + delay);
                }
                IslandEffect::CancelTimer(timer) => self.timers[timer_index(timer)] = None,
                IslandEffect::Haptic => self.haptic(now, tx),
            }
        }
        let changed = self.machine.phase() != previous;
        if changed {
            self.phase_did_change(previous, now, tx);
        }
        self.note_shape();
        changed
    }

    fn phase_did_change(&mut self, previous: IslandPhase, now: f64, tx: &mut Tx) {
        let phase = self.machine.phase();
        if phase != IslandPhase::Idle {
            self.show_canvas();
        }
        if phase == IslandPhase::Home {
            // The shortcuts, tools and shelf as they are now.
            self.app_do(|s, _| super::update_content(s));
        }
        if phase == IslandPhase::Capture {
            self.card_cleanup_at = None;
        } else if previous == IslandPhase::Capture {
            self.card_cleanup_at = Some(now + CARD_CLEANUP_DELAY);
            tx.wake_at(now + CARD_CLEANUP_DELAY);
        }
        if previous == IslandPhase::Drop {
            self.highlighted = None;
        }
        // Each content names its own buttons.
        self.caption.clear();
        if phase == IslandPhase::Idle {
            self.canvas_hide_at = Some(now + CANVAS_HIDE_DELAY);
            tx.wake_at(now + CANVAS_HIDE_DELAY);
        }
        self.update_input();
        // Changes from the pointer outside this overlay, from timers and from the app animate too.
        tx.animated();
        // The shape changed under the pointer.
        self.refresh_pointer(tx);
    }

    fn haptic(&mut self, now: f64, tx: &mut Tx) {
        if !self.haptics || now - self.last_haptic < HAPTIC_INTERVAL {
            return;
        }
        self.last_haptic = now;
        tx.haptic(Haptic::Impact(ImpactStrength::Light));
    }

    /// Fires the timers that are due; the overlay's `poll`.
    pub(super) fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        for (index, timer) in IslandTimer::ALL.into_iter().enumerate() {
            if self.timers[index].is_some_and(|due| due <= clock) {
                self.timers[index] = None;
                self.send(IslandEvent::TimerFired(timer), tx);
                changed = true;
            }
        }
        if take_due(&mut self.canvas_hide_at, clock) && self.machine.phase() == IslandPhase::Idle {
            self.hide_canvas();
            changed = true;
        }
        if take_due(&mut self.card_cleanup_at, clock) && self.machine.phase() != IslandPhase::Capture {
            self.card = None;
            changed = true;
        }
        if take_due(&mut self.drag_exit_at, clock) {
            self.highlighted = None;
            self.send(IslandEvent::DragExited, tx);
            changed = true;
        }
        if take_due(&mut self.drag_end_at, clock) {
            self.send(IslandEvent::DragEnded, tx);
            changed = true;
        }
        let pending = self.timers.iter().chain([&self.canvas_hide_at, &self.card_cleanup_at, &self.drag_exit_at, &self.drag_end_at]);
        if let Some(next) = pending.flatten().copied().reduce(f64::min) {
            tx.wake_at(next);
        }
        changed
    }

    // MARK: Windows

    fn show_canvas(&mut self) {
        self.canvas_hide_at = None;
        if self.canvas_shown {
            return;
        }
        self.canvas_shown = true;
        self.update_input();
    }

    /// Draws nothing and lets everything through, but stays on screen.
    fn hide_canvas(&mut self) {
        if !self.canvas_shown {
            return;
        }
        self.canvas_shown = false;
        self.update_input();
    }

    /// The canvas takes the pointer over the island's body while it's out (its `hit` region),
    /// everywhere during a drop (files dropped from another app reach the whole window), nowhere
    /// at rest. The sensor over the hardware notch takes it at rest.
    fn update_input(&mut self) {
        let input = if !self.canvas_shown || self.hidden {
            OverlayInput::None
        } else if self.machine.phase() == IslandPhase::Drop {
            OverlayInput::All
        } else {
            OverlayInput::Regions
        };
        if input != self.input {
            self.input = input;
            if let Some(handle) = &self.handle {
                handle.set_input(input);
            }
        }
        let sensor_input = if self.canvas_shown || self.hidden { OverlayInput::None } else { OverlayInput::All };
        if sensor_input != self.sensor_input {
            self.sensor_input = sensor_input;
            if let Some(sensor) = &self.sensor {
                sensor.set_input(sensor_input);
            }
        }
    }

    /// Both windows on the Space shown now (unless hidden): another Space came to the front, or
    /// the island comes back after a capture.
    pub(super) fn apply_resting_windows(&mut self) {
        if self.hidden {
            return;
        }
        if let Some(handle) = &self.handle {
            handle.show();
        }
        if let Some(sensor) = &self.sensor {
            sensor.show();
        }
        self.update_input();
    }

    /// Hides the island (a capture, the displays sleep) or shows it again.
    pub(super) fn set_hidden(&mut self, hidden: bool, tx: &mut Tx) -> bool {
        if hidden == self.hidden {
            return false;
        }
        self.hidden = hidden;
        if hidden {
            if let Some(handle) = &self.handle {
                handle.hide();
            }
            if let Some(sensor) = &self.sensor {
                sensor.hide();
            }
            self.update_input();
            if self.pointer_inside {
                self.pointer_inside = false;
                self.send(IslandEvent::PointerExited, tx);
            }
        } else {
            self.apply_resting_windows();
            self.refresh_pointer(tx);
        }
        true
    }

    // MARK: Pointer

    /// Where the pointer counts as over the island now.
    fn hit_rect(&self) -> clicke_core::selection::Rect {
        match self.shape_kind() {
            IslandShapeKind::Hidden => self.geometry.hot_zone(),
            IslandShapeKind::Notch => self.geometry.interactive_rect(self.geometry.notch_size()),
            _ => self.geometry.interactive_rect(self.body_size()),
        }
    }

    fn refresh_pointer(&mut self, tx: &mut Tx) {
        if self.app.is_none() || self.refreshing {
            return;
        }
        self.refreshing = true;
        self.pointer_moved(clicke_mac::displays::pointer(), tx);
        self.refreshing = false;
    }

    /// The pointer moved, in global AppKit coordinates. `true` when the island changed.
    pub(super) fn pointer_moved(&mut self, point: Point, tx: &mut Tx) -> bool {
        if self.hidden {
            return false;
        }
        // Most moves are far from the island: nothing to measure then.
        if !self.pointer_inside && !self.geometry.canvas_rect().inset(0.0, -4.0).contains(point) {
            return false;
        }
        let inside = self.hit_rect().contains(point);
        if inside == self.pointer_inside {
            return false;
        }
        self.pointer_inside = inside;
        let event = if inside {
            IslandEvent::PointerEntered
        } else if point.y >= self.geometry.top() - self.geometry.notch_size().height {
            // Along the menu bar the pointer jitters at the edge: a little more patience there.
            IslandEvent::PointerExitedAlongTop
        } else {
            IslandEvent::PointerExited
        };
        self.send(event, tx);
        true
    }

    // MARK: Dragging Toward the Island

    /// Images are dragged from another app: near the notch, the island opens its drop targets.
    pub(super) fn drag_moved(&mut self, point: Point, targets: &[DropTarget], tx: &mut Tx) -> bool {
        if self.hidden {
            return false;
        }
        self.drag_end_at = None;
        let near = self.geometry.drop_zone().contains(point)
            || (self.machine.phase() == IslandPhase::Drop && self.geometry.interactive_rect(self.body_size()).contains(point));
        if near {
            self.drag_exit_at = None;
            self.begin_drop(targets, tx)
        } else {
            self.schedule_drag_exit(tx);
            false
        }
    }

    fn schedule_drag_exit(&mut self, tx: &mut Tx) {
        if self.machine.phase() != IslandPhase::Drop || self.drag_exit_at.is_some() {
            return;
        }
        let due = tx.clock() + DRAG_EXIT_DELAY;
        self.drag_exit_at = Some(due);
        tx.wake_at(due);
    }

    /// The drag ended (dropped or cancelled). A drop on the island is handled first.
    pub(super) fn drag_ended(&mut self, tx: &mut Tx) {
        if !self.machine.is_dragging() {
            return;
        }
        self.drag_exit_at = None;
        let due = tx.clock() + DRAG_END_DELAY;
        self.drag_end_at = Some(due);
        tx.wake_at(due);
    }

    pub(super) fn begin_drop(&mut self, targets: &[DropTarget], tx: &mut Tx) -> bool {
        if self.machine.phase() == IslandPhase::Drop || targets.is_empty() {
            return false;
        }
        self.drop_targets = targets.iter().take(IslandLayout::MAXIMUM_DROP_TARGETS).cloned().collect();
        self.highlighted = None;
        self.send(IslandEvent::DragEntered, tx)
    }

    /// A file drag over a target (`true`) or off it.
    pub(super) fn drop_hover(&mut self, index: usize, inside: bool, tx: &mut Tx) {
        if inside {
            self.drag_exit_at = None;
            if self.highlighted != Some(index) {
                self.highlighted = Some(index);
                let now = tx.clock();
                self.haptic(now, tx);
            }
        } else if self.highlighted == Some(index) {
            self.highlighted = None;
            self.schedule_drag_exit(tx);
        }
    }

    /// Files dropped on target `index`.
    pub(super) fn perform_drop(&mut self, index: usize, paths: &[PathBuf], tx: &mut Tx) {
        self.drag_end_at = None;
        let target = self.drop_targets.get(index).map(|t| t.action);
        self.send(IslandEvent::DragEnded, tx);
        let paths: Vec<PathBuf> = paths.iter().filter(|p| clicke_mac::notch::is_image_file(p)).cloned().collect();
        if let Some(action) = target
            && !paths.is_empty()
        {
            self.app_do(move |s, tx| super::drop_files(s, action, paths, tx));
        }
    }

    // MARK: Features

    pub(super) fn show_capture(&mut self, card: CaptureCard, tx: &mut Tx) {
        self.card_cleanup_at = None;
        self.card = Some(card);
        self.send(IslandEvent::CaptureArrived, tx);
        tx.animated();
    }

    /// What `IslandCenter` shows changed.
    pub(super) fn set_activity(&mut self, activity: Option<IslandActivity>, is_new: bool, presents_expanded: bool, tx: &mut Tx) {
        let is_present = activity.is_some();
        self.activity = activity;
        self.send(IslandEvent::ActivityChanged { is_present, is_new, presents_expanded }, tx);
        tx.animated();
    }

    /// The activity shown changed what it says (not which one it is).
    pub(super) fn update_activity(&mut self, activity: Option<IslandActivity>, tx: &mut Tx) {
        self.activity = activity;
        self.note_shape();
        tx.animated();
    }

    pub(super) fn open_home(&mut self, tx: &mut Tx) {
        self.send(IslandEvent::OpenHome, tx);
    }

    /// Opens the home panel, or closes it when it's open.
    pub(super) fn toggle_home(&mut self, tx: &mut Tx) {
        if self.machine.phase() == IslandPhase::Home {
            self.close(tx);
        } else {
            self.open_home(tx);
        }
    }

    /// An action of capture card `id`: the card goes (Save… waits for its panel), then the app
    /// does the work.
    pub(super) fn card_action(&mut self, id: u64, action: super::CardAction, tx: &mut Tx) {
        match action {
            super::CardAction::Save | super::CardAction::SaveToFolder => self.set_busy(true, tx),
            _ => self.dismiss_card(tx),
        }
        let display = self.geometry.display_id;
        self.app_do(move |s, tx| super::card_action(s, display, id, action, tx));
    }

    /// A click on the island outside its buttons.
    pub(super) fn clicked(&mut self, tx: &mut Tx) {
        self.send(IslandEvent::Click, tx);
    }

    pub(super) fn close(&mut self, tx: &mut Tx) {
        self.send(IslandEvent::Close, tx);
    }

    pub(super) fn dismiss_card(&mut self, tx: &mut Tx) {
        self.send(IslandEvent::CaptureDismissed, tx);
    }

    /// A menu, a Save panel or a drag out begins (`true`) or ends: the island stays open meanwhile.
    pub(super) fn set_busy(&mut self, busy: bool, tx: &mut Tx) {
        self.send(IslandEvent::BusyChanged(busy), tx);
    }

    pub(super) fn set_configuration(&mut self, configuration: IslandConfiguration) {
        self.machine.configuration = configuration;
    }

    pub(super) fn set_hover_opening_allowed(&mut self, allowed: bool, tx: &mut Tx) {
        self.send(IslandEvent::HoverOpeningAllowed(allowed), tx);
    }

    /// The screen changed (resolution, arrangement): follow it.
    pub(super) fn set_geometry(&mut self, geometry: IslandGeometry, tx: &mut Tx) {
        if geometry == self.geometry {
            return;
        }
        self.geometry = geometry;
        let shape = self.shape();
        self.shape_from = shape;
        self.shape_to = shape;
        self.apply_resting_windows();
        self.refresh_pointer(tx);
    }

    /// A scroll over the open island: a two-finger swipe opens or closes it.
    pub(super) fn wheel(&mut self, event: &WheelEvent, tx: &mut Tx) -> bool {
        if event.phase == GesturePhase::Began && self.app.is_some() {
            self.natural_scrolling = clicke_mac::notch::natural_scrolling();
        }
        match super::sensor::swipe(&mut self.swipe, event, self.natural_scrolling) {
            Some(down) => {
                self.swiped(down, tx);
                true
            }
            None => false,
        }
    }

    /// A two-finger swipe over the island: down opens, up closes.
    pub(super) fn swiped(&mut self, down: bool, tx: &mut Tx) {
        self.send(if down { IslandEvent::SwipeDown } else { IslandEvent::SwipeUp }, tx);
    }
}

fn timer_index(timer: IslandTimer) -> usize {
    IslandTimer::ALL.iter().position(|t| *t == timer).unwrap_or(0)
}

/// Clears `deadline` and says `true` when it's due.
fn take_due(deadline: &mut Option<f64>, clock: f64) -> bool {
    if deadline.is_some_and(|due| due <= clock) {
        *deadline = None;
        true
    } else {
        false
    }
}
