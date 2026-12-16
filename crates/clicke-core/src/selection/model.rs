//! What the area selector does with the pointer and the keyboard, as plain values (port of
//! `SelectionModel.swift`): the overlays only forward events here and draw the result.
//!
//! Every point is in global AppKit coordinates.

use super::geometry::{self, Handle, Point, Rect, Size};
use super::space::{self, DisplayGeometry};
use super::windows::{self, WindowCandidate};

/// An area of the screen the user selected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaSelection {
    /// In global AppKit coordinates.
    pub rect: Rect,
    /// The display the area is on (an area never spans two displays).
    pub display_id: u32,
    /// Set when a whole window was picked.
    pub window_id: Option<u32>,
    /// The whole display was picked.
    pub is_full_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Configuration {
    pub allows_windows: bool,
    pub allows_full_screen: bool,
    pub is_adjustable: bool,
    pub minimum_size: Size,
    /// Pointer travel (points) before a press becomes a drag.
    pub drag_threshold: f64,
    /// Distance (points) at which a handle can be grabbed.
    pub handle_radius: f64,
}

impl Default for Configuration {
    fn default() -> Self {
        Configuration {
            allows_windows: true,
            allows_full_screen: true,
            is_adjustable: false,
            minimum_size: Size::new(16.0, 16.0),
            drag_threshold: 4.0,
            handle_radius: 8.0,
        }
    }
}

/// What a click picks when nothing is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Window(WindowCandidate, DisplayGeometry),
    Display(DisplayGeometry),
}

impl Target {
    /// The highlighted area: the window's frame on its display, or the whole display.
    pub fn frame(&self) -> Rect {
        match self {
            Target::Window(window, display) => window.frame.intersection(&display.frame).unwrap_or_default(),
            Target::Display(display) => display.frame,
        }
    }

    pub fn display(&self) -> &DisplayGeometry {
        match self {
            Target::Window(_, display) | Target::Display(display) => display,
        }
    }
}

/// The selection as it stands (drawn, or a picked window or display).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selected {
    pub rect: Rect,
    pub display: DisplayGeometry,
    pub window_id: Option<u32>,
    pub is_full_screen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Nothing selected: the target under the pointer is highlighted.
    Choosing,
    /// The mouse is down, not dragged far enough yet to draw.
    Pressed { at: Point, previous: Option<Selected> },
    /// Drawing a rectangle from `anchor`.
    Drawing { anchor: Point, display: DisplayGeometry },
    /// A selection is made and can be changed (adjustable selections only).
    Adjusting,
    /// Dragging the selection.
    Moving { grab: Point, original: Rect },
    /// Dragging one of the handles.
    Resizing { handle: Handle, original: Rect },
}

/// How a gesture ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Confirm(AreaSelection),
    Cancel,
}

#[derive(Clone, Debug)]
pub struct SelectionModel {
    pub configuration: Configuration,
    pub displays: Vec<DisplayGeometry>,
    /// Front to back.
    pub windows: Vec<WindowCandidate>,
    phase: Phase,
    pointer: Point,
    selected: Option<Selected>,
    /// The bar's lock: handles keep the ratio without Shift.
    pub keeps_ratio: bool,
    /// Tab turns window picking off and on.
    picks_windows: bool,
    shift_down: bool,
    option_down: bool,
    space_down: bool,
}

impl SelectionModel {
    pub fn new(
        configuration: Configuration,
        displays: Vec<DisplayGeometry>,
        windows: Vec<WindowCandidate>,
        pointer: Point,
        initial_rect: Option<Rect>,
    ) -> SelectionModel {
        let mut model = SelectionModel {
            configuration,
            picks_windows: configuration.allows_windows,
            displays,
            windows,
            phase: Phase::Choosing,
            pointer,
            selected: None,
            keeps_ratio: false,
            shift_down: false,
            option_down: false,
            space_down: false,
        };
        if let Some(initial) = initial_rect
            && let Some(display) = space::display_showing_most_of(&initial, &model.displays).copied()
            && let Some(rect) = initial.intersection(&display.frame).map(|r| r.integral())
            && geometry::is_large_enough(&rect, configuration.minimum_size, &display.frame)
        {
            model.selected = Some(Selected { rect, display, window_id: None, is_full_screen: false });
            model.phase = Phase::Adjusting;
        }
        model
    }

    // MARK: State

    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn pointer(&self) -> Point {
        self.pointer
    }
    pub fn selected(&self) -> Option<&Selected> {
        self.selected.as_ref()
    }
    pub fn picks_windows(&self) -> bool {
        self.picks_windows
    }

    /// The target a click would pick, while nothing is being drawn or adjusted.
    pub fn hover_target(&self) -> Option<Target> {
        match self.phase {
            Phase::Choosing | Phase::Pressed { .. } => self.target_at(self.pointer),
            _ => None,
        }
    }

