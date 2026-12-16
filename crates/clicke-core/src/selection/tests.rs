//! The math of the area selection (ports `SelectionGeometryTests` and `ScreenSpaceTests`), the
//! window list, what overlays draw and the stored previous area.

use super::geometry::*;
use super::model::AreaSelection;
use super::overlay::{self, Badge, Highlight};
use super::space::{self, DisplayGeometry};
use super::windows::{self, WindowCandidate, WindowInfo};
use super::previous;

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}
fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}
const MIN: Size = Size::new(16.0, 16.0);
const BOUNDS: Rect = Rect::new(0.0, 0.0, 1000.0, 800.0);

// MARK: Drawing

#[test]
fn drawing_normalizes_and_rounds_in_every_direction() {
    let anchor = p(500.0, 400.0);
    assert_eq!(drawn_rect(anchor, p(600.4, 450.6), false, false, &BOUNDS), r(500.0, 400.0, 100.0, 51.0));
    assert_eq!(drawn_rect(anchor, p(300.0, 250.0), false, false, &BOUNDS), r(300.0, 250.0, 200.0, 150.0));
    assert_eq!(drawn_rect(anchor, p(700.0, 100.0), false, false, &BOUNDS), r(500.0, 100.0, 200.0, 300.0));
}

#[test]
fn drawing_stays_on_the_display() {
    assert_eq!(drawn_rect(p(900.0, 700.0), p(1300.0, 1200.0), false, false, &BOUNDS), r(900.0, 700.0, 100.0, 100.0));
    let offset = r(-1440.0, 120.0, 1440.0, 900.0);
    assert_eq!(drawn_rect(p(-100.0, 200.0), p(-2000.0, 50.0), false, false, &offset), r(-1440.0, 120.0, 1340.0, 80.0));
}

#[test]
fn shift_draws_squares() {
    let anchor = p(500.0, 400.0);
    assert_eq!(drawn_rect(anchor, p(650.0, 450.0), true, false, &BOUNDS), r(500.0, 400.0, 150.0, 150.0));
    assert_eq!(drawn_rect(anchor, p(420.0, 100.0), true, false, &BOUNDS), r(200.0, 100.0, 300.0, 300.0));
    // Near an edge the square shrinks to fit rather than leaving the display.
    assert_eq!(drawn_rect(p(950.0, 400.0), p(1200.0, 600.0), true, false, &BOUNDS), r(950.0, 400.0, 50.0, 50.0));
}

#[test]
fn option_draws_from_the_center() {
    let center = p(500.0, 400.0);
    assert_eq!(drawn_rect(center, p(560.0, 380.0), false, true, &BOUNDS), r(440.0, 380.0, 120.0, 40.0));
    assert_eq!(drawn_rect(center, p(560.0, 380.0), true, true, &BOUNDS), r(440.0, 340.0, 120.0, 120.0));
    // Symmetric: limited by the nearest edge.
    assert_eq!(drawn_rect(p(50.0, 400.0), p(300.0, 500.0), false, true, &BOUNDS), r(0.0, 300.0, 100.0, 200.0));
}

#[test]
fn drawing_resumes_from_the_opposite_corner() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(anchor_opposite(&rect, p(290.0, 190.0), false), p(100.0, 100.0));
    assert_eq!(anchor_opposite(&rect, p(110.0, 110.0), false), p(300.0, 200.0));
    assert_eq!(anchor_opposite(&rect, p(110.0, 110.0), true), p(200.0, 150.0));
}

// MARK: Moving and resizing

#[test]
fn moving_keeps_the_size_and_the_display() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(moved(&rect, 50.4, -20.6, &BOUNDS), r(150.0, 79.0, 200.0, 100.0));
    assert_eq!(moved(&rect, 5000.0, 5000.0, &BOUNDS), r(800.0, 700.0, 200.0, 100.0));
    assert_eq!(moved(&rect, -5000.0, -5000.0, &BOUNDS), r(0.0, 0.0, 200.0, 100.0));
}

