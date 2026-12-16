//! The editor's gestures and commands, driven with image-point events
//! (`AnnotationEditorModelTests.swift`). Not ported: `gesturesAskForSmallRedraws` (the Rust
//! canvas redraws whole frames; there are no partial redraws to ask for).

use std::collections::HashSet;

use super::color::AnnotationColor;
use super::geometry::{self, Point};
use super::model::{AnnotationModel, Modifiers, PointerResult};
use super::object::{AnnotationKind as K, AnnotationObject, AnnotationShape, Arrangement};
use super::style::{AnnotationFill, AnnotationStyle, ArrowStyle};
use super::test_support::*;
use super::text::TextLayout;
use super::tool::AnnotationTool;
use super::typography::{TextEffect, TextPreset};

fn drag(model: &mut AnnotationModel, start: Point, end: Point, modifiers: Modifiers) {
    model.pointer_down(start, modifiers, 1);
    for step in 1..=4 {
        let t = step as f64 / 4.0;
        model.pointer_dragged(point(start.x + (end.x - start.x) * t, start.y + (end.y - start.y) * t), modifiers);
    }
    model.pointer_up(end, modifiers);
}

fn click(model: &mut AnnotationModel, at: Point, modifiers: Modifiers) {
    model.pointer_down(at, modifiers, 1);
    model.pointer_up(at, modifiers);
}

fn solid_rect() -> AnnotationObject { boxed_with(K::Rectangle, rect(50.0, 50.0, 100.0, 100.0), AnnotationStyle { fill: AnnotationFill::Solid, ..AnnotationStyle { size: 4.0, ..Default::default() } }) }

pub(super) fn text_object(text: &str, origin: Point, style: AnnotationStyle) -> AnnotationObject {
    let mut object = object(K::Text, AnnotationShape::Box(TextLayout::rect(text, &style, origin)), style);
    object.text = text.into();
    object
}

pub(super) fn plain(size: f64) -> AnnotationStyle { AnnotationStyle { size, ..Default::default() }.with_preset(TextPreset::Plain) }

fn boxes(model: &AnnotationModel) -> Vec<Option<super::Rect>> { model.objects().iter().map(|o| o.rect()).collect() }

fn ids(model: &AnnotationModel) -> HashSet<super::AnnotationId> { model.selection().clone() }

// MARK: Drawing

#[test]
fn dragging_draws_an_arrow_as_one_undo_step() {
    let mut model = model();
    model.select_tool(AnnotationTool::Arrow);
    drag(&mut model, point(10.0, 10.0), point(200.0, 100.0), Modifiers::NONE);
    assert_eq!(model.objects().len(), 1);
    let a = model.objects()[0].clone();
    assert_eq!(a.kind, K::Arrow);
    assert_eq!(a.shape, AnnotationShape::Segment { start: point(10.0, 10.0), end: point(200.0, 100.0), bend: 0.0 });
    assert_eq!(ids(&model), HashSet::from([a.id]));
    assert!(model.can_undo());
    model.undo();
    assert!(model.objects().is_empty());
    model.redo();
    assert_eq!(model.objects().len(), 1);
}

#[test]
fn a_click_without_dragging_draws_nothing() {
    let mut model = model();
    model.select_tool(AnnotationTool::Rectangle);
    model.pointer_down(point(50.0, 50.0), Modifiers::NONE, 1);
    model.pointer_dragged(point(51.0, 50.0), Modifiers::NONE);
    model.pointer_up(point(51.0, 50.0), Modifiers::NONE);
    assert!(model.objects().is_empty());
    assert!(!model.can_undo());
}

#[test]
fn shift_constrains_lines_and_squares() {
    let mut model = model();
    model.select_tool(AnnotationTool::Line);
    drag(&mut model, point(10.0, 10.0), point(110.0, 18.0), Modifiers::SHIFT);
    assert_eq!(model.objects().last().unwrap().shape, AnnotationShape::Segment { start: point(10.0, 10.0), end: point(110.0, 10.0), bend: 0.0 });
    model.select_tool(AnnotationTool::Ellipse);
    drag(&mut model, point(100.0, 100.0), point(160.0, 130.0), Modifiers::SHIFT);
    assert_eq!(model.objects().last().unwrap().rect(), Some(rect(100.0, 100.0, 60.0, 60.0)));
}

#[test]
fn option_draws_from_the_center() {
    let mut model = model();
    model.select_tool(AnnotationTool::Rectangle);
    drag(&mut model, point(100.0, 100.0), point(120.0, 110.0), Modifiers::OPTION);
    assert_eq!(model.objects().last().unwrap().rect(), Some(rect(80.0, 90.0, 40.0, 20.0)));
}

