//! The selection's state machine: what clicks, drags, keys and modifiers do (ports
//! `SelectionModelTests`), and what each overlay draws from it.

use super::geometry::{Point, Rect, Size};
use super::model::{AreaSelection, Configuration, Outcome, Phase, SelectionModel, Target};
use super::overlay::{self, Badge, Highlight, PointerLook};
use super::space::DisplayGeometry;
use super::windows::WindowCandidate;
use super::Handle;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A 1512 × 982 Retina laptop and, on its left, a 1920 × 1080 display at 1×, lower.
const LAPTOP: DisplayGeometry = DisplayGeometry { display_id: 1, frame: Rect::new(0.0, 0.0, 1512.0, 982.0), scale: 2.0 };
const EXTERNAL: DisplayGeometry = DisplayGeometry { display_id: 2, frame: Rect::new(-1920.0, -200.0, 1920.0, 1080.0), scale: 1.0 };

fn window() -> WindowCandidate {
    WindowCandidate { window_id: 42, frame: r(100.0, 100.0, 800.0, 600.0), layer: 0, owner_pid: 7, owner_name: "Safari".into() }
}
fn menu() -> WindowCandidate {
    WindowCandidate { window_id: 43, frame: r(150.0, 500.0, 200.0, 300.0), layer: 101, owner_pid: 7, owner_name: "Safari".into() }
}

fn model_with(adjustable: bool, windows: bool, full_screen: bool, initial: Option<Rect>) -> SelectionModel {
    let configuration = Configuration { is_adjustable: adjustable, allows_windows: windows, allows_full_screen: full_screen, ..Configuration::default() };
    SelectionModel::new(configuration, vec![LAPTOP, EXTERNAL], vec![menu(), window()], p(1200.0, 900.0), initial)
}
fn model() -> SelectionModel {
    model_with(false, true, true, None)
}
fn adjustable(initial: Option<Rect>) -> SelectionModel {
    model_with(true, true, true, initial)
}
fn area(rect: Rect, display_id: u32) -> Outcome {
    Outcome::Confirm(AreaSelection { rect, display_id, window_id: None, is_full_screen: false })
}

// MARK: Picking

#[test]
fn hover_targets_the_front_window_then_the_display() {
    let mut model = model();
    model.pointer_moved(p(200.0, 600.0));
    assert_eq!(model.hover_target(), Some(Target::Window(menu(), LAPTOP)));
    model.pointer_moved(p(500.0, 300.0));
    assert_eq!(model.hover_target(), Some(Target::Window(window(), LAPTOP)));
    model.pointer_moved(p(1300.0, 900.0));
    assert_eq!(model.hover_target(), Some(Target::Display(LAPTOP)));
    model.pointer_moved(p(-500.0, 0.0));
    assert_eq!(model.hover_target(), Some(Target::Display(EXTERNAL)));
}

#[test]
fn clicking_a_window_picks_it() {
    let mut model = model();
    assert_eq!(model.mouse_down(p(500.0, 300.0), 1), None);
    let outcome = model.mouse_up(p(501.0, 301.0));
    assert_eq!(outcome, Some(Outcome::Confirm(AreaSelection { rect: window().frame, display_id: 1, window_id: Some(42), is_full_screen: false })));
}

#[test]
fn clicking_the_desktop_picks_the_display() {
    let mut model = model();
    model.mouse_down(p(-100.0, 100.0), 1);
    let outcome = model.mouse_up(p(-100.0, 100.0));
    assert_eq!(outcome, Some(Outcome::Confirm(AreaSelection { rect: EXTERNAL.frame, display_id: 2, window_id: None, is_full_screen: true })));
}

#[test]
fn without_full_screen_a_click_on_the_desktop_does_nothing() {
    let mut model = model_with(false, true, false, None);
    model.mouse_down(p(1300.0, 900.0), 1);
    assert_eq!(model.mouse_up(p(1300.0, 900.0)), None);
    assert_eq!(model.phase(), Phase::Choosing);
}

#[test]
fn tab_turns_window_picking_off() {
    let mut model = model();
    model.toggle_window_picking();
    model.mouse_down(p(500.0, 300.0), 1);
    let outcome = model.mouse_up(p(500.0, 300.0));
    assert_eq!(outcome, Some(Outcome::Confirm(AreaSelection { rect: LAPTOP.frame, display_id: 1, window_id: None, is_full_screen: true })));
}

#[test]
fn return_picks_what_is_under_the_pointer() {
    let mut model = model();
    model.pointer_moved(p(500.0, 300.0));
    let outcome = model.confirm_from_keyboard();
    assert_eq!(outcome, Some(Outcome::Confirm(AreaSelection { rect: window().frame, display_id: 1, window_id: Some(42), is_full_screen: false })));
}