#[test]
fn corner_handles_move_their_corner_only() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(resized(&rect, Handle::TopRight, p(400.0, 250.0), false, false, MIN, &BOUNDS), r(100.0, 100.0, 300.0, 150.0));
    assert_eq!(resized(&rect, Handle::BottomLeft, p(50.0, 20.0), false, false, MIN, &BOUNDS), r(50.0, 20.0, 250.0, 180.0));
}

#[test]
fn edge_handles_move_one_edge() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(resized(&rect, Handle::Left, p(40.0, 999.0), false, false, MIN, &BOUNDS), r(40.0, 100.0, 260.0, 100.0));
    assert_eq!(resized(&rect, Handle::Top, p(-50.0, 260.0), false, false, MIN, &BOUNDS), r(100.0, 100.0, 200.0, 160.0));
}

#[test]
fn resizing_never_goes_under_the_minimum_or_past_the_display() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    // Dragging the right edge past the left edge stops at the minimum width (no flip).
    assert_eq!(resized(&rect, Handle::Right, p(0.0, 150.0), false, false, MIN, &BOUNDS), r(100.0, 100.0, 16.0, 100.0));
    assert_eq!(resized(&rect, Handle::TopRight, p(5000.0, 5000.0), false, false, MIN, &BOUNDS), r(100.0, 100.0, 900.0, 700.0));
}

#[test]
fn shift_keeps_the_ratio_while_resizing() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    // The axis moved the most leads.
    assert_eq!(resized(&rect, Handle::TopRight, p(500.0, 210.0), true, false, MIN, &BOUNDS), r(100.0, 100.0, 400.0, 200.0));
    // An edge handle grows the other axis around the middle.
    assert_eq!(resized(&rect, Handle::Right, p(500.0, 0.0), true, false, MIN, &BOUNDS), r(100.0, 50.0, 400.0, 200.0));
    // The display limits both axes together.
    let limited = resized(&rect, Handle::TopRight, p(5000.0, 5000.0), true, false, MIN, &BOUNDS);
    assert_eq!(limited.width / limited.height, 2.0);
    assert!(limited.min_x() >= 0.0 && limited.max_x() <= 1000.0 && limited.min_y() >= 0.0 && limited.max_y() <= 800.0);
}

#[test]
fn option_resizes_around_the_center() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(resized(&rect, Handle::Right, p(350.0, 150.0), false, true, MIN, &BOUNDS), r(50.0, 100.0, 300.0, 100.0));
    assert_eq!(resized(&rect, Handle::BottomLeft, p(80.0, 70.0), false, true, MIN, &BOUNDS), r(80.0, 70.0, 240.0, 160.0));
}

#[test]
fn handles_are_found_at_corners_and_along_edges() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(handle_at(p(102.0, 198.0), &rect, 8.0), Some(Handle::TopLeft));
    assert_eq!(handle_at(p(300.0, 100.0), &rect, 8.0), Some(Handle::BottomRight));
    assert_eq!(handle_at(p(200.0, 203.0), &rect, 8.0), Some(Handle::Top));
    assert_eq!(handle_at(p(299.0, 130.0), &rect, 8.0), Some(Handle::Right));
    assert_eq!(handle_at(p(200.0, 150.0), &rect, 8.0), None);
    assert_eq!(handle_at(p(500.0, 500.0), &rect, 8.0), None);
}

// MARK: Keyboard and fields

#[test]
fn arrows_move_or_resize() {
    let rect = r(100.0, 100.0, 200.0, 100.0);
    assert_eq!(nudged(&rect, 10.0, 0.0, false, MIN, &BOUNDS), r(110.0, 100.0, 200.0, 100.0));
    assert_eq!(nudged(&rect, 0.0, -1.0, false, MIN, &BOUNDS), r(100.0, 99.0, 200.0, 100.0));
    // ⌥→ widens, ⌥↓ lowers the bottom edge (taller), ⌥↑ raises it (shorter).
    assert_eq!(nudged(&rect, 10.0, 0.0, true, MIN, &BOUNDS), r(100.0, 100.0, 210.0, 100.0));
    assert_eq!(nudged(&rect, 0.0, -10.0, true, MIN, &BOUNDS), r(100.0, 90.0, 200.0, 110.0));
    assert_eq!(nudged(&rect, 0.0, 500.0, true, MIN, &BOUNDS), r(100.0, 184.0, 200.0, 16.0));
}

