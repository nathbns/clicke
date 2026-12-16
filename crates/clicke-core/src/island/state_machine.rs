//! What the island shows, decided from what happens: the pointer, clicks, swipes, activities,
//! captures, drags and timers. A plain value with no clock and no UI: the island feeds it events
//! ([`IslandStateMachine::handle`]) and performs the effects it returns (start or cancel a
//! timer, a haptic tap). Port of `IslandStateMachine.swift`.

/// What the island is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IslandPhase {
    /// At rest: the hardware notch (or nothing, on a screen without one).
    Idle,
    /// The pointer rests on it: slightly larger, about to open.
    Peek,
    /// The home panel: quick captures and the shelf.
    Home,
    /// The current activity, compact (wings on both sides of the notch).
    ActivityCompact,
    /// The current activity, expanded.
    ActivityExpanded,
    /// A new capture hanging under the notch.
    Capture,
    /// Files are dragged over it: the drop targets.
    Drop,
}

impl IslandPhase {
    /// Whether the panel shows content the user interacts with (it casts a shadow).
    pub fn is_open(self) -> bool {
        matches!(self, IslandPhase::Home | IslandPhase::ActivityExpanded | IslandPhase::Capture | IslandPhase::Drop)
    }
}

/// How the island opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OpenTrigger {
    Hover,
    Click,
}

/// Timers the island runs for the machine. Each fires [`IslandEvent::TimerFired`] once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IslandTimer {
    /// Hover intent: idle → peek.
    Peek,
    /// Hover dwell: peek → home, compact → expanded activity.
    Open,
    /// Debounced close after the pointer left.
    Close,
    /// A capture card collapses into the shelf.
    CaptureCollapse,
    /// A new activity shown expanded shrinks to compact.
    ActivityCollapse,
}

impl IslandTimer {
    pub const ALL: [IslandTimer; 5] =
        [IslandTimer::Peek, IslandTimer::Open, IslandTimer::Close, IslandTimer::CaptureCollapse, IslandTimer::ActivityCollapse];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IslandEvent {
    PointerEntered,
    /// The pointer left downward or sideways below the menu bar.
    PointerExited,
    /// The pointer left along the top of the screen, where it jitters at the edge.
    PointerExitedAlongTop,
    /// A click on the island outside its buttons.
    Click,
    /// Two fingers down (opens) or up (closes) on the trackpad.
    SwipeDown,
    SwipeUp,
    TimerFired(IslandTimer),
    /// The current activity changed. `is_new`: a different activity than before.
    /// `presents_expanded`: it shows expanded for a moment (e.g. it carries a thumbnail).
    ActivityChanged { is_present: bool, is_new: bool, presents_expanded: bool },
    CaptureArrived,
    /// The capture card closed (Close, an action, swipe up).
    CaptureDismissed,
    /// Files are dragged near the island, or left again.
    DragEntered,
    DragExited,
    /// The drag ended (dropped somewhere, or cancelled).
    DragEnded,
    /// A menu, a Save panel or a drag out keeps the island open while it lasts.
    BusyChanged(bool),
    /// Close what's open (an action ran, a capture starts).
    Close,
    /// Whether hovering may open it (`false` over full-screen apps, unless allowed).
    HoverOpeningAllowed(bool),
    /// Opens the home panel without the pointer (a command, "Try the notch").
    OpenHome,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IslandEffect {
    StartTimer(IslandTimer, f64),
    CancelTimer(IslandTimer),
    /// A light tap on the trackpad (if the user wants haptics).
    Haptic,
}

/// Delays and durations, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandConfiguration {
    pub open_trigger: OpenTrigger,
    /// Hover before the island peeks.
    pub peek_delay: f64,
    /// Hover after the peek before it opens (≈0.3 s in all).
    pub open_delay: f64,
    /// Hover on a compact activity before it expands.
    pub activity_open_delay: f64,
    /// How long it stays open after the pointer leaves (research: ≈ 100 ms).
    pub close_delay: f64,
    /// The same when the pointer leaves along the top of the screen (no flicker at the edge).
    pub top_edge_close_delay: f64,
    /// How long a capture card stays when not hovered.
    pub capture_duration: f64,
    /// Time left to a capture card the pointer leaves, at least.
    pub capture_minimum_remaining: f64,
    /// How long a new activity shows expanded.
    pub activity_alert_duration: f64,
    /// How long the home panel stays when opened without the pointer on it.
    pub unattended_close_delay: f64,
}

impl Default for IslandConfiguration {
    fn default() -> Self {
        IslandConfiguration {
            open_trigger: OpenTrigger::Hover,
            peek_delay: 0.08,
            open_delay: 0.22,
            activity_open_delay: 0.3,
            close_delay: 0.15,
            top_edge_close_delay: 0.25,
            capture_duration: 5.0,
            capture_minimum_remaining: 2.0,
            activity_alert_duration: 4.0,
            unattended_close_delay: 4.0,
        }
    }
}

type Effects = Vec<IslandEffect>;

use IslandEffect::{CancelTimer, StartTimer};
use IslandPhase as P;
use IslandTimer as T;

#[derive(Clone, Debug, PartialEq)]
pub struct IslandStateMachine {
    pub configuration: IslandConfiguration,
    phase: IslandPhase,
    is_hovered: bool,
    has_activity: bool,
    has_capture: bool,
    is_dragging: bool,
    is_busy: bool,
    hover_opening_allowed: bool,
    /// The capture card's countdown: time left, and when it last started counting.
    capture_remaining: f64,
    capture_countdown_start: Option<f64>,
}

impl Default for IslandStateMachine {
    fn default() -> Self {
        IslandStateMachine::new(IslandConfiguration::default())
    }
}

impl IslandStateMachine {
    pub fn new(configuration: IslandConfiguration) -> IslandStateMachine {
        IslandStateMachine {
            configuration,
            phase: P::Idle,
            is_hovered: false,
            has_activity: false,
            has_capture: false,
            is_dragging: false,
            is_busy: false,
            hover_opening_allowed: true,
            capture_remaining: 0.0,
            capture_countdown_start: None,
        }
    }

