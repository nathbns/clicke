//! Redact in the Studio, without a window: starting on a layer, marking areas, the keys, undo,
//! leaving (the areas baked into the layer as one undo step) or discarding, and reviews.

use std::sync::Arc;

use clicke_core::document::modes::ModeId;
use clicke_core::document::{LayerCrop, LayerImage};
use clicke_core::image::Bitmap;
use clicke_core::privacy::PrivacyReport;
use clicke_core::redact::model::{HitTarget, RedactionStatus, Title};
use clicke_core::redact::{DetectionError, RedactionKind, RedactionProposal, RedactionStyle};
use clicke_core::text::Rect;
use rune::{Key, KeyEvent, Mods, Tx};

use super::{Zoom, detected, edit, find_sensitive_information, inspector, review, zoom};
use crate::app::Clicke;
use crate::editor::{self, modes, studio};

/// 400 × 200 px at 2×: red, green (top), blue, yellow (bottom).
fn quadrants() -> Bitmap {
    let (w, h) = (400u32, 200u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(match (x < w / 2, y < h / 2) {
                (true, true) => &[255, 0, 0, 255],
                (false, true) => &[0, 255, 0, 255],
                (true, false) => &[0, 0, 255, 255],
                (false, false) => &[255, 255, 0, 255],
            });
        }
    }
    Bitmap::new(w, h, 2.0, rgba).expect("a bitmap")
}

/// The Studio on [`quadrants`], its layer selected, nothing to save yet.
fn studio() -> Clicke {
    let mut s = Clicke::new();
    editor::open_image(&mut s, quadrants(), &mut Tx::default());
    s.editor.is_open = true;
    let session = s.editor.session.as_mut().expect("a document");
    session.selected = session.doc.top_item().map(|i| i.id);
    session.mark_exported();
    s
}

/// [`studio`], in Redact.
fn redacting() -> Clicke {
    let mut s = studio();
    modes::select(&mut s, ModeId::REDACT, modes::Start::default(), &mut Tx::default());
    s
}

fn press(s: &mut Clicke, key: Key, mods: Mods) -> bool { studio::on_key(s, &KeyEvent { key, mods }, &mut Tx::default()) }

fn command() -> Mods { Mods { cmd: true, ..Mods::default() } }

/// Draws an area from `a` to `b` (image pixels).
fn draw(s: &mut Clicke, a: [f64; 2], b: [f64; 2]) {
    edit(s, &mut Tx::default(), |e| {
        e.begin_interaction(HitTarget::Image, a, 4.0);
        e.update_interaction(b);
        e.end_interaction();
    });
}

/// The front layer's visible pixels.
fn layer(s: &Clicke) -> Bitmap {
    let item = s.editor.session.as_ref().and_then(|x| x.doc.top_item()).expect("a layer");
    item.image.cropped(&item.crop)
}

fn front(s: &Clicke) -> (u64, Arc<LayerImage>, LayerCrop) {
    s.editor.session.as_ref().and_then(|x| x.doc.top_item()).map(|i| (i.id, i.image.clone(), i.crop)).expect("a layer")
}

fn regions(s: &Clicke) -> usize { s.redact.session.as_ref().map_or(0, |x| x.editor.regions().len()) }

fn undo_count(s: &Clicke) -> usize { s.editor.session.as_ref().map_or(0, |x| x.history().undo_count()) }

fn status(s: &Clicke) -> Option<RedactionStatus> { s.redact.session.as_ref().and_then(|x| x.editor.status()) }

fn email(rect: Rect) -> Vec<RedactionProposal> { vec![RedactionProposal::new(RedactionKind::Email, rect)] }

#[test]
fn redact_is_a_mode_of_the_studio() {
    assert!(modes::items().iter().any(|i| i.id == ModeId::REDACT));
    let s = redacting();
    assert_eq!(modes::current(&s), ModeId::REDACT);
    let session = s.redact.session.as_ref().expect("Redact runs");
    // Headless: the working copy is made in place, so editing can start.
    assert!(session.editor.can_edit());
    assert_eq!(session.editor.pixel_size(), [400.0, 200.0]);
    assert_eq!(session.editor.pixels_per_point(), 2.0);
    assert!(session.editor.shows_hint());
    // Nothing marked: nothing to lose.
    assert!(!editor::has_unexported_changes(&s));
}

