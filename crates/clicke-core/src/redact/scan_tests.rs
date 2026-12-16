use super::*;
use crate::redact::test_support::{FakeRecognizer, LineSpec, document, line, line_with};

fn proposal(kind: RedactionKind, rect: Rect, text: Option<&str>, secret: bool) -> RedactionProposal {
    RedactionProposal { matched_text: text.map(str::to_owned), ..RedactionProposal::new(kind, rect).with_secret(secret) }
}

/// A detector returning fixed proposals (or failing).
struct FixedDetector {
    id: &'static str,
    feature: Option<&'static str>,
    uses_text: bool,
    proposals: Vec<RedactionProposal>,
    fails: bool,
}

impl Default for FixedDetector {
    fn default() -> Self { FixedDetector { id: "test.fixed", feature: None, uses_text: true, proposals: Vec::new(), fails: false } }
}

impl<I> SensitiveContentDetecting<I> for FixedDetector {
    fn id(&self) -> &str { self.id }
    fn required_feature(&self) -> Option<&str> { self.feature }
    fn uses_text(&self) -> bool { self.uses_text }
    fn detect(&self, _: &I, _: Option<&TextDocument>, _: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if self.fails { Err(DetectionError::Failed("test".into())) } else { Ok(self.proposals.clone()) }
    }
}

#[test]
fn same_kind_overlaps_are_combined() {
    let merged = SensitiveContentScanner::merged(vec![
        proposal(RedactionKind::PhoneNumber, Rect::new(0.0, 0.0, 100.0, 20.0), Some("06 12 34 56 78"), false),
        proposal(RedactionKind::PhoneNumber, Rect::new(10.0, 0.0, 100.0, 20.0), Some("0612345678"), false),
    ]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].rect, Rect::new(0.0, 0.0, 110.0, 20.0));
    assert_eq!(merged[0].readings(), ["06 12 34 56 78", "0612345678"]);
}

#[test]
fn areas_inside_others_are_absorbed_keeping_the_strictest_fill() {
    let merged = SensitiveContentScanner::merged(vec![
        proposal(RedactionKind::Identity, Rect::new(10.0, 2.0, 30.0, 16.0), Some("nath"), false),
        proposal(RedactionKind::Email, Rect::new(0.0, 0.0, 200.0, 20.0), Some("nath@example.com"), false),
        proposal(RedactionKind::Barcode, Rect::new(300.0, 0.0, 80.0, 80.0), None, true),
        proposal(RedactionKind::Other, Rect::new(310.0, 10.0, 20.0, 20.0), None, false),
    ]);
    assert_eq!(merged.len(), 2);
    assert!(merged.iter().any(|p| p.kind == RedactionKind::Email && p.readings() == ["nath@example.com", "nath"]));
    assert!(merged.iter().any(|p| p.kind == RedactionKind::Barcode && p.needs_solid_fill()));
}

#[test]
fn a_secret_absorbed_by_a_plain_kind_keeps_a_solid_fill() {
    let merged = SensitiveContentScanner::merged(vec![
        proposal(RedactionKind::Email, Rect::new(0.0, 0.0, 200.0, 20.0), None, false),
        proposal(RedactionKind::AccessToken, Rect::new(10.0, 2.0, 30.0, 16.0), None, false),
    ]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].kind, RedactionKind::Email);
    assert!(merged[0].is_secret && merged[0].needs_solid_fill());
}

#[test]
fn distinct_areas_stay_separate_in_reading_order() {
    let merged = SensitiveContentScanner::merged(vec![
        proposal(RedactionKind::Email, Rect::new(0.0, 100.0, 50.0, 20.0), None, false),
        proposal(RedactionKind::Email, Rect::new(0.0, 0.0, 50.0, 20.0), None, false),
    ]);
    let tops: Vec<f64> = merged.iter().map(|p| p.rect.min_y()).collect();
    assert_eq!(tops, [0.0, 100.0]);
}

#[test]
fn image_only_detectors_run_without_text() {
    let recognizer = FakeRecognizer::new((100.0, 100.0), Vec::new());
    let face = RedactionProposal::new(RedactionKind::Face, Rect::new(0.0, 0.0, 10.0, 10.0));
    let detector = FixedDetector { uses_text: false, proposals: vec![face.clone()], ..FixedDetector::default() };
    let scan = SensitiveContentScanner::scan(&recognizer, &[&detector], None, SensitiveContentScanOptions::FULL, &Cancel::never()).unwrap();
    assert_eq!(scan.proposals, [face]);
    assert!(scan.text.is_none());
    assert!(recognizer.calls.lock().unwrap().is_empty());
}