#[test]
fn space_moves_the_shape_being_drawn() {
    let mut model = model();
    model.select_tool(AnnotationTool::Rectangle);
    model.pointer_down(point(10.0, 10.0), Modifiers::NONE, 1);
    model.pointer_dragged(point(50.0, 40.0), Modifiers::NONE);
    model.set_space_down(true);
    model.pointer_dragged(point(70.0, 60.0), Modifiers::NONE);
    model.set_space_down(false);
    model.pointer_up(point(70.0, 60.0), Modifiers::NONE);
    // Same size, moved by (20, 20).
    assert_eq!(model.objects().last().unwrap().rect(), Some(rect(30.0, 30.0, 40.0, 30.0)));
}

#[test]
fn curved_arrows_bend_as_they_are_drawn() {
    let mut model = model();
    model.select_tool(AnnotationTool::Arrow);
    model.set_arrow_style(ArrowStyle::Curved);
    drag(&mut model, point(0.0, 100.0), point(200.0, 100.0), Modifiers::NONE);
    let Some(AnnotationShape::Segment { bend, .. }) = model.objects().last().map(|o| o.shape.clone()) else { panic!("No arrow") };
    assert_ne!(bend, 0.0);
}

#[test]
fn freehand_strokes_are_smoothed() {
    let mut model = model();
    model.select_tool(AnnotationTool::Pen);
    model.pointer_down(point(0.0, 0.0), Modifiers::NONE, 1);
    for x in (2..=200).step_by(2) {
        model.pointer_dragged(point(x as f64, if x % 4 == 0 { 0.0 } else { 0.2 }), Modifiers::NONE);
    }
    model.pointer_up(point(200.0, 0.0), Modifiers::NONE);
    let Some(AnnotationShape::Stroke(points)) = model.objects().last().map(|o| o.shape.clone()) else { panic!("No stroke") };
    assert!(points.len() < 10);
}

#[test]
fn a_click_places_a_magnifier() {
    let mut model = model();
    model.select_tool(AnnotationTool::Magnifier);
    click(&mut model, point(100.0, 100.0), Modifiers::NONE);
    let last = model.objects().last().unwrap();
    assert_eq!(last.kind, K::Magnifier);
    assert_eq!(last.rect().unwrap().mid_x(), 100.0);
}

// MARK: Counters

#[test]
fn counters_number_themselves() {
    let mut model = model();
    model.select_tool(AnnotationTool::Counter);
    for x in [50.0, 120.0, 190.0] {
        click(&mut model, point(x, 50.0), Modifiers::NONE);
    }
    let numbers = |m: &AnnotationModel| m.objects().iter().map(|o| o.number).collect::<Vec<_>>();
    assert_eq!(numbers(&model), [1, 2, 3]);
    let first = model.objects()[0].id;
    model.set_selection(HashSet::from([first]));
    model.delete_selection();
    assert_eq!(numbers(&model), [1, 2]);
    model.undo();
    assert_eq!(numbers(&model), [1, 2, 3]);
}

// MARK: Selecting and Moving

#[test]
fn clicking_an_annotation_selects_it_whatever_the_tool() {
    let r = solid_rect();
    let mut model = model_with(400.0, 300.0, vec![r.clone()]);
    model.select_tool(AnnotationTool::Arrow);
    click(&mut model, point(100.0, 100.0), Modifiers::NONE);
    assert_eq!(ids(&model), HashSet::from([r.id]));
    assert_eq!(model.objects().len(), 1);
    assert_eq!(model.tool(), AnnotationTool::Arrow);
}

#[test]
fn dragging_an_annotation_moves_it() {
    let mut model = model_with(400.0, 300.0, vec![solid_rect()]);
    drag(&mut model, point(100.0, 100.0), point(130.0, 90.0), Modifiers::NONE);
    assert_eq!(model.objects()[0].rect(), Some(rect(80.0, 40.0, 100.0, 100.0)));
    model.undo();
    assert_eq!(model.objects()[0].rect(), Some(rect(50.0, 50.0, 100.0, 100.0)));
}

#[test]
fn option_drag_duplicates() {
    let mut model = model_with(400.0, 300.0, vec![solid_rect()]);
    drag(&mut model, point(100.0, 100.0), point(300.0, 100.0), Modifiers::OPTION);
    assert_eq!(model.objects().len(), 2);
    assert_eq!(model.objects()[0].rect(), Some(rect(50.0, 50.0, 100.0, 100.0)));
    assert_eq!(model.objects()[1].rect(), Some(rect(250.0, 50.0, 100.0, 100.0)));
    assert_eq!(ids(&model), HashSet::from([model.objects()[1].id]));
}

