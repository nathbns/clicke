//! Hit testing, frames, handles, resizing and the Shift / Option constraints
//! (`AnnotationGeometryTests.swift`), and the highlighter snap (`HighlighterSnapTests.swift`).

use super::geometry::{self as g, AnnotationHandle as H};
use super::highlighter::{self, TextLine};
use super::model::Modifiers;
use super::object::{AnnotationKind as K, AnnotationShape};
use super::style::{AnnotationFill, AnnotationStyle};
use super::test_support::*;
use super::tool::AnnotationTool;

fn sized(size: f64) -> AnnotationStyle { AnnotationStyle { size, ..Default::default() } }

// MARK: Constraints

#[test]
fn shift_snaps_to_forty_five_degrees() {
    let anchor = point(10.0, 10.0);
    assert_eq!(g::snapped_angle(anchor, point(110.0, 18.0)), point(110.0, 10.0));
    let diagonal = g::snapped_angle(anchor, point(60.0, 55.0));
    assert!(((diagonal.x - 10.0) - (diagonal.y - 10.0)).abs() < 0.001);
    let vertical = g::snapped_angle(anchor, point(12.0, -90.0));
    assert_eq!(vertical.x, 10.0);
    assert!(vertical.y < 10.0);
}

#[test]
fn drag_rectangles_are_normalized_squared_and_centered() {
    assert_eq!(g::rect_from(point(50.0, 50.0), point(10.0, 80.0), false, false), rect(10.0, 50.0, 40.0, 30.0));
    assert_eq!(g::rect_from(point(50.0, 50.0), point(10.0, 80.0), true, false), rect(10.0, 50.0, 40.0, 40.0));
    assert_eq!(g::rect_from(point(50.0, 50.0), point(60.0, 70.0), false, true), rect(40.0, 30.0, 20.0, 40.0));
}

// MARK: Hit Testing

#[test]
fn arrows_are_hit_along_the_shaft_and_at_the_head() {
    let a = arrow(0.0, 50.0, 200.0, 50.0);
    assert!(g::hit_test(&a, point(100.0, 52.0), 3.0));
    assert!(!g::hit_test(&a, point(100.0, 70.0), 3.0));
    // The head is wider than the shaft.
    assert!(g::hit_test(&a, point(190.0, 58.0), 1.0));
    assert!(!g::hit_test(&a, point(100.0, 58.0), 1.0));
}

#[test]
fn curved_arrows_are_hit_on_the_curve() {
    let (start, end) = (point(0.0, 100.0), point(200.0, 100.0));
    let a = bent_arrow(0.0, 100.0, 200.0, 100.0, 40.0);
    let middle = g::curve_midpoint(start, end, 40.0);
    assert!((middle.y - 60.0).abs() < 0.001); // To the left of start → end, with y down: up.
    assert!(g::hit_test(&a, middle, 2.0));
    assert!(!g::hit_test(&a, point(100.0, 100.0), 2.0));
}

#[test]
fn empty_shapes_are_hit_on_their_outline_only() {
    let r = rect(10.0, 10.0, 100.0, 60.0);
    let outline = boxed_with(K::Rectangle, r, sized(4.0));
    assert!(g::hit_test(&outline, point(10.0, 40.0), 2.0));
    assert!(!g::hit_test(&outline, point(60.0, 40.0), 2.0));
    let filled = boxed_with(K::Rectangle, r, AnnotationStyle { fill: AnnotationFill::Solid, ..sized(4.0) });
    assert!(g::hit_test(&filled, point(60.0, 40.0), 2.0));
    let ellipse = boxed_with(K::Ellipse, r, sized(4.0));
    assert!(g::hit_test(&ellipse, point(10.0, 40.0), 2.0));
    assert!(!g::hit_test(&ellipse, point(60.0, 40.0), 2.0));
    // The corner of the box is outside the ellipse.
    assert!(!g::hit_test(&ellipse, point(12.0, 12.0), 2.0));
    let spotlight = boxed(K::Spotlight, r);
    assert!(!g::hit_test(&spotlight, point(60.0, 40.0), 2.0));
}