#[test]
fn a_window_partly_off_screen_is_cut_to_its_display() {
    let wide = WindowCandidate { window_id: 9, frame: r(1400.0, 100.0, 400.0, 300.0), layer: 0, owner_pid: 7, owner_name: "Notes".into() };
    let mut model = SelectionModel::new(Configuration::default(), vec![LAPTOP], vec![wide], p(0.0, 0.0), None);
    model.mouse_down(p(1450.0, 200.0), 1);
    let outcome = model.mouse_up(p(1450.0, 200.0));
    assert_eq!(outcome, Some(Outcome::Confirm(AreaSelection { rect: r(1400.0, 100.0, 112.0, 300.0), display_id: 1, window_id: Some(9), is_full_screen: false })));
}

// MARK: Drawing

#[test]
fn dragging_draws_and_confirms() {
    let mut model = model();
    model.mouse_down(p(200.0, 200.0), 1);
    model.mouse_dragged(p(202.0, 201.0));
    assert!(matches!(model.phase(), Phase::Pressed { .. }), "below the drag threshold");
    model.mouse_dragged(p(400.0, 350.0));
    assert_eq!(model.current_rect(), Some(r(200.0, 200.0, 200.0, 150.0)));
    assert_eq!(model.mouse_up(p(400.0, 350.0)), Some(area(r(200.0, 200.0, 200.0, 150.0), 1)));
}

#[test]
fn a_tiny_drag_is_forgotten() {
    let mut model = model();
    model.mouse_down(p(200.0, 200.0), 1);
    model.mouse_dragged(p(210.0, 205.0));
    assert_eq!(model.mouse_up(p(210.0, 205.0)), None);
    assert_eq!(model.phase(), Phase::Choosing);
    assert_eq!(model.current_rect(), None);
}

#[test]
fn a_drag_stays_on_the_display_it_started_on() {
    let mut model = model();
    model.mouse_down(p(100.0, 100.0), 1);
    model.mouse_dragged(p(-800.0, 500.0));
    assert_eq!(model.current_rect(), Some(r(0.0, 100.0, 100.0, 400.0)));
    assert_eq!(model.selected().map(|s| s.display), Some(LAPTOP));
}

#[test]
fn modifiers_apply_while_drawing() {
    let mut model = model();
    model.mouse_down(p(500.0, 500.0), 1);
    model.mouse_dragged(p(700.0, 550.0));
    model.set_modifiers(true, false);
    assert_eq!(model.current_rect(), Some(r(500.0, 500.0, 200.0, 200.0)));
    model.set_modifiers(false, true);
    assert_eq!(model.current_rect(), Some(r(300.0, 450.0, 400.0, 100.0)));
}

#[test]
fn space_moves_the_rectangle_while_drawing() {
    let mut model = model();
    model.mouse_down(p(100.0, 100.0), 1);
    model.mouse_dragged(p(300.0, 200.0));
    model.set_space(true);
    model.mouse_dragged(p(350.0, 260.0));
    assert_eq!(model.current_rect(), Some(r(150.0, 160.0, 200.0, 100.0)));
    model.set_space(false);
    // Drawing goes on from the opposite corner.
    model.mouse_dragged(p(400.0, 300.0));
    assert_eq!(model.current_rect(), Some(r(150.0, 160.0, 250.0, 140.0)));
}

#[test]
fn right_click_cancels() {
    assert_eq!(model().right_mouse_down(), Outcome::Cancel);
}

// MARK: Adjusting

#[test]
fn adjustable_selections_wait_for_return() {
    let mut model = adjustable(None);
    model.mouse_down(p(200.0, 200.0), 1);
    model.mouse_dragged(p(500.0, 400.0));
    assert_eq!(model.mouse_up(p(500.0, 400.0)), None);
    assert_eq!(model.phase(), Phase::Adjusting);
    assert!(model.shows_adjustment_controls());

    // Move it by dragging inside.
    model.mouse_down(p(300.0, 300.0), 1);
    model.mouse_dragged(p(350.0, 280.0));
    model.mouse_up(p(350.0, 280.0));
    assert_eq!(model.current_rect(), Some(r(250.0, 180.0, 300.0, 200.0)));

    // Resize it by its top-right handle.
    model.mouse_down(p(550.0, 380.0), 1);
    model.mouse_dragged(p(650.0, 480.0));
    model.mouse_up(p(650.0, 480.0));
    assert_eq!(model.current_rect(), Some(r(250.0, 180.0, 400.0, 300.0)));

    // Nudge, then type a size.
    model.nudge(-10.0, 0.0, false);
    model.set_size(Size::new(320.0, 200.0));
    assert_eq!(model.current_rect(), Some(r(240.0, 280.0, 320.0, 200.0)));
    assert_eq!(model.confirm_from_keyboard(), Some(area(r(240.0, 280.0, 320.0, 200.0), 1)));
}

