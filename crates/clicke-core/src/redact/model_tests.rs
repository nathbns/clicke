//! Ported from `RedactionModeSessionTests.swift` and `RedactionEditorModelTests` (the parts that
//! don't need the app: finishing, rendering and detection are tested in the app crate).

use super::*;

fn proposal(kind: RedactionKind, x: f64, y: f64, w: f64, h: f64) -> RedactionProposal { RedactionProposal::new(kind, Rect::new(x, y, w, h)) }

/// A 200 × 100 pixel image at 2×, ready to edit.
fn editor(proposals: &[RedactionProposal]) -> RedactionEditor {
    let mut editor = RedactionEditor::new([200.0, 100.0], 2.0, proposals, None);
    editor.ready();
    editor
}

fn draw(editor: &mut RedactionEditor, from: [f64; 2], to: [f64; 2]) -> Option<u64> {
    editor.begin_interaction(HitTarget::Image, from, 2.0);
    editor.update_interaction(to);
    editor.end_interaction()
}

#[test]
fn proposals_are_marked_once_the_image_is_ready() {
    let token = proposal(RedactionKind::AccessToken, 10.0, 10.0, 60.0, 20.0);
    let mut editor = RedactionEditor::new([200.0, 100.0], 2.0, std::slice::from_ref(&token), None);
    assert!(editor.has_unapplied_changes(), "before the image is even ready");
    assert!(editor.regions().is_empty());
    editor.ready();
    assert_eq!(editor.regions().iter().map(|r| r.rect).collect::<Vec<_>>(), [token.rect]);
    assert_eq!(editor.regions()[0].style, RedactionStyle::Solid, "secrets get a solid block");
    assert!(editor.has_unapplied_changes());
    assert!(editor.can_undo());
    // Ready only once.
    editor.ready();
    assert_eq!(editor.regions().len(), 1);
}

#[test]
fn proposals_become_regions_with_their_fill_in_one_step() {
    let mut barcode = proposal(RedactionKind::Barcode, 200.0, 10.0, 60.0, 60.0);
    barcode.is_secret = true;
    let mut editor = RedactionEditor::new(
        [600.0, 200.0],
        1.0,
        &[proposal(RedactionKind::Email, 10.0, 10.0, 100.0, 20.0), proposal(RedactionKind::AccessToken, 10.0, 50.0, 100.0, 20.0), barcode],
        None,
    );
    editor.ready();
    assert_eq!(editor.regions().iter().map(|r| r.style).collect::<Vec<_>>(), [RedactionStyle::Pixelate, RedactionStyle::Solid, RedactionStyle::Solid]);
    assert_eq!(editor.status(), Some(RedactionStatus::Found(3)));
    editor.undo();
    assert!(editor.regions().is_empty());
}

#[test]
fn proposals_found_in_another_copy_are_scaled() {
    let mut editor = RedactionEditor::new([200.0, 100.0], 2.0, &[proposal(RedactionKind::Email, 40.0, 20.0, 80.0, 40.0)], Some([400.0, 200.0]));
    editor.ready();
    assert_eq!(editor.regions()[0].rect, Rect::new(20.0, 10.0, 40.0, 20.0));
}

#[test]
fn nothing_marked_has_no_changes() {
    let editor = editor(&[]);
    assert!(!editor.has_unapplied_changes());
    assert!(editor.shows_hint());
}

#[test]
fn drawn_areas_undo_redo_and_nudge() {
    let mut editor = editor(&[]);
    let id = draw(&mut editor, [10.0, 10.0], [60.0, 40.0]).unwrap();
    assert_eq!(editor.regions().len(), 1);
    assert_eq!(editor.selected_id(), Some(id));
    assert!(editor.has_unapplied_changes());

    editor.undo();
    assert!(editor.regions().is_empty());
    assert!(editor.can_redo());
    editor.redo();
    assert_eq!(editor.regions().len(), 1);
    assert_eq!(editor.selected_id(), None, "the selection went with the undone area");

    editor.select(Some(id));
    editor.nudge_selection(500.0, 0.0);
    assert_eq!(editor.regions()[0].rect, Rect::new(150.0, 10.0, 50.0, 30.0), "kept inside the image");
    assert!(editor.can_delete_selection());
    editor.delete_selection();
    assert!(editor.regions().is_empty());
}

#[test]
fn tiny_drags_draw_nothing() {
    let mut editor = editor(&[]);
    assert_eq!(draw(&mut editor, [10.0, 10.0], [11.0, 30.0]), None);
    assert!(editor.regions().is_empty());
    assert!(!editor.can_undo());
    assert!(editor.draft().is_none());
}

#[test]
fn drawing_is_clamped_to_the_image() {
    let mut editor = editor(&[]);
    draw(&mut editor, [-20.0, -20.0], [500.0, 50.0]);
    assert_eq!(editor.regions()[0].rect, Rect::new(0.0, 0.0, 200.0, 50.0));
}