#[test]
fn leaving_hides_the_marked_areas_as_one_undo_step() {
    let mut s = redacting();
    let before = undo_count(&s);
    edit(&mut s, &mut Tx::default(), |e| e.set_style(RedactionStyle::Solid));
    draw(&mut s, [20.0, 20.0], [80.0, 60.0]);
    assert_eq!(regions(&s), 1);
    // The marked area would be lost: closing asks first. Nothing is hidden yet.
    assert!(editor::has_unexported_changes(&s));
    assert_eq!(layer(&s).pixel(30, 30), [255, 0, 0, 255]);

    // Esc deselects the area, then leaves Redact.
    assert!(press(&mut s, Key::Escape, Mods::default()));
    assert_eq!(modes::current(&s), ModeId::REDACT);
    assert!(press(&mut s, Key::Escape, Mods::default()));
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(s.redact.session.is_none());

    let image = layer(&s);
    assert_eq!([image.width, image.height], [400, 200]);
    assert_eq!(image.scale, 2.0);
    assert_eq!(image.pixel(30, 30), [0, 0, 0, 255]);
    assert_eq!(image.pixel(79, 59), [0, 0, 0, 255]);
    assert_eq!(image.pixel(81, 30), [255, 0, 0, 255]);
    assert_eq!(image.pixel(300, 150), [255, 255, 0, 255]);
    assert_eq!(undo_count(&s), before + 1);

    // One ⌘Z brings the pixels back.
    assert!(press(&mut s, Key::Command('z'), command()));
    assert_eq!(layer(&s).pixel(30, 30), [255, 0, 0, 255]);
}

