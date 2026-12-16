//! Port of `IslandStateMachineTests.swift` and `IslandSwipeTrackerTests`.

use std::collections::HashMap;

use super::*;

use IslandEvent as E;

fn machine(trigger: OpenTrigger) -> IslandStateMachine {
    IslandStateMachine::new(IslandConfiguration { open_trigger: trigger, ..IslandConfiguration::default() })
}

fn hover() -> IslandStateMachine {
    machine(OpenTrigger::Hover)
}

fn started(effects: &[IslandEffect]) -> HashMap<IslandTimer, f64> {
    effects
        .iter()
        .filter_map(|e| match e {
            IslandEffect::StartTimer(t, d) => Some((*t, *d)),
            _ => None,
        })
        .collect()
}

fn cancels(effects: &[IslandEffect], timer: IslandTimer) -> bool {
    effects.contains(&IslandEffect::CancelTimer(timer))
}

fn activity(new: bool, expanded: bool) -> IslandEvent {
    E::ActivityChanged { is_present: true, is_new: new, presents_expanded: expanded }
}

// MARK: Hover

#[test]
fn hover_peeks_then_opens() {
    let mut island = hover();
    let enter = island.handle(E::PointerEntered, 0.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert_eq!(started(&enter).get(&T::Peek), Some(&island.configuration.peek_delay));

    let peek = island.handle(E::TimerFired(T::Peek), 0.08);
    assert_eq!(island.phase(), IslandPhase::Peek);
    assert!(peek.contains(&IslandEffect::Haptic));
    assert_eq!(started(&peek).get(&T::Open), Some(&island.configuration.open_delay));

    island.handle(E::TimerFired(T::Open), 0.3);
    assert_eq!(island.phase(), IslandPhase::Home);
}

#[test]
fn leaving_before_the_peek_cancels_it() {
    let mut island = hover();
    island.handle(E::PointerEntered, 0.0);
    let exit = island.handle(E::PointerExited, 0.05);
    assert!(cancels(&exit, T::Peek));
    island.handle(E::TimerFired(T::Peek), 0.08);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

#[test]
fn leaving_the_peek_goes_back_to_rest() {
    let mut island = hover();
    island.handle(E::PointerEntered, 0.0);
    island.handle(E::TimerFired(T::Peek), 0.08);
    let exit = island.handle(E::PointerExited, 0.2);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert!(cancels(&exit, T::Open));
    island.handle(E::TimerFired(T::Open), 0.3);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

#[test]
fn leaving_along_the_top_waits_a_little_longer() {
    let mut island = hover();
    island.handle(E::Click, 0.0);
    island.handle(E::PointerEntered, 0.1);
    let exit = island.handle(E::PointerExitedAlongTop, 1.0);
    assert_eq!(started(&exit).get(&T::Close), Some(&island.configuration.top_edge_close_delay));
    assert!(island.configuration.top_edge_close_delay > island.configuration.close_delay);
    assert!(island.configuration.close_delay <= 0.15);
}

#[test]
fn closing_is_debounced() {
    let mut island = hover();
    island.handle(E::Click, 0.0);
    island.handle(E::PointerEntered, 0.1);
    assert_eq!(island.phase(), IslandPhase::Home);

    let exit = island.handle(E::PointerExited, 1.0);
    assert_eq!(started(&exit).get(&T::Close), Some(&island.configuration.close_delay));
    assert_eq!(island.phase(), IslandPhase::Home);

    let reenter = island.handle(E::PointerEntered, 1.1);
    assert!(cancels(&reenter, T::Close));

    island.handle(E::PointerExited, 2.0);
    island.handle(E::TimerFired(T::Close), 2.25);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

#[test]
fn click_mode_peeks_but_only_a_click_opens() {
    let mut island = machine(OpenTrigger::Click);
    island.handle(E::PointerEntered, 0.0);
    let peek = island.handle(E::TimerFired(T::Peek), 0.08);
    assert_eq!(island.phase(), IslandPhase::Peek);
    assert_eq!(started(&peek).get(&T::Open), None);
    island.handle(E::TimerFired(T::Open), 1.0);
    assert_eq!(island.phase(), IslandPhase::Peek);

    island.handle(E::Click, 1.2);
    assert_eq!(island.phase(), IslandPhase::Home);
}

#[test]
fn over_full_screen_apps_hover_does_nothing_but_a_click_still_opens() {
    let mut island = hover();
    island.handle(E::HoverOpeningAllowed(false), 0.0);
    assert!(started(&island.handle(E::PointerEntered, 0.0)).is_empty());
    island.handle(E::TimerFired(T::Peek), 0.1);
    assert_eq!(island.phase(), IslandPhase::Idle);

    island.handle(E::Click, 0.5);
    assert_eq!(island.phase(), IslandPhase::Home);
}

#[test]
fn disallowing_hover_leaves_the_peek() {
    let mut island = hover();
    island.handle(E::PointerEntered, 0.0);
    island.handle(E::TimerFired(T::Peek), 0.08);
    let effects = island.handle(E::HoverOpeningAllowed(false), 0.1);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert!(cancels(&effects, T::Open));
}

#[test]
fn busy_keeps_the_island_open() {
    let mut island = hover();
    island.handle(E::Click, 0.0);
    island.handle(E::PointerEntered, 0.0);
    island.handle(E::BusyChanged(true), 1.0);
    let exit = island.handle(E::PointerExited, 2.0);
    assert!(started(&exit).is_empty());
    island.handle(E::TimerFired(T::Close), 3.0);
    assert_eq!(island.phase(), IslandPhase::Home);

    let done = island.handle(E::BusyChanged(false), 4.0);
    assert!(started(&done).contains_key(&T::Close));
    island.handle(E::TimerFired(T::Close), 4.3);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

// MARK: Clicks, Swipes, Commands

#[test]
fn swipes_open_and_close() {
    let mut island = hover();
    island.handle(E::PointerEntered, 0.0);
    island.handle(E::SwipeDown, 0.05);
    assert_eq!(island.phase(), IslandPhase::Home);
    island.handle(E::SwipeUp, 1.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

#[test]
fn an_unattended_opening_closes_by_itself() {
    let mut island = hover();
    let effects = island.handle(E::OpenHome, 0.0);
    assert_eq!(island.phase(), IslandPhase::Home);
    assert_eq!(started(&effects).get(&T::Close), Some(&island.configuration.unattended_close_delay));

    island.handle(E::PointerEntered, 1.0);
    island.handle(E::TimerFired(T::Close), 4.0);
    assert_eq!(island.phase(), IslandPhase::Home);
}

#[test]
fn close_returns_to_the_activity() {
    let mut island = hover();
    island.handle(activity(true, false), 0.0);
    island.handle(E::OpenHome, 1.0);
    assert_eq!(island.phase(), IslandPhase::Home);
    island.handle(E::Close, 2.0);
    assert_eq!(island.phase(), IslandPhase::ActivityCompact);
}

// MARK: Activities

#[test]
fn activities_show_compact_then_expand_on_hover() {
    let mut island = hover();
    island.handle(activity(true, false), 0.0);
    assert_eq!(island.phase(), IslandPhase::ActivityCompact);

    let enter = island.handle(E::PointerEntered, 1.0);
    assert_eq!(started(&enter).get(&T::Open), Some(&island.configuration.activity_open_delay));
    island.handle(E::TimerFired(T::Open), 1.3);
    assert_eq!(island.phase(), IslandPhase::ActivityExpanded);

    island.handle(E::PointerExited, 2.0);
    island.handle(E::TimerFired(T::Close), 2.25);
    assert_eq!(island.phase(), IslandPhase::ActivityCompact);
}

#[test]
fn a_click_expands_a_compact_activity() {
    let mut island = machine(OpenTrigger::Click);
    island.handle(activity(true, false), 0.0);
    island.handle(E::PointerEntered, 1.0);
    island.handle(E::Click, 1.1);
    assert_eq!(island.phase(), IslandPhase::ActivityExpanded);
}

#[test]
fn a_new_activity_with_a_thumbnail_shows_expanded_for_a_moment() {
    let mut island = hover();
    let effects = island.handle(activity(true, true), 0.0);
    assert_eq!(island.phase(), IslandPhase::ActivityExpanded);
    assert_eq!(started(&effects).get(&T::ActivityCollapse), Some(&island.configuration.activity_alert_duration));
    island.handle(E::TimerFired(T::ActivityCollapse), 4.0);
    assert_eq!(island.phase(), IslandPhase::ActivityCompact);
}

#[test]
fn the_alert_stays_while_hovered() {
    let mut island = hover();
    island.handle(activity(true, true), 0.0);
    island.handle(E::PointerEntered, 1.0);
    island.handle(E::TimerFired(T::ActivityCollapse), 4.0);
    assert_eq!(island.phase(), IslandPhase::ActivityExpanded);
}

#[test]
fn the_end_of_an_activity_returns_to_rest() {
    let mut island = hover();
    island.handle(activity(true, false), 0.0);
    island.handle(E::Click, 1.0);
    assert_eq!(island.phase(), IslandPhase::ActivityExpanded);
    island.handle(E::ActivityChanged { is_present: false, is_new: true, presents_expanded: false }, 2.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
}

#[test]
fn the_home_panel_stays_when_an_activity_starts() {
    let mut island = hover();
    island.handle(E::OpenHome, 0.0);
    island.handle(activity(true, true), 1.0);
    assert_eq!(island.phase(), IslandPhase::Home);
    assert_eq!(island.resting_phase(), IslandPhase::ActivityCompact);
}

// MARK: Captures

#[test]
fn a_capture_collapses_after_its_duration() {
    let mut island = hover();
    let effects = island.handle(E::CaptureArrived, 0.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
    assert_eq!(started(&effects).get(&T::CaptureCollapse), Some(&island.configuration.capture_duration));

    island.handle(E::TimerFired(T::CaptureCollapse), 5.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert!(!island.has_capture());
}

#[test]
fn hovering_pauses_the_capture_and_keeps_the_time_left() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    let enter = island.handle(E::PointerEntered, 1.0);
    assert!(cancels(&enter, T::CaptureCollapse));

    // 4 s were left when the pointer arrived.
    let exit = island.handle(E::PointerExited, 30.0);
    assert_eq!(started(&exit).get(&T::CaptureCollapse), Some(&4.0));
}

#[test]
fn the_capture_keeps_a_minimum_time_after_hover() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    island.handle(E::PointerEntered, 4.5);
    let exit = island.handle(E::PointerExited, 6.0);
    assert_eq!(started(&exit).get(&T::CaptureCollapse), Some(&island.configuration.capture_minimum_remaining));
}

#[test]
fn a_stale_collapse_does_nothing_while_hovered() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    island.handle(E::PointerEntered, 1.0);
    island.handle(E::TimerFired(T::CaptureCollapse), 5.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
}

#[test]
fn a_capture_takes_over_the_home_panel_then_returns_to_the_activity() {
    let mut island = hover();
    island.handle(activity(true, false), 0.0);
    island.handle(E::OpenHome, 1.0);
    island.handle(E::CaptureArrived, 2.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
    island.handle(E::CaptureDismissed, 3.0);
    assert_eq!(island.phase(), IslandPhase::ActivityCompact);
}

#[test]
fn swiping_up_dismisses_the_capture() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    let effects = island.handle(E::SwipeUp, 1.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert!(cancels(&effects, T::CaptureCollapse));
}

#[test]
fn a_save_panel_holds_the_capture() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    let busy = island.handle(E::BusyChanged(true), 1.0);
    assert!(cancels(&busy, T::CaptureCollapse));
    island.handle(E::TimerFired(T::CaptureCollapse), 5.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
    let done = island.handle(E::BusyChanged(false), 20.0);
    assert_eq!(started(&done).get(&T::CaptureCollapse), Some(&4.0));
}

// MARK: Drags

#[test]
fn dragging_opens_the_drop_targets_then_returns() {
    let mut island = hover();
    island.handle(E::DragEntered, 0.0);
    assert_eq!(island.phase(), IslandPhase::Drop);
    assert!(island.is_dragging());
    island.handle(E::DragExited, 1.0);
    assert_eq!(island.phase(), IslandPhase::Idle);
    assert!(!island.is_dragging());
}

#[test]
fn a_drag_pauses_the_capture_card() {
    let mut island = hover();
    island.handle(E::CaptureArrived, 0.0);
    let enter = island.handle(E::DragEntered, 1.0);
    assert_eq!(island.phase(), IslandPhase::Drop);
    assert!(cancels(&enter, T::CaptureCollapse));

    let end = island.handle(E::DragEnded, 10.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
    assert_eq!(started(&end).get(&T::CaptureCollapse), Some(&4.0));
}

#[test]
fn a_capture_arriving_during_a_drag_waits_for_the_drop() {
    let mut island = hover();
    island.handle(E::DragEntered, 0.0);
    let arrival = island.handle(E::CaptureArrived, 1.0);
    assert_eq!(island.phase(), IslandPhase::Drop);
    assert!(started(&arrival).is_empty());
    island.handle(E::DragEnded, 2.0);
    assert_eq!(island.phase(), IslandPhase::Capture);
}

#[test]
fn hover_does_not_close_the_drop_targets() {
    let mut island = hover();
    island.handle(E::DragEntered, 0.0);
    island.handle(E::PointerEntered, 0.5);
    island.handle(E::PointerExited, 1.0);
    island.handle(E::TimerFired(T::Close), 2.0);
    assert_eq!(island.phase(), IslandPhase::Drop);
}

// MARK: Swipes

#[test]
fn swipe_tracker_reports_one_swipe_per_gesture() {
    let mut tracker = IslandSwipeTracker::default();
    assert_eq!(tracker.record(10.0), None);
    assert_eq!(tracker.record(20.0), Some(true));
    assert_eq!(tracker.record(40.0), None);
}

#[test]
fn swipe_tracker_up_is_negative() {
    let mut tracker = IslandSwipeTracker::default();
    assert_eq!(tracker.record(-IslandSwipeTracker::THRESHOLD), Some(false));
}

#[test]
fn swipe_tracker_small_back_and_forth_is_not_a_swipe() {
    let mut tracker = IslandSwipeTracker::default();
    assert_eq!(tracker.record(15.0), None);
    assert_eq!(tracker.record(-15.0), None);
    assert_eq!(tracker.record(10.0), None);
}

#[test]
fn open_phases_cast_a_shadow() {
    assert!(IslandPhase::Home.is_open());
    assert!(IslandPhase::Drop.is_open());
    assert!(!IslandPhase::Peek.is_open());
    assert!(!IslandPhase::ActivityCompact.is_open());
}