    /// The rectangle to show, if any (drawn or adjusted).
    pub fn current_rect(&self) -> Option<Rect> {
        match self.phase {
            Phase::Choosing | Phase::Pressed { .. } => None,
            _ => self.selected.map(|s| s.rect),
        }
    }

    /// Whether the handles and the bar show.
    pub fn shows_adjustment_controls(&self) -> bool {
        matches!(self.phase, Phase::Adjusting | Phase::Moving { .. } | Phase::Resizing { .. })
    }

    /// The display the pointer is on.
    pub fn pointer_display(&self) -> Option<&DisplayGeometry> {
        space::display_containing(self.pointer, &self.displays)
    }

    pub fn target_at(&self, point: Point) -> Option<Target> {
        let display = *space::display_containing(point, &self.displays)?;
        if self.picks_windows
            && let Some(window) = windows::topmost(point, &self.windows)
            && window.frame.intersection(&display.frame).is_some_and(|r| !r.is_empty())
        {
            return Some(Target::Window(window.clone(), display));
        }
        self.configuration.allows_full_screen.then_some(Target::Display(display))
    }

    /// The handle under `point` in an adjustable selection.
    pub fn handle_at(&self, point: Point) -> Option<Handle> {
        if !self.shows_adjustment_controls() {
            return None;
        }
        geometry::handle_at(point, &self.selected?.rect, self.configuration.handle_radius)
    }

    // MARK: Pointer

    pub fn pointer_moved(&mut self, point: Point) {
        self.pointer = point;
    }

    pub fn mouse_down(&mut self, point: Point, click_count: u32) -> Option<Outcome> {
        self.pointer = point;
        if self.phase == Phase::Adjusting
            && let Some(current) = self.selected
        {
            if let Some(handle) = self.handle_at(point) {
                self.phase = Phase::Resizing { handle, original: current.rect };
                return None;
            }
            if current.rect.contains(point) {
                if click_count >= 2 {
                    return self.confirm();
                }
                self.phase = Phase::Moving { grab: point, original: current.rect };
                return None;
            }
            self.phase = Phase::Pressed { at: point, previous: Some(current) };
            return None;
        }
        self.phase = Phase::Pressed { at: point, previous: self.selected };
        None
    }

    pub fn mouse_dragged(&mut self, point: Point) {
        let previous_pointer = self.pointer;
        self.pointer = point;
        match self.phase {
            Phase::Pressed { at: start, .. } => {
                if point.distance(start) < self.configuration.drag_threshold {
                    return;
                }
                let Some(display) = space::display_containing(start, &self.displays).copied() else { return };
                let anchor = geometry::clamped(start, &display.frame);
                self.phase = Phase::Drawing { anchor, display };
                self.update_drawing();
            }
            Phase::Drawing { anchor, display } => {
                if self.space_down
                    && let Some(rect) = self.selected.map(|s| s.rect)
                {
                    // Space: the rectangle follows the pointer instead of growing.
                    let moved = geometry::moved(&rect, point.x - previous_pointer.x, point.y - previous_pointer.y, &display.frame);
                    let shift = (moved.min_x() - rect.min_x(), moved.min_y() - rect.min_y());
                    if let Some(selected) = &mut self.selected {
                        selected.rect = moved;
                    }
                    self.phase = Phase::Drawing { anchor: Point::new(anchor.x + shift.0, anchor.y + shift.1), display };
                } else {
                    self.update_drawing();
                }
            }
            Phase::Moving { grab, original } => {
                let Some(display) = self.selected.map(|s| s.display) else { return };
                let moved = geometry::moved(&original, point.x - grab.x, point.y - grab.y, &display.frame);
                self.set_adjusted(moved);
            }
            Phase::Resizing { handle, original } => {
                let Some(display) = self.selected.map(|s| s.display) else { return };
                let resized = geometry::resized(
                    &original,
                    handle,
                    point,
                    self.shift_down || self.keeps_ratio,
                    self.option_down,
                    self.configuration.minimum_size,
                    &display.frame,
                );
                self.set_adjusted(resized);
            }
            Phase::Choosing | Phase::Adjusting => {}
        }
    }