#[test]
fn typed_sizes_keep_the_top_left_corner() {
    let rect = r(100.0, 500.0, 200.0, 100.0);
    assert_eq!(resized_to(&rect, Size::new(320.0, 240.0), MIN, &BOUNDS), r(100.0, 360.0, 320.0, 240.0));
    // Too big to fit where it is: it moves, and never exceeds the display.
    assert_eq!(resized_to(&rect, Size::new(990.0, 700.0), MIN, &BOUNDS), r(10.0, 0.0, 990.0, 700.0));
    assert_eq!(resized_to(&rect, Size::new(5000.0, 2.0), MIN, &BOUNDS), r(0.0, 584.0, 1000.0, 16.0));
}

// MARK: Bar placement (display-local, y down: the Swift cases flipped in an 800-point display)

#[test]
fn bar_goes_below_then_above_then_inside() {
    let available = overlay::bar_available_area(Size::new(1000.0, 800.0), 24.0);
    assert_eq!(available, r(8.0, 32.0, 984.0, 760.0));
    let size = Size::new(300.0, 44.0);
    assert_eq!(overlay::bar_frame(size, &r(300.0, 300.0, 400.0, 200.0), &available), r(350.0, 512.0, 300.0, 44.0));
    assert_eq!(overlay::bar_frame(size, &r(300.0, 580.0, 400.0, 200.0), &available), r(350.0, 524.0, 300.0, 44.0));
    let inside = overlay::bar_frame(size, &r(0.0, 0.0, 1000.0, 800.0), &available);
    assert_eq!(inside.max_y(), 800.0 - 12.0);
    let at_the_edge = overlay::bar_frame(size, &r(900.0, 400.0, 100.0, 100.0), &available);
    assert_eq!(at_the_edge.max_x(), available.max_x());
}

// MARK: Screen space

/// The primary display: AppKit and Quartz share its origin.
const LAPTOP: DisplayGeometry = DisplayGeometry { display_id: 1, frame: Rect::new(0.0, 0.0, 1512.0, 982.0), scale: 2.0 };
/// Above and to the right of the laptop (AppKit y up).
const ABOVE: DisplayGeometry = DisplayGeometry { display_id: 2, frame: Rect::new(600.0, 982.0, 2560.0, 1440.0), scale: 1.0 };
/// On the left, lower than the laptop.
const LEFT: DisplayGeometry = DisplayGeometry { display_id: 3, frame: Rect::new(-1920.0, -300.0, 1920.0, 1080.0), scale: 2.0 };

#[test]
fn appkit_and_quartz_flip_around_the_primary_display() {
    let app_kit = r(0.0, 932.0, 100.0, 50.0);
    assert_eq!(space::flipped_rect(&app_kit, 982.0), r(0.0, 0.0, 100.0, 50.0));
    // A display above the primary one has negative Quartz y.
    let on_above = r(700.0, 2322.0, 200.0, 100.0);
    assert_eq!(space::flipped_rect(&on_above, 982.0), r(700.0, -1440.0, 200.0, 100.0));
    for rect in [app_kit, on_above, r(-1900.0, -250.0, 30.0, 40.0)] {
        assert_eq!(space::flipped_rect(&space::flipped_rect(&rect, 982.0), 982.0), rect);
    }
    assert_eq!(space::flipped_point(p(10.0, 0.0), 982.0), p(10.0, 982.0));
}