#[test]
fn solid_annotations_are_hit_inside() {
    let censor = boxed(K::Censor, rect(0.0, 0.0, 50.0, 50.0));
    assert!(g::hit_test(&censor, point(25.0, 25.0), 0.0));
    let c = boxed(K::Counter, rect(0.0, 0.0, 30.0, 30.0));
    assert!(g::hit_test(&c, point(15.0, 15.0), 0.0));
    assert!(!g::hit_test(&c, point(1.0, 1.0), 0.0));
}

#[test]
fn strokes_are_hit_near_their_path() {
    let pen = object(K::Pen, AnnotationShape::Stroke(vec![point(0.0, 0.0), point(100.0, 0.0), point(100.0, 100.0)]), sized(4.0));
    assert!(g::hit_test(&pen, point(98.0, 50.0), 1.0));
    assert!(!g::hit_test(&pen, point(50.0, 50.0), 1.0));
}

#[test]
fn the_front_most_annotation_wins() {
    let back = boxed(K::Censor, rect(0.0, 0.0, 100.0, 100.0));
    let front = boxed(K::Counter, rect(40.0, 40.0, 20.0, 20.0));
    let objects = [back.clone(), front.clone()];
    assert_eq!(g::topmost(&objects, point(50.0, 50.0), 1.0).map(|o| o.id), Some(front.id));
    assert_eq!(g::topmost(&objects, point(10.0, 10.0), 1.0).map(|o| o.id), Some(back.id));
    assert!(g::topmost(&objects, point(150.0, 150.0), 1.0).is_none());
}

#[test]
fn clicks_find_what_is_painted_on_top() {
    // Hidden areas are painted first, whatever their place in the stack.
    let a = arrow(0.0, 50.0, 100.0, 50.0);
    let hidden = boxed(K::Censor, rect(30.0, 30.0, 40.0, 40.0));
    let both = [a.clone(), hidden.clone()];
    assert_eq!(g::topmost(&both, point(50.0, 50.0), 1.0).map(|o| o.id), Some(a.id));
    assert_eq!(g::topmost(&both, point(50.0, 35.0), 1.0).map(|o| o.id), Some(hidden.id));
    // A spotlight's edge is over hidden areas.
    let spotlight = boxed(K::Spotlight, rect(30.0, 30.0, 40.0, 40.0));
    assert_eq!(g::topmost(&[spotlight.clone(), hidden.clone()], point(30.0, 50.0), 1.0).map(|o| o.id), Some(spotlight.id));
    // Among hidden areas, the later one is on top.
    let other = boxed(K::Censor, rect(40.0, 40.0, 40.0, 40.0));
    assert_eq!(g::topmost(&[hidden, other.clone()], point(50.0, 45.0), 1.0).map(|o| o.id), Some(other.id));
}

#[test]
fn a_magnifier_enlarges_whats_around_its_center() {
    let loupe = boxed_with(K::Magnifier, rect(60.0, 60.0, 80.0, 80.0), AnnotationStyle { magnification: 2.0, ..Default::default() });
    assert_eq!(g::magnified_area(&loupe), Some(rect(80.0, 80.0, 40.0, 40.0)));
    assert_eq!(g::magnified_area(&boxed(K::Rectangle, rect(0.0, 0.0, 10.0, 10.0))), None);
}

#[test]
fn a_marquee_selects_what_it_crosses() {
    // The line crosses the marquee without an end inside it.
    let line = object(K::Line, AnnotationShape::Segment { start: point(0.0, 50.0), end: point(200.0, 50.0), bend: 0.0 }, AnnotationStyle::default());
    let other = boxed(K::Rectangle, rect(300.0, 300.0, 10.0, 10.0));
    assert_eq!(g::objects_intersecting(&[line.clone(), other], rect(90.0, 40.0, 20.0, 20.0)), [line.id]);
}