#[test]
fn handles_resize() {
    let r = boxed(K::Rectangle, rect(50.0, 50.0, 100.0, 100.0));
    let mut model = model_with(400.0, 300.0, vec![r.clone()]);
    model.set_selection(HashSet::from([r.id]));
    drag(&mut model, point(150.0, 150.0), point(250.0, 200.0), Modifiers::NONE);
    assert_eq!(model.objects()[0].rect(), Some(rect(50.0, 50.0, 200.0, 150.0)));
}

#[test]
fn a_marquee_selects_with_the_select_tool() {
    let a = counter(rect(10.0, 10.0, 30.0, 30.0), 1);
    let b = counter(rect(200.0, 200.0, 30.0, 30.0), 2);
    let mut model = model_with(400.0, 300.0, vec![a.clone(), b]);
    model.select_tool(AnnotationTool::Select);
    drag(&mut model, point(0.0, 0.0), point(100.0, 100.0), Modifiers::NONE);
    assert_eq!(ids(&model), HashSet::from([a.id]));
    assert!(model.marquee().is_none());
}

#[test]
fn shift_click_adds_and_removes() {
    let a = counter(rect(10.0, 10.0, 30.0, 30.0), 1);
    let b = counter(rect(200.0, 200.0, 30.0, 30.0), 2);
    let mut model = model_with(400.0, 300.0, vec![a.clone(), b.clone()]);
    model.set_selection(HashSet::from([a.id]));
    click(&mut model, point(215.0, 215.0), Modifiers::SHIFT);
    assert_eq!(ids(&model), HashSet::from([a.id, b.id]));
    click(&mut model, point(25.0, 25.0), Modifiers::SHIFT);
    assert_eq!(ids(&model), HashSet::from([b.id]));
}

// MARK: Commands

#[test]
fn commands_edit_the_selection() {
    let r = boxed(K::Rectangle, rect(50.0, 50.0, 100.0, 100.0));
    let mut model = model_with(400.0, 300.0, vec![r.clone()]);
    model.select_all();
    model.duplicate_selection();
    assert_eq!(model.objects().len(), 2);
    assert_eq!(model.objects()[1].rect(), Some(rect(66.0, 66.0, 100.0, 100.0)));
    model.nudge(10.0, 0.0);
    assert_eq!(model.objects()[1].rect().unwrap().min_x(), 76.0);
    model.arrange(Arrangement::Back);
    assert_eq!(model.objects()[0].rect().unwrap().min_x(), 76.0);
    model.delete_selection();
    assert_eq!(model.objects().iter().map(|o| o.id).collect::<Vec<_>>(), [r.id]);
}

#[test]
fn copied_annotations_paste_offset() {
    let r = boxed(K::Rectangle, rect(50.0, 50.0, 100.0, 100.0));
    let mut model = model_with(400.0, 300.0, vec![r.clone()]);
    model.set_selection(HashSet::from([r.id]));
    let data = model.copied_selection().unwrap();
    assert!(model.paste(&data));
    assert!(model.paste(&data));
    assert_eq!(boxes(&model).iter().map(|b| b.unwrap().min_x()).collect::<Vec<_>>(), [50.0, 66.0, 82.0]);
    assert_eq!(model.objects().iter().map(|o| o.id).collect::<HashSet<_>>().len(), 3);
}

#[test]
fn escape_cancels_a_drawing() {
    let mut model = model();
    model.select_tool(AnnotationTool::Rectangle);
    model.pointer_down(point(10.0, 10.0), Modifiers::NONE, 1);
    model.pointer_dragged(point(100.0, 100.0), Modifiers::NONE);
    assert_eq!(model.objects().len(), 1);
    assert!(model.cancel());
    assert!(model.objects().is_empty());
    assert!(!model.can_undo());
}

// MARK: Styles

#[test]
fn styles_apply_to_the_selection_and_are_remembered() {
    let mut model = model();
    model.select_tool(AnnotationTool::Arrow);
    drag(&mut model, point(10.0, 10.0), point(200.0, 100.0), Modifiers::NONE);
    model.set_color(AnnotationColor::BLUE, false);
    assert_eq!(model.objects()[0].style.color, AnnotationColor::BLUE);
    assert_eq!(model.drawing_style(AnnotationTool::Arrow).color, AnnotationColor::BLUE);
    model.set_size_preset(2);
    assert_eq!(model.objects()[0].style.size, AnnotationTool::Arrow.size_presets()[2]);
    assert_eq!(model.size_preset_index(), Some(2));
    model.undo();
    assert_eq!(model.objects()[0].style.size, AnnotationTool::Arrow.size_presets()[1]);
}

