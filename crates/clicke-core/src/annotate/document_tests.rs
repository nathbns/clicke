//! The document's editing operations, the undo history, coding and the remembered settings
//! (`AnnotationDocumentTests.swift`).

use std::collections::HashSet;

use serde_json::Value;

use super::color::AnnotationColor;
use super::history::AnnotationHistory;
use super::object::{AnnotationDocument, AnnotationKind, AnnotationObject, AnnotationShape, Arrangement};
use super::settings::AnnotateSettings;
use super::style::{AnnotationFill, AnnotationStyle, ArrowStyle, CensorMode, CounterStyle, SpotlightShape};
use super::test_support::*;
use super::tool::AnnotationTool;
use super::typography::TextPreset;

fn counters(numbers: &[i64]) -> Vec<AnnotationObject> {
    numbers.iter().enumerate().map(|(i, n)| counter(rect(i as f64 * 40.0, 0.0, 30.0, 30.0), *n)).collect()
}

fn ids(objects: &[AnnotationObject]) -> Vec<super::AnnotationId> { objects.iter().map(|o| o.id).collect() }

// MARK: Counters

#[test]
fn deleting_a_counter_closes_the_gap() {
    let mut document = AnnotationDocument::new([400.0, 100.0], counters(&[1, 2, 3, 4]));
    let id = document.objects[1].id;
    document.remove(&HashSet::from([id]));
    assert_eq!(document.objects.iter().map(|o| o.number).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(document.next_counter_number(), 4);
}

#[test]
fn duplicated_counters_continue_the_sequence() {
    let mut document = AnnotationDocument::new([400.0, 100.0], counters(&[1, 2]));
    let all: HashSet<_> = ids(&document.objects).into_iter().collect();
    let copies = document.duplicate(&all, [10.0, 10.0]);
    assert_eq!(copies.len(), 2);
    assert_eq!(document.objects.iter().map(|o| o.number).collect::<Vec<_>>(), [1, 2, 3, 4]);
    let copy = document.object(copies[0]).unwrap();
    assert_eq!(copy.rect(), Some(rect(10.0, 10.0, 30.0, 30.0)));
    assert_ne!(copy.seed, document.objects[0].seed);
}

#[test]
fn counter_labels() {
    assert_eq!(CounterStyle::Decimal.label(12), "12");
    assert_eq!(CounterStyle::Roman.label(4), "IV");
    assert_eq!(CounterStyle::Roman.label(1994), "MCMXCIV");
    assert_eq!(CounterStyle::Uppercase.label(1), "A");
    assert_eq!(CounterStyle::Uppercase.label(27), "AA");
    assert_eq!(CounterStyle::Lowercase.label(2), "b");
}

// MARK: Arrange

#[test]
fn arrange_moves_the_selection_in_the_stack() {
    let objects: Vec<_> = (0..4).map(|i| boxed(AnnotationKind::Rectangle, rect(i as f64, 0.0, 10.0, 10.0))).collect();
    let id = ids(&objects);
    let mut document = AnnotationDocument::new([100.0, 100.0], objects);
    let one = |i: usize| HashSet::from([id[i]]);

    document.arrange(&one(1), Arrangement::Front);
    assert_eq!(ids(&document.objects), [id[0], id[2], id[3], id[1]]);
    document.arrange(&one(1), Arrangement::Back);
    assert_eq!(ids(&document.objects), [id[1], id[0], id[2], id[3]]);
    document.arrange(&one(1), Arrangement::Forward);
    assert_eq!(ids(&document.objects), [id[0], id[1], id[2], id[3]]);
    document.arrange(&HashSet::from([id[2], id[3]]), Arrangement::Backward);
    assert_eq!(ids(&document.objects), [id[0], id[2], id[3], id[1]]);
    assert!(!document.can_arrange(&one(0), Arrangement::Back));
    assert!(document.can_arrange(&one(0), Arrangement::Front));
}

#[test]
fn arrange_moves_among_what_is_painted_together() {
    let hidden = boxed(AnnotationKind::Censor, rect(0.0, 0.0, 10.0, 10.0));
    let other_hidden = boxed(AnnotationKind::Censor, rect(5.0, 5.0, 10.0, 10.0));
    let arrow = arrow(0.0, 0.0, 20.0, 20.0);
    let text = boxed(AnnotationKind::Text, rect(0.0, 0.0, 20.0, 10.0));
    let spotlight = boxed(AnnotationKind::Spotlight, rect(0.0, 0.0, 50.0, 50.0));
    let mut document = AnnotationDocument::new([100.0, 100.0], vec![hidden.clone(), arrow.clone(), other_hidden.clone(), text.clone(), spotlight.clone()]);

    // A hidden area is under every annotation whatever the order: moving it past them changes
    // nothing, so Arrange is off.
    assert!(!document.can_arrange(&HashSet::from([other_hidden.id]), Arrangement::Front));
    assert!(document.can_arrange(&HashSet::from([hidden.id]), Arrangement::Front));
    // Spotlights dim all at once.
    assert!(Arrangement::ALL.iter().all(|a| !document.can_arrange(&HashSet::from([spotlight.id]), *a)));

    // Moves happen among the same kind; the others keep their places.
    document.arrange(&HashSet::from([arrow.id]), Arrangement::Front);
    assert_eq!(ids(&document.objects), [hidden.id, text.id, other_hidden.id, arrow.id, spotlight.id]);
    document.arrange(&HashSet::from([hidden.id, text.id]), Arrangement::Front);
    assert_eq!(ids(&document.objects), [other_hidden.id, arrow.id, hidden.id, text.id, spotlight.id]);
}

// MARK: Coding

#[test]
fn documents_survive_a_coding_round_trip() {
    let mut text = object(
        AnnotationKind::Text,
        AnnotationShape::Box(rect(0.0, 0.0, 50.0, 20.0)),
        AnnotationStyle::default().with_preset(TextPreset::Card),
    );
    text.text = "Hello “there” 👋".into();
    let mut roman = boxed_with(AnnotationKind::Counter, rect(0.0, 0.0, 32.0, 32.0), AnnotationStyle { counter_style: CounterStyle::Roman, ..Default::default() });
    roman.number = 9;
    let objects = vec![
        bent_arrow(1.0, 2.0, 30.0, 40.0, -12.0),
        boxed_with(AnnotationKind::Rectangle, rect(5.0, 6.0, 70.0, 80.0), AnnotationStyle { fill: AnnotationFill::Semi, ..AnnotationStyle::new(AnnotationColor::BLUE, 7.0) }),
        text,
        roman,
        object(AnnotationKind::Pen, AnnotationShape::Stroke(vec![point(0.0, 0.0), point(1.5, 2.25)]), AnnotationStyle::default()),
        boxed_with(AnnotationKind::Censor, rect(1.0, 1.0, 2.0, 2.0), AnnotationStyle { censor_mode: CensorMode::Blur, ..Default::default() }),
        boxed_with(AnnotationKind::Spotlight, rect(1.0, 1.0, 2.0, 2.0), AnnotationStyle { spotlight_shape: SpotlightShape::Ellipse, dimming: 0.7, ..Default::default() }),
        boxed_with(AnnotationKind::Magnifier, rect(1.0, 1.0, 2.0, 2.0), AnnotationStyle { magnification: 3.0, ..Default::default() }),
    ];
    let document = AnnotationDocument::new([1440.0, 900.0], objects);
    let data = serde_json::to_vec(&document.to_json()).unwrap();
    let decoded = AnnotationDocument::from_json(&serde_json::from_slice::<Value>(&data).unwrap()).unwrap();
    assert_eq!(decoded, document);
}

#[test]
fn styles_decode_tolerantly() {
    let json = r#"{"color":{"red":1,"green":0,"blue":0},"size":-3,"fill":"plaid","dimming":5,"hasShadow":false}"#;
    let style = AnnotationStyle::from_json(&serde_json::from_str(json).unwrap()).unwrap();
    assert_eq!(style.color, AnnotationColor::rgb(1.0, 0.0, 0.0));
    assert_eq!(style.size, AnnotationStyle::default().size);
    assert_eq!(style.fill, AnnotationFill::None);
    assert_eq!(style.dimming, 0.9);
    assert!(!style.has_shadow);
    assert_eq!(style.arrow_style, ArrowStyle::Standard);
}

#[test]
fn settings_keep_the_styles_they_can_read() {
    let json = r#"{"styles":{"arrow":{"size":8},"text":"broken","unknownTool":{"size":3}},"lastTool":"spaceship","customColors":[{"red":0.5,"green":0.5,"blue":0.5}]}"#;
    let settings = AnnotateSettings::from_data(Some(json.as_bytes()));
    assert_eq!(settings.style(AnnotationTool::Arrow).size, 8.0);
    assert_eq!(settings.style(AnnotationTool::Text), AnnotationTool::Text.default_style());
    assert_eq!(settings.styles.len(), 1);
    assert_eq!(settings.last_tool, AnnotationTool::Arrow);
    assert_eq!(settings.custom_colors.len(), 1);
}

#[test]
fn settings_survive_a_round_trip() {
    let mut settings = AnnotateSettings::default();
    settings.set_style(AnnotationStyle::new(AnnotationColor::BLUE, 9.0), AnnotationTool::Pen);
    settings.last_tool = AnnotationTool::Magnifier;
    settings.remember_custom_color(AnnotationColor::rgb(0.1, 0.2, 0.3));
    settings.remember_font(super::typography::FontFamily::new("Avenir Next"));
    assert_eq!(AnnotateSettings::from_data(Some(&settings.to_data())), settings);
}

#[test]
fn custom_colors_are_remembered_most_recent_first() {
    let mut settings = AnnotateSettings::default();
    let gray = AnnotationColor::rgb(0.5, 0.5, 0.5);
    let teal = AnnotationColor::rgb(0.0, 0.5, 0.5);
    settings.remember_custom_color(gray);
    settings.remember_custom_color(teal);
    settings.remember_custom_color(gray);
    settings.remember_custom_color(AnnotationColor::RED); // In the palette: not a custom color.
    assert_eq!(settings.custom_colors, [gray, teal]);
}

#[test]
fn tools_have_unique_keys() {
    let keys: String = AnnotationTool::ALL.iter().map(|t| t.key()).collect();
    assert_eq!(keys.chars().collect::<HashSet<_>>().len(), keys.len());
    assert_eq!(keys, "valrfetcmdhpg");
    assert_eq!(AnnotationTool::for_key('G'), Some(AnnotationTool::Magnifier));
    assert_eq!(AnnotationTool::for_key('z'), None);
}

#[test]
fn large_images_get_larger_default_sizes() {
    assert_eq!(AnnotationDocument::new([1512.0, 982.0], Vec::new()).style_unit(), 1.0);
    assert_eq!(AnnotationDocument::new([6000.0, 4000.0], Vec::new()).style_unit(), 3.0);
}

// MARK: - History

fn pair() -> (AnnotationObject, AnnotationObject) { (boxed(AnnotationKind::Rectangle, rect(0.0, 0.0, 1.0, 1.0)), boxed(AnnotationKind::Ellipse, rect(0.0, 0.0, 1.0, 1.0))) }

#[test]
fn a_transaction_without_change_leaves_no_step() {
    let (a, _) = pair();
    let mut history = AnnotationHistory::default();
    history.begin(std::slice::from_ref(&a));
    assert!(!history.commit(std::slice::from_ref(&a)));
    assert!(!history.can_undo());
}

#[test]
fn undo_and_redo_walk_the_steps() {
    let (a, b) = pair();
    let mut history = AnnotationHistory::default();
    history.record(&[], std::slice::from_ref(&a));
    history.record(std::slice::from_ref(&a), &[a.clone(), b.clone()]);
    assert_eq!(history.undo(&[a.clone(), b.clone()]), Some(vec![a.clone()]));
    assert_eq!(history.undo(std::slice::from_ref(&a)), Some(vec![]));
    assert_eq!(history.undo(&[]), None);
    assert_eq!(history.redo(&[]), Some(vec![a.clone()]));
    assert_eq!(history.redo(std::slice::from_ref(&a)), Some(vec![a.clone(), b.clone()]));
    assert_eq!(history.redo(&[a, b]), None);
}

#[test]
fn a_new_change_clears_redo() {
    let (a, b) = pair();
    let mut history = AnnotationHistory::default();
    history.record(&[], std::slice::from_ref(&a));
    history.undo(&[a]);
    assert!(history.can_redo());
    history.record(&[], &[b]);
    assert!(!history.can_redo());
}

#[test]
fn only_the_first_begin_counts() {
    let (a, b) = pair();
    let mut history = AnnotationHistory::default();
    history.begin(&[]);
    history.begin(std::slice::from_ref(&a));
    history.commit(&[a.clone(), b.clone()]);
    assert_eq!(history.undo(&[a, b]), Some(vec![]));
}

#[test]
fn cancelling_returns_the_starting_point() {
    let (a, _) = pair();
    let mut history = AnnotationHistory::default();
    history.begin(std::slice::from_ref(&a));
    assert_eq!(history.cancel(), Some(vec![a]));
    assert!(!history.can_undo());
}

#[test]
fn the_history_is_bounded() {
    let mut history = AnnotationHistory::new(3);
    let mut objects: Vec<AnnotationObject> = Vec::new();
    for _ in 0..5 {
        let mut next = objects.clone();
        next.push(boxed(AnnotationKind::Rectangle, rect(0.0, 0.0, 0.0, 0.0)));
        history.record(&objects, &next);
        objects = next;
    }
    assert_eq!(history.undo_count(), 3);
}