    pub fn mouse_up(&mut self, point: Point) -> Option<Outcome> {
        self.pointer = point;
        match self.phase {
            Phase::Pressed { previous, .. } => {
                // A click: pick what's under the pointer.
                let Some(target) = self.target_at(point) else {
                    self.restore(previous);
                    return None;
                };
                self.selected = Some(selection_for(&target));
                self.finish_gesture()
            }
            Phase::Drawing { display, .. } => {
                let large_enough = self
                    .selected
                    .is_some_and(|s| geometry::is_large_enough(&s.rect, self.configuration.minimum_size, &display.frame));
                if !large_enough {
                    self.selected = None;
                    self.phase = Phase::Choosing;
                    return None;
                }
                self.finish_gesture()
            }
            Phase::Moving { .. } | Phase::Resizing { .. } => {
                self.phase = Phase::Adjusting;
                None
            }
            Phase::Choosing | Phase::Adjusting => None,
        }
    }

    /// A right click cancels.
    pub fn right_mouse_down(&mut self) -> Outcome {
        Outcome::Cancel
    }

    // MARK: Keyboard

    pub fn set_modifiers(&mut self, shift: bool, option: bool) {
        if shift == self.shift_down && option == self.option_down {
            return;
        }
        self.shift_down = shift;
        self.option_down = option;
        match self.phase {
            Phase::Drawing { .. } => self.update_drawing(),
            Phase::Resizing { .. } => self.mouse_dragged(self.pointer),
            _ => {}
        }
    }

    pub fn set_space(&mut self, down: bool) {
        if down == self.space_down {
            return;
        }
        self.space_down = down;
        if !down
            && let Phase::Drawing { display, .. } = self.phase
            && let Some(rect) = self.selected.map(|s| s.rect)
        {
            // Drawing goes on from the corner opposite the pointer.
            let anchor = geometry::anchor_opposite(&rect, self.pointer, self.option_down);
            self.phase = Phase::Drawing { anchor, display };
            self.update_drawing();
        }
    }

    /// Arrow keys (adjustable selections): `dx`/`dy` in points, y up.
    pub fn nudge(&mut self, dx: f64, dy: f64, resizing: bool) {
        if self.phase != Phase::Adjusting {
            return;
        }
        let Some(current) = self.selected else { return };
        let rect = geometry::nudged(&current.rect, dx, dy, resizing, self.configuration.minimum_size, &current.display.frame);
        self.set_adjusted(rect);
    }

    /// The size typed in the bar.
    pub fn set_size(&mut self, size: Size) {
        if !self.shows_adjustment_controls() {
            return;
        }
        let Some(current) = self.selected else { return };
        let rect = geometry::resized_to(&current.rect, size, self.configuration.minimum_size, &current.display.frame);
        self.set_adjusted(rect);
    }

    /// Tab: window picking off or on.
    pub fn toggle_window_picking(&mut self) {
        if self.configuration.allows_windows {
            self.picks_windows = !self.picks_windows;
        }
    }

    /// Return: the adjusted selection, or the target under the pointer when nothing is selected.
    pub fn confirm_from_keyboard(&mut self) -> Option<Outcome> {
        match self.phase {
            Phase::Adjusting => self.confirm(),
            Phase::Choosing => {
                let target = self.target_at(self.pointer)?;
                self.selected = Some(selection_for(&target));
                self.finish_gesture()
            }
            _ => None,
        }
    }

    /// The confirm button.
    pub fn confirm(&self) -> Option<Outcome> {
        let selected = self.selected?;
        Some(Outcome::Confirm(AreaSelection {
            rect: selected.rect,
            display_id: selected.display.display_id,
            window_id: selected.window_id,
            is_full_screen: selected.is_full_screen,
        }))
    }

    // MARK: Private

    /// A moved or resized selection: it's no longer a window or a display.
    fn set_adjusted(&mut self, rect: Rect) {
        if let Some(selected) = &mut self.selected
            && selected.rect != rect
        {
            selected.rect = rect;
            selected.window_id = None;
            selected.is_full_screen = false;
        }
    }

    fn update_drawing(&mut self) {
        let Phase::Drawing { anchor, display } = self.phase else { return };
        let rect = geometry::drawn_rect(anchor, self.pointer, self.shift_down, self.option_down, &display.frame);
        self.selected = Some(Selected { rect, display, window_id: None, is_full_screen: false });
    }

    /// A gesture made a selection: confirmed right away, or kept to adjust.
    fn finish_gesture(&mut self) -> Option<Outcome> {
        if self.configuration.is_adjustable {
            self.phase = Phase::Adjusting;
            return None;
        }
        self.confirm()
    }

    fn restore(&mut self, previous: Option<Selected>) {
        self.selected = previous;
        self.phase = if previous.is_none() { Phase::Choosing } else { Phase::Adjusting };
    }
}

fn selection_for(target: &Target) -> Selected {
    match target {
        Target::Window(window, display) => {
            Selected { rect: target.frame(), display: *display, window_id: Some(window.window_id), is_full_screen: false }
        }
        Target::Display(display) => Selected { rect: display.frame, display: *display, window_id: None, is_full_screen: true },
    }
}