#[test]
fn display_local_coordinates_start_at_the_top_left_of_each_display() {
    assert_eq!(space::display_local_rect(&r(600.0, 2322.0, 50.0, 100.0), &ABOVE), r(0.0, 0.0, 50.0, 100.0));
    assert_eq!(space::display_local_rect(&r(-1820.0, 680.0, 200.0, 50.0), &LEFT), r(100.0, 50.0, 200.0, 50.0));
    assert_eq!(space::display_local_point(p(756.0, 491.0), &LAPTOP), p(756.0, 491.0));
    assert_eq!(space::display_local_point(p(-1920.0, 780.0), &LEFT), p(0.0, 0.0));
    assert_eq!(space::global_point(p(0.0, 0.0), &LEFT), p(-1920.0, 780.0));
}

#[test]
fn pixel_rects_follow_each_displays_scale() {
    assert_eq!(space::pixel_rect(&r(100.0, 782.0, 400.0, 200.0), &LAPTOP, 2.0), Some(r(200.0, 0.0, 800.0, 400.0)));
    assert_eq!(space::pixel_rect(&r(610.0, 2312.0, 100.0, 100.0), &ABOVE, 1.0), Some(r(10.0, 10.0, 100.0, 100.0)));
    // Parts outside the display's image are cut off.
    assert_eq!(space::pixel_rect(&r(1400.0, -50.0, 300.0, 100.0), &LAPTOP, 2.0), Some(r(2800.0, 1864.0, 224.0, 100.0)));
    assert_eq!(space::pixel_rect(&r(5000.0, 5000.0, 10.0, 10.0), &LAPTOP, 2.0), None);
}

#[test]
fn finding_the_display_of_a_point() {
    let displays = [LAPTOP, ABOVE, LEFT];
    assert_eq!(space::display_containing(p(700.0, 1000.0), &displays), Some(&ABOVE));
    assert_eq!(space::display_containing(p(-5.0, 0.0), &displays), Some(&LEFT));
    // The very top and right edges belong to their display.
    assert_eq!(space::display_containing(p(1512.0, 500.0), &displays), Some(&LAPTOP));
    // Outside every display: the nearest.
    assert_eq!(space::display_containing(p(1600.0, 100.0), &displays), Some(&LAPTOP));
    assert_eq!(space::display_containing(p(5000.0, 100.0), &displays), Some(&ABOVE));
    assert_eq!(space::display_showing_most_of(&r(500.0, 900.0, 400.0, 400.0), &displays), Some(&ABOVE));
    assert_eq!(space::display_showing_most_of(&r(9000.0, 9000.0, 10.0, 10.0), &displays), None);
}

// MARK: Window list

fn entry(number: u32, pid: i32, layer: i64, bounds: Rect, alpha: f64, owner: &str) -> WindowInfo {
    WindowInfo { window_id: number, layer, owner_pid: pid, bounds, alpha, owner_name: owner.into() }
}

#[test]
fn only_visible_windows_of_other_apps_are_picked() {
    let info = [
        entry(1, 99, 0, r(0.0, 0.0, 1512.0, 982.0), 1.0, "Clické"),
        entry(2, 10, windows::level::POP_UP_MENU, r(100.0, 40.0, 200.0, 300.0), 1.0, "Finder"),
        entry(3, 11, 0, r(50.0, 33.0, 800.0, 600.0), 1.0, "Safari"),
        entry(4, 12, 3, r(400.0, 400.0, 300.0, 100.0), 0.0, "App"),
        entry(5, 13, 2_147_483_630, r(1481.0, 3.0, 28.0, 28.0), 1.0, "Window Server"),
        entry(6, 14, 0, r(10.0, 10.0, 4.0, 4.0), 1.0, "App"),
        entry(7, 15, 0, r(0.0, 0.0, 1512.0, 982.0), 1.0, "Overlay Utility"),
        entry(8, 16, windows::level::MAIN_MENU, r(0.0, 0.0, 1512.0, 33.0), 1.0, "Window Server"),
    ];
    let candidates = windows::candidates(&info, &[1], None, 982.0, &[LAPTOP], |pid| pid == 15 || pid == 16);
    assert_eq!(candidates.iter().map(|c| c.window_id).collect::<Vec<_>>(), [2, 3, 8]);
    // Converted to AppKit coordinates.
    assert_eq!(candidates[1].frame, r(50.0, 349.0, 800.0, 600.0));
    assert!(candidates[0].is_menu());
    assert!(!candidates[1].is_menu());
}