#[test]
fn a_picked_window_stays_a_window_until_changed() {
    let mut model = adjustable(None);
    model.mouse_down(p(500.0, 300.0), 1);
    model.mouse_up(p(500.0, 300.0));
    assert_eq!(model.confirm(), Some(Outcome::Confirm(AreaSelection { rect: window().frame, display_id: 1, window_id: Some(42), is_full_screen: false })));
    model.nudge(1.0, 0.0, false);
    assert_eq!(model.confirm(), Some(area(window().frame.offset(1.0, 0.0), 1)));
}

#[test]
fn double_click_inside_confirms() {
    let mut model = adjustable(Some(r(100.0, 100.0, 300.0, 200.0)));
    assert_eq!(model.phase(), Phase::Adjusting);
    assert_eq!(model.mouse_down(p(200.0, 200.0), 2), Some(area(r(100.0, 100.0, 300.0, 200.0), 1)));
}

#[test]
fn a_drag_outside_starts_a_new_selection() {
    let mut model = adjustable(Some(r(100.0, 100.0, 300.0, 200.0)));
    model.mouse_down(p(1000.0, 700.0), 1);
    model.mouse_dragged(p(1200.0, 800.0));
    model.mouse_up(p(1200.0, 800.0));
    assert_eq!(model.current_rect(), Some(r(1000.0, 700.0, 200.0, 100.0)));
}

#[test]
fn the_bar_lock_keeps_the_ratio() {
    let mut model = adjustable(Some(r(100.0, 100.0, 300.0, 200.0)));
    model.keeps_ratio = true;
    model.mouse_down(p(400.0, 300.0), 1);
    model.mouse_dragged(p(700.0, 310.0));
    assert_eq!(model.current_rect(), Some(r(100.0, 100.0, 600.0, 400.0)));
}

#[test]
fn an_initial_rect_outside_every_display_is_ignored() {
    let model = adjustable(Some(r(5000.0, 5000.0, 300.0, 200.0)));
    assert_eq!(model.phase(), Phase::Choosing);
    assert_eq!(model.current_rect(), None);
}

// MARK: What the overlays draw

#[test]
fn the_overlay_under_the_target_highlights_it() {
    let mut model = model();
    model.pointer_moved(p(500.0, 300.0));
    let state = overlay::overlay_state(&model, &LAPTOP, false, "Full Screen");
    // The window's frame, display-local (y down).
    assert_eq!(state.hole, Some(r(100.0, 282.0, 800.0, 600.0)));
    assert_eq!(state.highlight, Highlight::Window { is_menu: false });
    assert_eq!(state.badge, Some(Badge::Target { title: "Safari".into(), size: Size::new(800.0, 600.0) }));
    assert!(state.animates);
    // The other display only dims.
    assert_eq!(overlay::overlay_state(&model, &EXTERNAL, false, "Full Screen").hole, None);

    model.pointer_moved(p(-500.0, 0.0));
    let state = overlay::overlay_state(&model, &EXTERNAL, false, "Full Screen");
    assert_eq!(state.hole, Some(r(0.0, 0.0, 1920.0, 1080.0)));
    assert_eq!(state.highlight, Highlight::Display);
    assert_eq!(state.badge, Some(Badge::Target { title: "Full Screen".into(), size: Size::new(1920.0, 1080.0) }));
}

#[test]
fn a_drawn_selection_shows_its_size() {
    let mut model = model();
    model.mouse_down(p(200.0, 200.0), 1);
    model.mouse_dragged(p(400.0, 350.0));
    let state = overlay::overlay_state(&model, &LAPTOP, false, "Full Screen");
    assert_eq!(state.hole, Some(r(200.0, 632.0, 200.0, 150.0)));
    assert_eq!(state.highlight, Highlight::Selection { shows_handles: false });
    assert_eq!(state.badge, Some(Badge::Size(Size::new(200.0, 150.0))));
    assert!(!state.animates);
}

#[test]
fn the_pointer_shows_what_a_drag_would_do() {
    let mut model = adjustable(Some(r(100.0, 100.0, 300.0, 200.0)));
    assert_eq!(overlay::pointer_look(&model, p(1000.0, 700.0)), PointerLook::Crosshair);
    assert_eq!(overlay::pointer_look(&model, p(200.0, 200.0)), PointerLook::OpenHand);
    assert_eq!(overlay::pointer_look(&model, p(400.0, 300.0)), PointerLook::Resize(Handle::TopRight));
    model.mouse_down(p(200.0, 200.0), 1);
    assert_eq!(overlay::pointer_look(&model, p(200.0, 200.0)), PointerLook::ClosedHand);
}