#[test]
fn brackets_change_the_size_as_one_step() {
    let mut model = model();
    model.select_tool(AnnotationTool::Rectangle);
    drag(&mut model, point(10.0, 10.0), point(200.0, 100.0), Modifiers::NONE);
    let before = model.objects()[0].style.size;
    model.adjust_size(1);
    model.adjust_size(1);
    assert!(model.objects()[0].style.size > before);
    model.undo();
    assert_eq!(model.objects()[0].style.size, before);
    for _ in 0..100 {
        model.adjust_size(1);
    }
    assert_eq!(model.objects()[0].style.size, AnnotationTool::Rectangle.size_range().1);
}

#[test]
fn tool_styles_stay_separate() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    model.set_color(AnnotationColor::GREEN, false);
    model.select_tool(AnnotationTool::Arrow);
    assert_eq!(model.style().color, AnnotationTool::Arrow.default_style().color);
    assert_eq!(model.drawing_style(AnnotationTool::Text).color, AnnotationColor::GREEN);
}

// MARK: Text

#[test]
fn text_is_typed_in_place_as_one_step() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    let PointerResult::EditText(id) = model.pointer_down(point(100.0, 100.0), Modifiers::NONE, 1) else { panic!("Not editing") };
    model.pointer_up(point(100.0, 100.0), Modifiers::NONE);
    model.update_editing_text("H");
    model.update_editing_text("Hello");
    let width = model.objects()[0].rect().unwrap().width;
    model.update_editing_text("Hello, world");
    assert!(model.objects()[0].rect().unwrap().width > width);
    model.end_text_editing();
    assert_eq!(model.objects()[0].text, "Hello, world");
    assert!(model.editing_text_id().is_none());
    assert_eq!(ids(&model), HashSet::from([id]));
    model.undo();
    assert!(model.objects().is_empty());
}

#[test]
fn empty_text_is_removed_without_a_step() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    click(&mut model, point(100.0, 100.0), Modifiers::NONE);
    model.update_editing_text("   ");
    model.end_text_editing();
    assert!(model.objects().is_empty());
    assert!(!model.can_undo());
}

#[test]
fn double_click_edits_text() {
    let text = text_object("Hi", point(50.0, 50.0), plain(24.0));
    let mut model = model_with(400.0, 300.0, vec![text.clone()]);
    assert_eq!(model.pointer_down(point(60.0, 60.0), Modifiers::NONE, 2), PointerResult::EditText(text.id));
    assert_eq!(model.editing_text_id(), Some(text.id));
}

#[test]
fn the_text_tool_edits_text_on_click() {
    let text = text_object("Hi", point(50.0, 50.0), plain(24.0));
    let mut model = model_with(400.0, 300.0, vec![text.clone()]);
    model.select_tool(AnnotationTool::Text);
    click(&mut model, point(60.0, 60.0), Modifiers::NONE);
    assert_eq!(model.editing_text_id(), Some(text.id));
    // Dragging moves it instead.
    model.end_text_editing();
    drag(&mut model, point(60.0, 60.0), point(90.0, 60.0), Modifiers::NONE);
    assert!(model.editing_text_id().is_none());
    assert_eq!(model.objects()[0].rect().unwrap().min_x(), 80.0);
}

#[test]
fn style_changes_while_typing_keep_typing() {
    let mut model = model();
    model.select_tool(AnnotationTool::Text);
    model.pointer_down(point(100.0, 100.0), Modifiers::NONE, 1);
    model.update_editing_text("Hello");
    model.set_color(AnnotationColor::BLUE, false);
    model.set_text_size(36.0, false);
    model.set_text_effect(TextEffect::Background);
    assert!(model.editing_text_id().is_some());
    assert_eq!(model.objects()[0].style.color, AnnotationColor::BLUE);
    assert_eq!(model.objects()[0].style.size, 36.0);
    assert_eq!(model.objects()[0].style.typography.effect, TextEffect::Background);
    model.end_text_editing();
    // Typing and styling are one step.
    model.undo();
    assert!(model.objects().is_empty());
}

// MARK: Redrawing