    pub fn phase(&self) -> IslandPhase { self.phase }
    pub fn is_hovered(&self) -> bool { self.is_hovered }
    pub fn has_activity(&self) -> bool { self.has_activity }
    pub fn has_capture(&self) -> bool { self.has_capture }
    pub fn is_dragging(&self) -> bool { self.is_dragging }
    pub fn is_busy(&self) -> bool { self.is_busy }
    pub fn hover_opening_allowed(&self) -> bool { self.hover_opening_allowed }

    /// Where the island returns when nothing holds it open.
    pub fn resting_phase(&self) -> IslandPhase {
        if self.has_capture {
            P::Capture
        } else if self.has_activity {
            P::ActivityCompact
        } else {
            P::Idle
        }
    }

    /// Applies `event` at time `now` (seconds, any monotonic origin) and returns what to do.
    pub fn handle(&mut self, event: IslandEvent, now: f64) -> Effects {
        match event {
            IslandEvent::PointerEntered => self.pointer_entered(now),
            IslandEvent::PointerExited => self.pointer_exited(now, self.configuration.close_delay),
            IslandEvent::PointerExitedAlongTop => self.pointer_exited(now, self.configuration.top_edge_close_delay),
            IslandEvent::Click => self.click(),
            IslandEvent::SwipeDown => self.swipe_down(),
            IslandEvent::SwipeUp => self.swipe_up(),
            IslandEvent::TimerFired(timer) => self.timer_fired(timer, now),
            IslandEvent::ActivityChanged { is_present, is_new, presents_expanded } => {
                self.activity_changed(is_present, is_new, presents_expanded)
            }
            IslandEvent::CaptureArrived => self.capture_arrived(now),
            IslandEvent::CaptureDismissed => self.dismiss_capture(),
            IslandEvent::DragEntered => self.drag_entered(now),
            IslandEvent::DragExited | IslandEvent::DragEnded => self.drag_ended(now),
            IslandEvent::BusyChanged(busy) => self.busy_changed(busy, now),
            IslandEvent::Close => self.close(),
            IslandEvent::HoverOpeningAllowed(allowed) => self.set_hover_opening_allowed(allowed),
            IslandEvent::OpenHome => self.open_home(),
        }
    }