#[test]
fn leaving_with_nothing_marked_changes_nothing() {
    let mut s = redacting();
    let (_, source, _) = front(&s);
    modes::select(&mut s, ModeId::STYLE, modes::Start::default(), &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(Arc::ptr_eq(&source, &front(&s).1));
    assert_eq!(undo_count(&s), 0);
}

#[test]
fn discarding_leaves_the_layer_as_it_was() {
    let mut s = redacting();
    draw(&mut s, [20.0, 20.0], [80.0, 60.0]);
    modes::discard_run(&mut s, &mut Tx::default());
    assert!(s.redact.session.is_none());
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert_eq!(layer(&s).pixel(30, 30), [255, 0, 0, 255]);
    assert!(!editor::has_unexported_changes(&s));
}

#[test]
fn undo_and_redo_stay_in_redact() {
    let mut s = redacting();
    draw(&mut s, [10.0, 10.0], [50.0, 50.0]);
    draw(&mut s, [100.0, 100.0], [150.0, 150.0]);
    assert_eq!(regions(&s), 2);
    assert!(press(&mut s, Key::Command('z'), command()));
    assert_eq!(regions(&s), 1);
    assert!(press(&mut s, Key::Command('z'), Mods { shift: true, ..command() }));
    assert_eq!(regions(&s), 2);
    // The document's history is untouched meanwhile.
    assert_eq!(undo_count(&s), 0);
    assert_eq!(modes::current(&s), ModeId::REDACT);
}

#[test]
fn keys_delete_nudge_and_zoom() {
    let mut s = redacting();
    draw(&mut s, [10.0, 10.0], [50.0, 50.0]);
    let rect = |s: &Clicke| s.redact.session.as_ref().and_then(|x| x.editor.selected_region()).map(|r| r.rect);
    assert_eq!(rect(&s), Some(Rect::new(10.0, 10.0, 40.0, 40.0)));

    // A point is two pixels at 2×; ⇧: ten points.
    assert!(press(&mut s, Key::Right, Mods::default()));
    assert_eq!(rect(&s).map(|r| r.x), Some(12.0));
    assert!(press(&mut s, Key::Down, Mods { shift: true, ..Mods::default() }));
    assert_eq!(rect(&s).map(|r| r.y), Some(30.0));

    // ⌘+ (⌘=) zooms in, ⌘0 shows the actual size, ⌘9 fits again.
    let viewport = |s: &Clicke| s.redact.session.as_ref().map(|x| x.viewport).expect("Redact runs");
    assert!(press(&mut s, Key::Command('='), command()));
    assert!(viewport(&s).zoom.is_some());
    assert!(press(&mut s, Key::Command('0'), command()));
    assert_eq!(viewport(&s).zoom, Some(1.0));
    assert!(press(&mut s, Key::Command('9'), command()));
    assert!(viewport(&s).is_fitting());

    // Delete removes the selected area, never the layer.
    assert!(press(&mut s, Key::Backspace, Mods::default()));
    assert_eq!(regions(&s), 0);
    assert!(press(&mut s, Key::Backspace, Mods::default()));
    assert_eq!(s.editor.session.as_ref().map(|x| x.doc.items.len()), Some(1));
}

#[test]
fn zoom_commands_clamp() {
    let mut s = redacting();
    let mut tx = Tx::default();
    zoom(&mut s, &mut tx, Zoom::To(100.0));
    assert_eq!(s.redact.session.as_ref().and_then(|x| x.viewport.zoom), Some(8.0));
    zoom(&mut s, &mut tx, Zoom::Fit);
    assert!(s.redact.session.as_ref().is_some_and(|x| x.viewport.is_fitting()));
}

#[test]
fn a_tool_review_marks_its_areas_without_hiding_them() {
    let mut s = studio();
    let (id, source, crop) = front(&s);
    review(&mut s, id, &source, crop, email(Rect::new(10.0, 10.0, 40.0, 20.0)), None, &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::REDACT);
    let session = s.redact.session.as_ref().expect("Redact runs");
    assert_eq!(session.editor.regions().len(), 1);
    assert_eq!(session.editor.findings().len(), 1);
    assert_eq!(undo_count(&s), 0);
    assert_eq!(layer(&s).pixel(20, 15), [255, 0, 0, 255]);
    assert!(editor::has_unexported_changes(&s));
}

#[test]
fn a_review_on_a_cropped_layer_works_on_the_visible_pixels() {
    let mut s = studio();
    let top_right = LayerCrop::from_unit_rect([0.5, 0.0, 0.5, 0.5]);
    let (id, _, _) = front(&s);
    if let Some(session) = &mut s.editor.session {
        session.apply(|doc, _| {
            if let Some(item) = doc.item_mut(id) {
                item.crop = top_right;
            }
        });
    }
    let (_, source, crop) = front(&s);
    // Found in pixels of a copy half as large: scaled to these.
    review(&mut s, id, &source, crop, email(Rect::new(10.0, 10.0, 20.0, 10.0)), Some([100.0, 50.0]), &mut Tx::default());
    let session = s.redact.session.as_ref().expect("Redact runs");
    assert_eq!(session.editor.pixel_size(), [200.0, 100.0]);
    assert_eq!(session.editor.regions()[0].rect, Rect::new(20.0, 20.0, 40.0, 20.0));

    // Leaving: the result replaces the visible part, uncropped.
    modes::select(&mut s, ModeId::STYLE, modes::Start::default(), &mut Tx::default());
    let (_, image, crop) = front(&s);
    assert!(crop.is_full());
    assert_eq!([image.full.width, image.full.height], [200, 100]);
    assert_eq!(image.full.pixel(150, 80), [0, 255, 0, 255]);
}

#[test]
fn a_review_of_a_changed_or_deleted_layer_is_dropped() {
    let mut s = studio();
    let (id, source, crop) = front(&s);
    let other = Arc::new(LayerImage::new(quadrants()));
    review(&mut s, id, &other, crop, email(Rect::new(10.0, 10.0, 40.0, 20.0)), None, &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::STYLE);
    review(&mut s, id + 1000, &source, crop, email(Rect::new(10.0, 10.0, 40.0, 20.0)), None, &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(s.redact.session.is_none());
}

#[test]
fn leaving_during_a_search_waits_for_its_findings() {
    let mut s = redacting();
    let id = {
        let session = s.redact.session.as_mut().expect("Redact runs");
        assert!(session.editor.begin_detection());
        session.id
    };
    modes::select(&mut s, ModeId::STYLE, modes::Start::default(), &mut Tx::default());
    // Still there: what the search finds must not be left out.
    assert!(s.redact.session.is_some());
    assert!(modes::is_finishing(&s));

    let key = RedactionProposal::new(RedactionKind::AccessToken, Rect::new(220.0, 20.0, 60.0, 20.0));
    let report = PrivacyReport { proposals: vec![key], text: None, duration: Default::default() };
    detected(&mut s, id, Ok(report), &mut Tx::default());
    assert_eq!(modes::current(&s), ModeId::STYLE);
    assert!(s.redact.session.is_none());
    // A key is a secret: hidden with a solid fill.
    assert_eq!(layer(&s).pixel(240, 30), [0, 0, 0, 255]);
}

#[test]
fn a_failed_or_cancelled_search_reports_or_stays_quiet() {
    let mut s = redacting();
    let start = |s: &mut Clicke| {
        let session = s.redact.session.as_mut().expect("Redact runs");
        assert!(session.editor.begin_detection());
        session.id
    };
    let id = start(&mut s);
    detected(&mut s, id, Err(DetectionError::Cancelled), &mut Tx::default());
    assert_eq!(status(&s), None);
    assert!(!s.redact.session.as_ref().is_some_and(|x| x.editor.is_detecting()));

    let id = start(&mut s);
    detected(&mut s, id, Err(DetectionError::Failed("Vision".into())), &mut Tx::default());
    assert_eq!(status(&s), Some(RedactionStatus::DetectionFailed));

    // A result for another session is dropped.
    detected(&mut s, id + 1, Ok(PrivacyReport { proposals: Vec::new(), text: None, duration: Default::default() }), &mut Tx::default());
    assert_eq!(status(&s), Some(RedactionStatus::DetectionFailed));
}

#[test]
fn find_sensitive_information_on_the_demo_page() {
    let Some(image) = super::scenes::demo_image() else { return };
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    editor::open_image(&mut s, image, &mut tx);
    modes::select(&mut s, ModeId::REDACT, modes::Start::default(), &mut tx);
    find_sensitive_information(&mut s, &mut tx);
    let session = s.redact.session.as_ref().expect("Redact runs");
    let groups = session.editor.finding_groups();
    let kinds: Vec<RedactionKind> = groups.iter().map(|g| g.kind).collect();
    for kind in [RedactionKind::Email, RedactionKind::PaymentCard, RedactionKind::Iban, RedactionKind::AccessToken, RedactionKind::IpAddress] {
        assert!(kinds.contains(&kind), "{kind:?} not in {kinds:?}");
    }
    assert_eq!(groups.iter().find(|g| g.kind == RedactionKind::Email).map_or(0, |g| g.findings.len()), 2);
    // Everything found is hidden; secrets with a solid fill.
    assert_eq!(session.editor.regions().len(), session.editor.findings().len());
    let card = session.editor.findings().iter().find(|f| f.kind == RedactionKind::PaymentCard).expect("the card");
    assert_eq!(session.editor.region(card.id).map(|r| r.style), Some(RedactionStyle::Solid));
    assert!(matches!(session.editor.status(), Some(RedactionStatus::Found(_))));
}

#[test]
fn texts() {
    let found = "Found ^[%lld item](inflect: true). Review the image to make sure nothing was missed.";
    assert_eq!(super::inflect(found, 1), "Found 1 item. Review the image to make sure nothing was missed.");
    assert_eq!(super::inflect(found, 3), "Found 3 items. Review the image to make sure nothing was missed.");
    assert_eq!(super::status_message(RedactionStatus::NothingFound), "Nothing sensitive found. Review the image to make sure.");
    assert_eq!(inspector::title_text(Title::Area(2)), "Area 2");
    assert_eq!(inspector::title_text(Title::Item { kind: RedactionKind::Email, number: None }), "Email address");
    assert_eq!(inspector::title_text(Title::Item { kind: RedactionKind::Email, number: Some(2) }), "Email address 2");
}