#[test]
fn a_failing_detector_fails_the_scan() {
    let recognizer = FakeRecognizer::new((2000.0, 100.0), document(&["hello"]).lines);
    let core = CoreSensitiveTextDetector { uses_own_recognition: false };
    let failing = FixedDetector { fails: true, ..FixedDetector::default() };
    let result = SensitiveContentScanner::scan(&recognizer, &[&core, &failing], None, SensitiveContentScanOptions::FULL, &Cancel::never());
    assert_eq!(result, Err(DetectionError::Failed("test".into())));
}

#[test]
fn locked_detectors_are_skipped_and_reported() {
    let core = CoreSensitiveTextDetector::default();
    let locked = FixedDetector { id: "test.locked", feature: Some("test.feature"), ..FixedDetector::default() };
    let all: [&dyn SensitiveContentDetecting<FakeRecognizer>; 2] = [&core, &locked];
    let ids: Vec<&str> = SensitiveContentScanner::unlocked(&all, |_| false).iter().map(|d| d.id()).collect();
    assert_eq!(ids, [CoreSensitiveTextDetector::IDENTIFIER]);
    assert_eq!(SensitiveContentScanner::locked_feature(&all, |_| false), Some("test.feature"));
    assert_eq!(SensitiveContentScanner::unlocked(&all, |f| f == "test.feature").len(), 2);
    assert_eq!(SensitiveContentScanner::locked_feature(&all, |f| f == "test.feature"), None);
}

#[test]
fn quick_scans_read_large_images_in_tiles_only_for_small_text() {
    let core = CoreSensitiveTextDetector { uses_own_recognition: false };
    let detectors: [&dyn SensitiveContentDetecting<FakeRecognizer>; 1] = [&core];
    let size = (2400.0, 200.0);
    let tiles = |recognizer: &FakeRecognizer| -> Vec<bool> { recognizer.calls.lock().unwrap().iter().map(|(_, o)| o.tiles_large_images).collect() };

    let readable = FakeRecognizer::new(size, vec![line("Readable text", 20.0)]);
    SensitiveContentScanner::scan(&readable, &detectors, None, SensitiveContentScanOptions::QUICK, &Cancel::never()).unwrap();
    assert_eq!(tiles(&readable), [false]);

    let tiny = vec![line_with("Tiny text", LineSpec { y: 20.0, height: 9.0, ..LineSpec::default() })];
    let quick = FakeRecognizer::new(size, tiny.clone());
    SensitiveContentScanner::scan(&quick, &detectors, None, SensitiveContentScanOptions::QUICK, &Cancel::never()).unwrap();
    assert_eq!(tiles(&quick), [false, true]);

    let full = FakeRecognizer::new(size, tiny);
    SensitiveContentScanner::scan(&full, &detectors, None, SensitiveContentScanOptions::FULL, &Cancel::never()).unwrap();
    assert_eq!(tiles(&full), [true]);
    assert_eq!(full.calls.lock().unwrap()[0].1.profile, crate::text::RecognitionProfile::Detection);
}

#[test]
fn the_core_detector_uses_given_text() {
    let recognizer = FakeRecognizer::new((100.0, 100.0), Vec::new());
    let proposals = CoreSensitiveTextDetector::default().detect(&recognizer, Some(&document(&["mail: anne@example.org"])), &Cancel::never()).unwrap();
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0].kind, RedactionKind::Email);
    assert_eq!(proposals[0].matched_text.as_deref(), Some("anne@example.org"));
    assert_eq!(proposals[0].detector_id, CoreSensitiveTextDetector::IDENTIFIER);
    assert!(recognizer.calls.lock().unwrap().is_empty());
}

#[test]
fn own_recognition_is_shared_with_the_other_detectors() {
    let recognizer = FakeRecognizer::new((800.0, 100.0), vec![line("Contact jean@example.com now", 20.0)]);
    let core = CoreSensitiveTextDetector::default();
    let other = FixedDetector::default();
    let scan = SensitiveContentScanner::scan(&recognizer, &[&core, &other], None, SensitiveContentScanOptions::FULL, &Cancel::never()).unwrap();
    // Read once, the Clické 2.0 way (one area, no tiles inside it).
    let calls = recognizer.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].1.tiles_large_images);
    assert_eq!(scan.proposals.len(), 1);
    assert_eq!(scan.text.map(|t| t.lines.len()), Some(1));
}

#[test]
fn known_text_isnt_read_again() {
    let recognizer = FakeRecognizer::new((800.0, 100.0), Vec::new());
    let other = FixedDetector::default();
    let known = document(&["hello"]);
    let scan =
        SensitiveContentScanner::scan(&recognizer, &[&other], Some(known.clone()), SensitiveContentScanOptions::FULL, &Cancel::never()).unwrap();
    assert_eq!(scan.text, Some(known));
    assert!(recognizer.calls.lock().unwrap().is_empty());
}