    fn pointer_entered(&mut self, now: f64) -> Effects {
        if self.is_hovered {
            return vec![];
        }
        self.is_hovered = true;
        match self.phase {
            P::Idle => {
                if !self.hover_opening_allowed {
                    return vec![];
                }
                vec![StartTimer(T::Peek, self.configuration.peek_delay)]
            }
            P::ActivityCompact => {
                if !self.hover_opening_allowed || self.configuration.open_trigger != OpenTrigger::Hover {
                    return vec![];
                }
                vec![StartTimer(T::Open, self.configuration.activity_open_delay)]
            }
            P::Home | P::ActivityExpanded => vec![CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)],
            P::Capture => self.pause_capture_countdown(now),
            P::Peek | P::Drop => vec![],
        }
    }

    fn pointer_exited(&mut self, now: f64, close_delay: f64) -> Effects {
        if !self.is_hovered {
            return vec![];
        }
        self.is_hovered = false;
        match self.phase {
            P::Idle => vec![CancelTimer(T::Peek)],
            P::Peek => {
                self.phase = self.resting_phase();
                vec![CancelTimer(T::Peek), CancelTimer(T::Open)]
            }
            P::ActivityCompact => vec![CancelTimer(T::Open)],
            P::Home | P::ActivityExpanded => {
                if self.is_busy {
                    return vec![];
                }
                vec![StartTimer(T::Close, close_delay)]
            }
            P::Capture => self.resume_capture_countdown(now),
            P::Drop => vec![],
        }
    }