// MARK: Handles

#[test]
fn handles_depend_on_the_kind() {
    assert_eq!(g::handles(&boxed(K::Rectangle, rect(0.0, 0.0, 10.0, 10.0))).len(), 8);
    assert_eq!(g::handles(&boxed(K::Text, rect(0.0, 0.0, 10.0, 10.0))).len(), 4);
    assert!(g::handles(&boxed(K::Counter, rect(0.0, 0.0, 10.0, 10.0))).is_empty());
    let kinds = |o: &super::AnnotationObject| g::handles(o).into_iter().map(|(h, _)| h).collect::<Vec<_>>();
    assert_eq!(kinds(&arrow(0.0, 0.0, 100.0, 0.0)), [H::Start, H::End, H::Bend]);
    let line = object(K::Line, AnnotationShape::Segment { start: point(0.0, 0.0), end: point(100.0, 0.0), bend: 0.0 }, AnnotationStyle::default());
    assert_eq!(kinds(&line), [H::Start, H::End]);
}

#[test]
fn the_nearest_handle_is_grabbed() {
    let r = boxed(K::Rectangle, rect(0.0, 0.0, 100.0, 100.0));
    assert_eq!(g::handle_at(&r, point(97.0, 103.0), 6.0), Some(H::BottomRight));
    assert_eq!(g::handle_at(&r, point(50.0, 2.0), 6.0), Some(H::Top));
    assert_eq!(g::handle_at(&r, point(50.0, 50.0), 6.0), None);
}

// MARK: Resizing

#[test]
fn corners_resize_against_the_opposite_corner() {
    let r = rect(10.0, 10.0, 100.0, 50.0);
    assert_eq!(g::resized_rect(r, H::BottomRight, point(210.0, 110.0), false, false), rect(10.0, 10.0, 200.0, 100.0));
    // Past the opposite corner, the box flips.
    assert_eq!(g::resized_rect(r, H::BottomRight, point(0.0, 0.0), false, false), rect(0.0, 0.0, 10.0, 10.0));
}

#[test]
fn edges_move_one_side() {
    assert_eq!(g::resized_rect(rect(10.0, 10.0, 100.0, 50.0), H::Left, point(0.0, 999.0), false, false), rect(0.0, 10.0, 110.0, 50.0));
}

#[test]
fn shift_keeps_the_proportions() {
    let resized = g::resized_rect(rect(0.0, 0.0, 100.0, 50.0), H::BottomRight, point(300.0, 60.0), true, false);
    assert!((resized.width / resized.height - 2.0).abs() < 0.0001);
    assert_eq!(resized.width, 300.0);
    assert_eq!((resized.x, resized.y), (0.0, 0.0));
}

#[test]
fn option_resizes_around_the_center() {
    assert_eq!(g::resized_rect(rect(0.0, 0.0, 100.0, 100.0), H::BottomRight, point(120.0, 110.0), false, true), rect(-20.0, -10.0, 140.0, 120.0));
}

#[test]
fn line_ends_snap_with_shift_and_the_bend_follows_the_pointer() {
    let a = arrow(0.0, 0.0, 100.0, 0.0);
    let moved = g::resized(&a, H::End, point(100.0, 7.0), true, false);
    let AnnotationShape::Segment { end, .. } = moved.shape else { panic!("Not a segment") };
    assert_eq!(end.y, 0.0);
    let bent = g::resized(&a, H::Bend, point(50.0, -30.0), false, false);
    let AnnotationShape::Segment { start, end, bend } = bent.shape else { panic!("Not a segment") };
    assert!((bend - 30.0).abs() < 0.001);
    assert!((g::curve_midpoint(start, end, bend).y + 30.0).abs() < 0.001);
}

#[test]
fn strokes_scale_with_their_box() {
    let pen = object(K::Pen, AnnotationShape::Stroke(vec![point(0.0, 0.0), point(100.0, 50.0)]), AnnotationStyle::default());
    let resized = g::resized(&pen, H::BottomRight, point(200.0, 100.0), false, false);
    assert_eq!(resized.shape, AnnotationShape::Stroke(vec![point(0.0, 0.0), point(200.0, 100.0)]));
}

