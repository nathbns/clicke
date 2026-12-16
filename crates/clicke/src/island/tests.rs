//! The island in the app: swipes, what it offers in this build, and the fallbacks when no
//! island is on screen (the app's own message and preview card show then).

use clicke_core::island::{IslandPhase, IslandSwipeTracker};
use rune::{GesturePhase, Tx, WheelEvent};

use super::overlay::{DropAction, QuickAction};
use super::*;
use crate::app::Clicke;
use crate::capture::demo;

fn wheel(dx: f32, dy: f32, phase: GesturePhase) -> WheelEvent {
    let mut event = WheelEvent::default();
    event.dx = dx;
    event.dy = dy;
    event.phase = phase;
    event.precise = true;
    event
}

#[test]
fn a_two_finger_swipe_follows_the_fingers() {
    let mut tracker = IslandSwipeTracker::default();
    assert_eq!(sensor::swipe(&mut tracker, &wheel(0.0, 10.0, GesturePhase::Began), true), None);
    assert_eq!(sensor::swipe(&mut tracker, &wheel(0.0, 10.0, GesturePhase::Moved), true), None);
    assert_eq!(sensor::swipe(&mut tracker, &wheel(0.0, 10.0, GesturePhase::Moved), true), Some(true));
    // One swipe per gesture.
    assert_eq!(sensor::swipe(&mut tracker, &wheel(0.0, 40.0, GesturePhase::Moved), true), None);

    // Without natural scrolling the content moves against the fingers.
    assert_eq!(sensor::swipe(&mut tracker, &wheel(0.0, 30.0, GesturePhase::Began), false), Some(false));
}

#[test]
fn sideways_mice_and_momentum_are_not_swipes() {
    let mut tracker = IslandSwipeTracker::default();
    assert_eq!(sensor::swipe(&mut tracker, &wheel(40.0, 30.0, GesturePhase::Began), true), None);
    let mut mouse = wheel(0.0, 40.0, GesturePhase::Began);
    mouse.precise = false;
    assert_eq!(sensor::swipe(&mut tracker, &mouse, true), None);
    let mut momentum = wheel(0.0, 40.0, GesturePhase::Moved);
    momentum.momentum = true;
    assert_eq!(sensor::swipe(&mut tracker, &momentum, true), None);
}

#[test]
fn the_home_panel_offers_the_captures_of_this_build() {
    let s = Clicke::new();
    let home = actions::home_model(&s);
    let ids: Vec<&str> = home.captures.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["area", "window", "screen", "text.capture"]);
    assert!(matches!(home.captures[0].action, QuickAction::Capture(clicke_core::settings::CaptureMode::Area)));
    // Scrolling capture is (recording isn't); no library, no history.
    assert_eq!(home.tools.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), [clicke_core::island::logic::tool_ids::SCROLLING_CAPTURE]);
    assert!(home.history.is_none());
    assert!(home.shelf.is_empty());
}

#[test]
fn dropped_images_go_to_the_shelf_once_there_is_one() {
    let mut s = Clicke::new();
    let actions: Vec<DropAction> = actions::drop_targets(&s).iter().map(|t| t.action).collect();
    // Annotate is in this build: its target comes before Pin's.
    assert_eq!(actions, [DropAction::Edit, DropAction::Tool("annotate.image"), DropAction::Tool("pin.image")]);
    s.island.hooks.add_to_shelf = Some(|_, _, _| true);
    let targets = actions::drop_targets(&s);
    assert_eq!(targets.iter().map(|t| t.action).collect::<Vec<_>>(), [DropAction::Shelf, DropAction::Edit, DropAction::Tool("annotate.image"), DropAction::Tool("pin.image")]);
    assert_eq!(targets[0].symbol, "tray.and.arrow.down");
}

#[test]
fn without_an_island_the_app_shows_messages_and_captures() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    assert!(!present_toast(&mut s, &crate::toast::Toast::success("Copied to Clipboard".into(), "doc.on.clipboard.fill"), &mut tx));
    let shot = crate::capture::Shot::make(demo::capture(), None).expect("a demo capture");
    assert!(!present_capture(&mut s, &shot, &mut tx));
    assert!(s.island.shots.is_empty());
}

#[test]
fn every_scene_shows_its_state() {
    let expected = [
        ("rest", IslandPhase::Idle),
        ("peek", IslandPhase::Peek),
        ("home", IslandPhase::Home),
        ("home-shelf", IslandPhase::Home),
        ("capture", IslandPhase::Capture),
        ("capture-hover", IslandPhase::Capture),
        ("banner", IslandPhase::ActivityCompact),
        ("compact", IslandPhase::ActivityCompact),
        ("expanded", IslandPhase::ActivityExpanded),
        ("drop", IslandPhase::Drop),
        ("drop-highlight", IslandPhase::Drop),
    ];
    for (name, phase) in expected {
        assert_eq!(scenes::phase_of(name), Some(phase), "{name}");
    }
}