#[test]
fn moving_and_resizing_are_one_undo_step() {
    let mut editor = editor(&[]);
    let id = draw(&mut editor, [10.0, 10.0], [60.0, 40.0]).unwrap();
    editor.begin_interaction(HitTarget::Region(id), [20.0, 20.0], 2.0);
    assert_eq!(editor.interaction_kind(), Some(InteractionKind::Moving));
    editor.update_interaction([25.0, 20.0]);
    editor.update_interaction([30.0, 25.0]);
    editor.end_interaction();
    assert_eq!(editor.regions()[0].rect, Rect::new(20.0, 15.0, 50.0, 30.0));

    editor.begin_interaction(HitTarget::Handle(id, Corner::BottomRight), [70.0, 45.0], 4.0);
    editor.update_interaction([21.0, 16.0]); // past the anchor: kept at the minimum side
    editor.end_interaction();
    assert_eq!(editor.regions()[0].rect, Rect::new(20.0, 15.0, 4.0, 4.0));

    editor.undo();
    assert_eq!(editor.regions()[0].rect, Rect::new(20.0, 15.0, 50.0, 30.0));
    editor.undo();
    assert_eq!(editor.regions()[0].rect, Rect::new(10.0, 10.0, 50.0, 30.0));
}

#[test]
fn style_changes_follow_the_selection() {
    let mut editor = editor(&[]);
    let id = draw(&mut editor, [10.0, 10.0], [60.0, 40.0]).unwrap();
    editor.set_style(RedactionStyle::Blur);
    assert_eq!(editor.regions()[0].style, RedactionStyle::Blur);
    editor.begin_change();
    editor.set_strength(0.2);
    editor.set_strength(0.3);
    editor.end_change();
    assert_eq!(editor.regions()[0].strength, 0.3);
    editor.undo();
    assert_eq!(editor.regions()[0].strength, 0.8, "the slider is one step");
    editor.set_style_of(id, RedactionStyle::Solid);
    assert_eq!(editor.settings().style, RedactionStyle::Solid);
    editor.select(None);
    // Without a selection the settings apply to the next areas only.
    editor.set_fill(RedactionFill::White);
    assert_eq!(editor.regions()[0].fill, RedactionFill::Black);
    let next = draw(&mut editor, [100.0, 10.0], [150.0, 40.0]).unwrap();
    assert_eq!(editor.region(next).unwrap().fill, RedactionFill::White);
}

#[test]
fn findings_can_be_shown_again_and_hidden_by_kind() {
    let mut editor = editor(&[
        proposal(RedactionKind::Email, 0.0, 0.0, 40.0, 10.0),
        proposal(RedactionKind::Email, 0.0, 20.0, 40.0, 10.0),
        proposal(RedactionKind::PhoneNumber, 0.0, 40.0, 40.0, 10.0),
    ]);
    let groups = editor.finding_groups();
    assert_eq!(groups.iter().map(|g| g.kind).collect::<Vec<_>>(), [RedactionKind::Email, RedactionKind::PhoneNumber]);
    assert_eq!(groups[0].findings.len(), 2);
    let first = editor.findings()[0].id;
    assert!(editor.is_hidden(first));
    assert_eq!(editor.regions().iter().map(|r| r.style).collect::<Vec<_>>(), [RedactionStyle::Pixelate, RedactionStyle::Pixelate, RedactionStyle::Solid]);

    editor.set_hidden(false, &[first]);
    assert!(!editor.is_hidden(first));
    assert_eq!(editor.regions().len(), 2);
    assert_eq!(editor.findings().len(), 3);

    let emails: Vec<u64> = editor.finding_groups()[0].findings.iter().map(|f| f.id).collect();
    editor.set_hidden(true, &emails);
    assert_eq!(editor.regions().len(), 3);
    editor.undo();
    assert_eq!(editor.regions().len(), 2);

    let phone = editor.finding_groups()[1].findings[0].id;
    editor.delete(phone);
    assert!(!editor.is_hidden(phone));

    editor.set_hidden(false, &emails);
    assert!(!editor.has_unapplied_changes());
}

#[test]
fn shown_findings_come_back_with_their_shape_and_style() {
    let mut editor = editor(&[proposal(RedactionKind::Email, 0.0, 0.0, 40.0, 10.0)]);
    let id = editor.findings()[0].id;
    editor.select(Some(id));
    editor.set_style(RedactionStyle::Blur);
    editor.nudge_selection(5.0, 5.0);
    editor.set_hidden(false, &[id]);
    editor.set_hidden(true, &[id]);
    let region = editor.region(id).unwrap();
    assert_eq!(region.style, RedactionStyle::Blur);
    assert_eq!(region.rect, Rect::new(5.0, 5.0, 40.0, 10.0));
}