    fn click(&mut self) -> Effects {
        match self.phase {
            P::Idle | P::Peek => {
                self.phase = P::Home;
                let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open), CancelTimer(T::Close)];
                if !self.is_hovered {
                    // Pressed with VoiceOver or a keyboard: nothing will move away from it.
                    effects.push(StartTimer(T::Close, self.configuration.unattended_close_delay));
                }
                effects
            }
            P::ActivityCompact => {
                self.phase = P::ActivityExpanded;
                let mut effects = vec![CancelTimer(T::Open), CancelTimer(T::Close)];
                if !self.is_hovered {
                    effects.push(StartTimer(T::Close, self.configuration.unattended_close_delay));
                }
                effects
            }
            P::Home | P::ActivityExpanded | P::Capture | P::Drop => vec![],
        }
    }

    fn swipe_down(&mut self) -> Effects {
        match self.phase {
            P::Idle | P::Peek | P::ActivityCompact => self.click(),
            P::Home | P::ActivityExpanded | P::Capture | P::Drop => vec![],
        }
    }

    fn swipe_up(&mut self) -> Effects {
        match self.phase {
            P::Home | P::ActivityExpanded => {
                self.phase = self.resting_phase();
                vec![CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)]
            }
            P::Capture => self.dismiss_capture(),
            P::Idle | P::Peek | P::ActivityCompact | P::Drop => vec![],
        }
    }

    fn timer_fired(&mut self, timer: IslandTimer, _now: f64) -> Effects {
        match timer {
            T::Peek => {
                if self.phase != P::Idle || !self.is_hovered || !self.hover_opening_allowed {
                    return vec![];
                }
                self.phase = P::Peek;
                let mut effects = vec![IslandEffect::Haptic];
                if self.configuration.open_trigger == OpenTrigger::Hover {
                    effects.push(StartTimer(T::Open, self.configuration.open_delay));
                }
                effects
            }
            T::Open => {
                if !self.is_hovered || self.configuration.open_trigger != OpenTrigger::Hover {
                    return vec![];
                }
                match self.phase {
                    P::Peek => self.phase = P::Home,
                    P::ActivityCompact => self.phase = P::ActivityExpanded,
                    _ => {}
                }
                vec![]
            }
            T::Close => {
                if self.is_hovered || self.is_busy || !matches!(self.phase, P::Home | P::ActivityExpanded) {
                    return vec![];
                }
                self.phase = self.resting_phase();
                vec![]
            }
            T::CaptureCollapse => {
                if !self.has_capture || self.is_hovered || self.is_busy {
                    return vec![];
                }
                self.dismiss_capture()
            }
            T::ActivityCollapse => {
                if self.phase != P::ActivityExpanded || self.is_hovered || self.is_busy {
                    return vec![];
                }
                self.phase = self.resting_phase();
                vec![]
            }
        }
    }

    fn activity_changed(&mut self, is_present: bool, is_new: bool, presents_expanded: bool) -> Effects {
        self.has_activity = is_present;
        let alert = self.configuration.activity_alert_duration;
        match self.phase {
            P::Idle | P::Peek => {
                if !is_present {
                    return vec![];
                }
                if is_new && presents_expanded {
                    self.phase = P::ActivityExpanded;
                    return vec![CancelTimer(T::Peek), CancelTimer(T::Open), StartTimer(T::ActivityCollapse, alert)];
                }
                self.phase = P::ActivityCompact;
                let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open)];
                if self.is_hovered && self.hover_opening_allowed && self.configuration.open_trigger == OpenTrigger::Hover {
                    effects.push(StartTimer(T::Open, self.configuration.activity_open_delay));
                }
                effects
            }
            P::ActivityCompact => {
                if !is_present {
                    self.phase = self.resting_phase();
                    return vec![CancelTimer(T::Open)];
                }
                if is_new && presents_expanded {
                    self.phase = P::ActivityExpanded;
                    return vec![CancelTimer(T::Open), StartTimer(T::ActivityCollapse, alert)];
                }
                vec![]
            }
            P::ActivityExpanded => {
                if !is_present {
                    self.phase = self.resting_phase();
                    return vec![CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
                }
                if is_new && presents_expanded && !self.is_hovered {
                    return vec![StartTimer(T::ActivityCollapse, alert)];
                }
                vec![]
            }
            // The home panel shows the activity in its header; the others keep the stage.
            P::Home | P::Capture | P::Drop => vec![],
        }
    }

    fn capture_arrived(&mut self, now: f64) -> Effects {
        self.has_capture = true;
        self.capture_remaining = self.configuration.capture_duration;
        self.capture_countdown_start = None;
        let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open), CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
        if self.phase == P::Drop {
            // Shown once the drag is over.
            return effects;
        }
        self.phase = P::Capture;
        effects.extend(self.start_capture_countdown(now));
        effects
    }

    fn dismiss_capture(&mut self) -> Effects {
        if !self.has_capture {
            return vec![];
        }
        self.has_capture = false;
        self.capture_countdown_start = None;
        if self.phase == P::Capture {
            self.phase = self.resting_phase();
        }
        vec![CancelTimer(T::CaptureCollapse)]
    }

    fn drag_entered(&mut self, now: f64) -> Effects {
        if self.is_dragging {
            return vec![];
        }
        self.is_dragging = true;
        let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open), CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
        if self.phase == P::Capture {
            effects.extend(self.pause_capture_countdown(now));
        }
        self.phase = P::Drop;
        effects
    }

    fn drag_ended(&mut self, now: f64) -> Effects {
        if !self.is_dragging {
            return vec![];
        }
        self.is_dragging = false;
        if self.phase != P::Drop {
            return vec![];
        }
        self.phase = self.resting_phase();
        if self.phase == P::Capture && !self.is_hovered && !self.is_busy {
            return self.start_capture_countdown(now);
        }
        vec![]
    }

    fn busy_changed(&mut self, busy: bool, now: f64) -> Effects {
        if busy == self.is_busy {
            return vec![];
        }
        self.is_busy = busy;
        if busy {
            let mut effects = vec![CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
            effects.extend(self.pause_capture_countdown(now));
            return effects;
        }
        if self.is_hovered {
            return vec![];
        }
        match self.phase {
            P::Home | P::ActivityExpanded => vec![StartTimer(T::Close, self.configuration.close_delay)],
            P::Capture => self.resume_capture_countdown(now),
            _ => vec![],
        }
    }

    fn close(&mut self) -> Effects {
        let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open), CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
        match self.phase {
            P::Capture => {
                effects.extend(self.dismiss_capture());
                effects
            }
            P::Peek | P::Home | P::ActivityExpanded => {
                self.phase = self.resting_phase();
                effects
            }
            P::Idle | P::ActivityCompact | P::Drop => vec![],
        }
    }

    fn open_home(&mut self) -> Effects {
        match self.phase {
            P::Idle | P::Peek | P::ActivityCompact | P::ActivityExpanded => {
                self.phase = P::Home;
                let mut effects = vec![CancelTimer(T::Peek), CancelTimer(T::Open), CancelTimer(T::Close), CancelTimer(T::ActivityCollapse)];
                if !self.is_hovered && !self.is_busy {
                    effects.push(StartTimer(T::Close, self.configuration.unattended_close_delay));
                }
                effects
            }
            P::Home | P::Capture | P::Drop => vec![],
        }
    }

    fn set_hover_opening_allowed(&mut self, allowed: bool) -> Effects {
        if allowed == self.hover_opening_allowed {
            return vec![];
        }
        self.hover_opening_allowed = allowed;
        if allowed {
            return vec![];
        }
        if self.phase == P::Peek {
            self.phase = self.resting_phase();
        }
        vec![CancelTimer(T::Peek), CancelTimer(T::Open)]
    }

    // MARK: Capture Countdown

    fn start_capture_countdown(&mut self, now: f64) -> Effects {
        if !self.has_capture || self.is_hovered || self.is_busy || self.capture_countdown_start.is_some() {
            return vec![];
        }
        self.capture_countdown_start = Some(now);
        vec![StartTimer(T::CaptureCollapse, self.capture_remaining)]
    }

    fn pause_capture_countdown(&mut self, now: f64) -> Effects {
        let Some(start) = self.capture_countdown_start.take() else { return vec![] };
        self.capture_remaining = (self.capture_remaining - (now - start)).max(self.configuration.capture_minimum_remaining);
        vec![CancelTimer(T::CaptureCollapse)]
    }

    fn resume_capture_countdown(&mut self, now: f64) -> Effects {
        if self.phase != P::Capture {
            return vec![];
        }
        self.start_capture_countdown(now)
    }
}

/// Turns two-finger scrolls into one swipe per gesture (up or down), once the fingers travelled
/// [`IslandSwipeTracker::THRESHOLD`] points. Port of `IslandSwipeTracker`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IslandSwipeTracker {
    accumulated: f64,
    has_fired: bool,
}

impl IslandSwipeTracker {
    /// Finger travel (points) that counts as a swipe.
    pub const THRESHOLD: f64 = 26.0;

    /// A new gesture starts (or the last one ended): count from zero.
    pub fn reset(&mut self) {
        self.accumulated = 0.0;
        self.has_fired = false;
    }

    /// Adds finger travel (positive: down) and reports a swipe once it passes the threshold:
    /// `Some(true)` down, `Some(false)` up, `None` while undecided.
    pub fn record(&mut self, fingers_down: f64) -> Option<bool> {
        if self.has_fired {
            return None;
        }
        self.accumulated += fingers_down;
        if self.accumulated >= Self::THRESHOLD {
            self.has_fired = true;
            return Some(true);
        }
        if self.accumulated <= -Self::THRESHOLD {
            self.has_fired = true;
            return Some(false);
        }
        None
    }
}

#[cfg(test)]
#[path = "state_machine_tests.rs"]
mod tests;