#[test]
fn moving_translates_every_point() {
    let a = bent_arrow(0.0, 0.0, 10.0, 10.0, 5.0);
    let moved = g::translated(&a, [3.0, -4.0]);
    assert_eq!(moved.shape, AnnotationShape::Segment { start: point(3.0, -4.0), end: point(13.0, 6.0), bend: 5.0 });
    assert_eq!(moved.id, a.id);
}

// MARK: Strokes

#[test]
fn smoothing_drops_jitter_but_keeps_corners() {
    let mut points: Vec<_> = (0..=50).map(|i| point(i as f64, if i % 2 == 0 { 0.0 } else { 0.1 })).collect();
    points.extend((1..=50).map(|i| point(50.0, i as f64)));
    let simplified = g::simplified(&points, 0.5);
    assert_eq!(simplified.len(), 3);
    assert_eq!(simplified.first(), Some(&point(0.0, 0.0)));
    assert_eq!(simplified.last(), Some(&point(50.0, 50.0)));
}

#[test]
fn frames_include_the_curve() {
    let a = bent_arrow(0.0, 100.0, 200.0, 100.0, 40.0);
    let frame = g::frame(&a);
    assert!((frame.min_y() - 60.0).abs() < 0.5);
    assert_eq!(frame.max_y(), 100.0);
    assert!(g::painted_bounds(&a).contains_rect(frame));
}

// MARK: - Highlighter Snap

/// "Hello brave new world", 20 points tall at y 100, words 60 points wide with 10-point gaps.
fn line() -> TextLine { TextLine { rect: rect(100.0, 100.0, 270.0, 20.0), words: (0..4).map(|i| rect(100.0 + i as f64 * 70.0, 100.0, 60.0, 20.0)).collect() } }

#[test]
fn a_stroke_along_a_line_covers_the_words_it_crosses() {
    // From the middle of the second word to the middle of the third, a bit wobbly.
    let stroke = [point(200.0, 112.0), point(240.0, 108.0), point(270.0, 113.0)];
    let (points, size) = highlighter::snap(&stroke, 22.0, &[line()]).unwrap();
    assert_eq!(points.len(), 2);
    assert!(points[0].y == 110.0 && points[1].y == 110.0);
    assert!(points[0].x < 170.0 && points[0].x > 160.0);
    assert!(points[1].x > 300.0 && points[1].x < 310.0);
    assert!(size > 20.0 && size < 26.0);
}

#[test]
fn freehand_and_elsewhere_are_left_alone() {
    assert!(highlighter::snap(&[point(150.0, 50.0), point(152.0, 200.0)], 22.0, &[line()]).is_none());
    assert!(highlighter::snap(&[point(100.0, 300.0), point(300.0, 300.0)], 22.0, &[line()]).is_none());
    assert!(highlighter::snap(&[point(200.0, 110.0), point(260.0, 110.0)], 22.0, &[]).is_none());
}

#[test]
fn highlights_snap_when_the_text_is_known() {
    let mut model = model_with(500.0, 300.0, Vec::new());
    model.text_lines = vec![line()];
    model.select_tool(AnnotationTool::Highlighter);
    model.pointer_down(point(105.0, 111.0), Modifiers::NONE, 1);
    for x in (115..=225).step_by(10) {
        model.pointer_dragged(point(x as f64, 109.0 + (x % 3) as f64), Modifiers::NONE);
    }
    model.pointer_up(point(225.0, 110.0), Modifiers::NONE);
    let Some(AnnotationShape::Stroke(points)) = model.objects().last().map(|o| o.shape.clone()) else { panic!("No highlight") };
    assert_eq!(points.len(), 2);
    assert!(points.iter().all(|p| p.y == 110.0));
    // Whole words: the first through the second.
    assert!(points[1].x > 230.0);
}