#[test]
fn the_front_window_under_the_pointer_wins() {
    let window = |id: u32, size: f64| WindowCandidate { window_id: id, frame: r(0.0, 0.0, size, size), layer: 0, owner_pid: 1, owner_name: "A".into() };
    let (front, back) = (window(1, 100.0), window(2, 400.0));
    let list = [front.clone(), back.clone()];
    assert_eq!(windows::topmost(p(50.0, 50.0), &list), Some(&front));
    assert_eq!(windows::topmost(p(300.0, 50.0), &list), Some(&back));
    assert_eq!(windows::topmost(p(500.0, 50.0), &list), None);
}

// MARK: Overlay drawing

#[test]
fn badges_sit_under_the_selection_or_near_the_top_of_a_target() {
    let size = Badge::Size(Size::new(200.0, 100.0));
    // Under the bottom-right corner…
    assert_eq!(overlay::badge_top(&size, &r(100.0, 100.0, 200.0, 100.0), 800.0), 208.0);
    // …else inside it, and always on the display.
    assert_eq!(overlay::badge_top(&size, &r(100.0, 700.0, 200.0, 100.0), 800.0), 770.0);
    assert_eq!(overlay::badge_top(&size, &r(0.0, 0.0, 1000.0, 800.0), 800.0), 770.0);
    let target = Badge::Target { title: "Safari".into(), size: Size::new(800.0, 600.0) };
    assert_eq!(overlay::badge_top(&target, &r(100.0, 100.0, 800.0, 600.0), 800.0), 116.0);
    // A short target centers it.
    assert_eq!(overlay::badge_top(&target, &r(100.0, 100.0, 300.0, 30.0), 800.0), 104.0);
    assert_eq!(overlay::size_text(Size::new(1280.4, 719.6)), "1280 × 720");
}

#[test]
fn windows_have_rounded_holes_and_menus_barely() {
    let hole = r(0.0, 0.0, 400.0, 300.0);
    assert_eq!(overlay::corner_radius(Highlight::Window { is_menu: false }, &hole), 12.0);
    assert_eq!(overlay::corner_radius(Highlight::Window { is_menu: true }, &hole), 6.0);
    assert_eq!(overlay::corner_radius(Highlight::Window { is_menu: false }, &r(0.0, 0.0, 20.0, 300.0)), 5.0);
    assert_eq!(overlay::corner_radius(Highlight::Display, &hole), 0.0);
    assert_eq!(overlay::corner_radius(Highlight::Selection { shows_handles: false }, &hole), 0.0);
}

// MARK: Previous area

#[test]
fn the_previous_area_round_trips_like_the_swift_store() {
    let selection = AreaSelection { rect: r(-100.0, 20.5, 300.0, 200.0), display_id: 69_734_208, window_id: Some(4), is_full_screen: true };
    let decoded = previous::decode(&previous::encode(&selection)).expect("decodes");
    // Only the geometry is kept.
    assert_eq!(decoded, AreaSelection { window_id: None, is_full_screen: false, ..selection });
    // What Swift's JSONEncoder wrote.
    let swift = br#"{"x":10,"y":20,"width":30,"height":40,"displayID":1}"#;
    assert_eq!(previous::decode(swift).map(|s| s.rect), Some(r(10.0, 20.0, 30.0, 40.0)));
    assert_eq!(previous::decode(br#"{"x":10,"y":20,"width":0,"height":40,"displayID":1}"#), None);
    assert_eq!(previous::decode(b"nonsense"), None);
}