#[test]
fn finding_again_doesnt_list_twice_nor_hide_what_was_shown() {
    let face = DetectedArea { rect: Rect::new(100.0, 10.0, 40.0, 40.0), kind: RedactionKind::Face, prefers_solid_fill: false };
    let mut editor = editor(&[]);
    assert!(editor.begin_detection());
    assert!(!editor.begin_detection(), "one search at a time");
    editor.finish_detection(Some(vec![face]));
    assert_eq!(editor.findings().iter().map(|f| f.kind).collect::<Vec<_>>(), [RedactionKind::Face]);
    assert_eq!(editor.regions().iter().map(|r| r.rect).collect::<Vec<_>>(), [face.rect]);
    assert_eq!(editor.status(), Some(RedactionStatus::Found(1)));

    editor.begin_detection();
    editor.finish_detection(Some(vec![face]));
    assert_eq!(editor.findings().len(), 1);
    assert_eq!(editor.status(), Some(RedactionStatus::AlreadyHidden(1)));

    let finding = editor.findings()[0].id;
    editor.set_hidden(false, &[finding]);
    editor.begin_detection();
    editor.finish_detection(Some(vec![face]));
    assert_eq!(editor.findings().len(), 1);
    assert!(!editor.is_hidden(finding), "the user showed it: it stays shown");
    assert_eq!(editor.status(), Some(RedactionStatus::Found(1)));
}

#[test]
fn areas_under_a_drawn_region_are_already_hidden() {
    let mut editor = editor(&[]);
    draw(&mut editor, [0.0, 0.0], [100.0, 50.0]);
    editor.begin_detection();
    editor.finish_detection(Some(vec![DetectedArea { rect: Rect::new(10.0, 10.0, 40.0, 10.0), kind: RedactionKind::Email, prefers_solid_fill: false }]));
    assert!(editor.findings().is_empty());
    assert_eq!(editor.status(), Some(RedactionStatus::AlreadyHidden(1)));

    editor.begin_detection();
    editor.finish_detection(Some(vec![]));
    assert_eq!(editor.status(), Some(RedactionStatus::NothingFound));
    editor.begin_detection();
    editor.finish_detection(None);
    assert_eq!(editor.status(), Some(RedactionStatus::DetectionFailed));
    assert!(!editor.is_detecting());
}

#[test]
fn list_names() {
    let mut editor = editor(&[
        proposal(RedactionKind::Email, 0.0, 0.0, 40.0, 10.0),
        proposal(RedactionKind::Email, 0.0, 20.0, 40.0, 10.0),
        proposal(RedactionKind::Iban, 0.0, 40.0, 40.0, 10.0),
    ]);
    draw(&mut editor, [100.0, 10.0], [150.0, 40.0]);
    let titles: Vec<Title> = editor.regions().iter().map(|r| editor.region_title(r.id)).collect();
    assert_eq!(
        titles,
        [
            Title::Item { kind: RedactionKind::Email, number: Some(1) },
            Title::Item { kind: RedactionKind::Email, number: Some(2) },
            Title::Item { kind: RedactionKind::Iban, number: None },
            Title::Area(1),
        ]
    );
}

#[test]
fn hit_targets() {
    let mut editor = editor(&[]);
    let id = draw(&mut editor, [10.0, 10.0], [60.0, 40.0]).unwrap();
    // The image drawn at (100, 100), one point per pixel.
    let transform = CanvasTransform { image_rect: Rect::new(100.0, 100.0, 200.0, 100.0), scale: 1.0 };
    assert_eq!(editor.hit_target([160.0, 140.0], &transform, 10.0), HitTarget::Handle(id, Corner::BottomRight));
    assert_eq!(editor.hit_target([130.0, 120.0], &transform, 10.0), HitTarget::Region(id));
    assert_eq!(editor.hit_target([250.0, 150.0], &transform, 10.0), HitTarget::Image);
    assert_eq!(editor.hit_target([90.0, 150.0], &transform, 10.0), HitTarget::Image, "the margin draws too");
    assert_eq!(editor.hit_target([20.0, 20.0], &transform, 10.0), HitTarget::Outside);
    editor.select(None);
    assert_eq!(editor.hit_target([160.0, 140.0], &transform, 10.0), HitTarget::Region(id), "handles only on the selection");
}

#[test]
fn nothing_changes_while_applying_or_before_ready() {
    let mut waiting = RedactionEditor::new([200.0, 100.0], 2.0, &[], None);
    waiting.begin_interaction(HitTarget::Image, [0.0, 0.0], 2.0);
    waiting.update_interaction([50.0, 50.0]);
    assert_eq!(waiting.end_interaction(), None);
    assert!(!waiting.begin_detection());

    let mut editor = editor(&[proposal(RedactionKind::Email, 0.0, 0.0, 40.0, 10.0)]);
    editor.begin_applying();
    editor.clear_all();
    editor.undo();
    assert_eq!(editor.regions().len(), 1);
    editor.finish_applying(true);
    assert_eq!(editor.status(), Some(RedactionStatus::ApplyFailed));
    editor.clear_all();
    assert!(editor.regions().is_empty());
}

#[test]
fn undo_history_is_bounded() {
    let mut editor = editor(&[]);
    for i in 0..(MAXIMUM_UNDO_STEPS + 20) {
        let x = (i % 100) as f64;
        draw(&mut editor, [x, 0.0], [x + 50.0, 50.0]);
    }
    let mut steps = 0;
    while editor.can_undo() {
        editor.undo();
        steps += 1;
    }
    assert_eq!(steps, MAXIMUM_UNDO_STEPS);
}