#[test]
fn only_what_changed_is_redrawn() {
    let style = AnnotationStyle { size: 4.0, has_shadow: false, ..Default::default() };
    let a = boxed_with(K::Rectangle, rect(10.0, 10.0, 50.0, 50.0), style.clone());
    let b = boxed_with(K::Rectangle, rect(300.0, 300.0, 50.0, 50.0), style);
    let mut moved = a.clone();
    moved.shape = AnnotationShape::Box(rect(20.0, 10.0, 50.0, 50.0));
    let area = AnnotationModel::changed_area(&[a.clone(), b.clone()], &[moved, b.clone()]).unwrap();
    assert!(area.contains_rect(rect(10.0, 10.0, 60.0, 50.0)));
    assert!(!area.intersects(rect(300.0, 300.0, 50.0, 50.0)));
    // The stacking order, or a spotlight: everything.
    assert!(AnnotationModel::changed_area(&[a.clone(), b.clone()], &[b.clone(), a.clone()]).is_none());
    let spotlight = boxed(K::Spotlight, rect(0.0, 0.0, 10.0, 10.0));
    assert!(AnnotationModel::changed_area(std::slice::from_ref(&a), &[a.clone(), spotlight]).is_none());
    // Removed: its old place.
    assert!(AnnotationModel::changed_area(&[a, b.clone()], &[b]).unwrap().contains_rect(rect(10.0, 10.0, 50.0, 50.0)));
}

#[test]
fn a_loupe_is_redrawn_when_what_it_enlarges_changes() {
    let loupe = boxed_with(K::Magnifier, rect(100.0, 100.0, 80.0, 80.0), AnnotationStyle { magnification: 2.0, ..Default::default() });
    let loupe_bounds = geometry::painted_bounds(&loupe);
    let hidden = boxed(K::Censor, rect(135.0, 135.0, 10.0, 10.0));
    let area = AnnotationModel::changed_area(std::slice::from_ref(&loupe), &[loupe.clone(), hidden.clone()]).unwrap();
    assert!(area.contains_rect(loupe_bounds));
    let mut moved = hidden.clone();
    moved.shape = AnnotationShape::Box(rect(300.0, 300.0, 10.0, 10.0));
    assert!(AnnotationModel::changed_area(&[loupe.clone(), hidden], &[loupe.clone(), moved]).unwrap().contains_rect(loupe_bounds));
    let far = boxed(K::Censor, rect(300.0, 300.0, 10.0, 10.0));
    assert!(!AnnotationModel::changed_area(std::slice::from_ref(&loupe), &[loupe.clone(), far]).unwrap().intersects(loupe_bounds));
}

// MARK: Changes

#[test]
fn unexported_changes_are_tracked() {
    let mut model = model();
    assert!(!model.has_unexported_changes());
    model.select_tool(AnnotationTool::Rectangle);
    drag(&mut model, point(10.0, 10.0), point(100.0, 100.0), Modifiers::NONE);
    assert!(model.has_unexported_changes());
    // A copy made of these annotations, then one more drawn while it rendered.
    let exported = model.objects().to_vec();
    drag(&mut model, point(150.0, 150.0), point(250.0, 250.0), Modifiers::NONE);
    model.mark_exported(exported);
    assert!(model.has_unexported_changes());
    model.mark_exported(model.objects().to_vec());
    assert!(!model.has_unexported_changes());
}

#[test]
fn copied_annotations_carry_no_seeds() {
    let mut area = boxed(K::Censor, rect(0.0, 0.0, 50.0, 50.0));
    area.seed = 1234;
    let mut model = model_with(400.0, 300.0, vec![area]);
    model.select_all();
    let data = model.copied_selection().unwrap();
    let copied = AnnotationObject::list_from_json(&data).unwrap();
    assert_eq!(copied.iter().map(|o| o.seed).collect::<Vec<_>>(), [0]);
    assert!(model.paste(&data));
    assert_ne!(model.objects().last().unwrap().seed, 0);
}

// MARK: Pauses

#[test]
fn bursts_end_after_a_pause() {
    let r = boxed(K::Rectangle, rect(50.0, 50.0, 100.0, 100.0));
    let mut model = model_with(400.0, 300.0, vec![r.clone()]);
    model.set_selection(HashSet::from([r.id]));
    model.nudge(1.0, 0.0);
    model.nudge(1.0, 0.0);
    let token = model.timers().commit.unwrap();
    model.fire(super::model::Timer::Commit, token);
    assert!(model.timers().commit.is_none());
    model.nudge(1.0, 0.0);
    let token = model.timers().commit.unwrap();
    model.fire(super::model::Timer::Commit, token);
    model.undo();
    assert_eq!(model.objects()[0].rect().unwrap().min_x(), 52.0);
}
