//! The privacy check on generated images: text drawn with Core Text, kept in memory, read back
//! with Vision (`PrivacyChecks.swift`). Nothing is written to the preferences.

use clicke_core::privacy::{MemoryPrivacyStore, ProPrivacySettings};
use clicke_core::redact::RedactionKind;

use super::*;

fn render(size: (usize, usize), runs: &[(&str, f64, f64, f64)]) -> Bitmap { crate::text_image::render(size, runs).expect("bitmap") }

/// Detectors hiding a fixed identity, reading a store in memory.
fn detectors(store: Arc<MemoryPrivacyStore>) -> PrivacyDetectors {
    PrivacyDetectors::with_identity(
        store,
        Arc::new(|settings: &ProPrivacySettings| IdentityTerms {
            full_name: Some("Jean Dupont".into()),
            account_name: Some("jdupont".into()),
            computer_name: Some("Jean’s MacBook Pro".into()),
            local_host_name: Some("Jeans-MacBook-Pro".into()),
            extra_terms: settings.identity_terms.clone(),
        }),
    )
}

/// The result, or `None` (with a note) on a test host without text recognition.
fn available<T>(result: Result<T, DetectionError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(DetectionError::Failed(reason)) => {
            eprintln!("Vision unavailable: {reason}");
            None
        }
        Err(error) => panic!("scan failed: {error}"),
    }
}

#[test]
fn the_detectors_are_in_merge_priority_order() {
    let detectors = detectors(MemoryPrivacyStore::new());
    let ids: Vec<&str> = detectors.all().iter().map(|d| d.id()).collect();
    assert_eq!(
        ids,
        ["core.text", "pro.lenientPatterns", "pro.dataDetection", "pro.identity", "pro.customRules", "pro.personNames", "pro.faces", "pro.codes"]
    );
    assert_eq!(detectors.unlocked(|_| false).len(), 1);
    assert_eq!(detectors.unlocked(|feature| feature == SMART_REDACTION).len(), 8);
    let images_only: Vec<&str> = detectors.all().iter().filter(|d| !d.uses_text()).map(|d| d.id()).collect();
    assert_eq!(images_only, ["pro.faces", "pro.codes"]);
}

#[test]
fn a_full_check_finds_keys_emails_and_identity() {
    let bitmap = render(
        (1100, 260),
        &[
            ("Contact anne.martin@example.org for access", 20.0, 20.0, 28.0),
            ("export API_TOKEN=ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6", 20.0, 90.0, 28.0),
            ("cd /Users/jdupont/Projects/app", 20.0, 160.0, 28.0),
        ],
    );
    let detectors = detectors(MemoryPrivacyStore::new());
    let Some(report) = available(detectors.scan(&bitmap, |_| true, None, SensitiveContentScanOptions::FULL, &Cancel::never())) else { return };
    let kinds: Vec<RedactionKind> = report.proposals.iter().map(|p| p.kind).collect();
    assert!(kinds.contains(&RedactionKind::Email), "{kinds:?}");
    assert!(kinds.contains(&RedactionKind::AccessToken), "{kinds:?}");
    assert!(kinds.contains(&RedactionKind::Identity), "{kinds:?}");
    assert!(report.secret_count() >= 1);
    assert!(report.text.as_ref().is_some_and(|t| !t.lines.is_empty()));

    // Locked: only the free detector runs.
    let Some(free) = available(detectors.scan(&bitmap, |_| false, None, SensitiveContentScanOptions::FULL, &Cancel::never())) else { return };
    assert!(!free.proposals.iter().any(|p| p.kind == RedactionKind::Identity));
    assert!(free.proposals.iter().any(|p| p.kind == RedactionKind::Email));
}

#[test]
fn data_detection_finds_addresses_and_phones() {
    let bitmap = render(
        (900, 330),
        &[
            ("Livraison :", 20.0, 20.0, 28.0),
            ("12 rue de Rivoli", 20.0, 80.0, 28.0),
            ("75001 Paris", 20.0, 140.0, 28.0),
            ("Mobile 06 12 34 56 78", 20.0, 220.0, 28.0),
        ],
    );
    let detectors = detectors(MemoryPrivacyStore::new());
    let Some(image) = VisionImage::new(&bitmap) else { panic!("image") };
    let only: [&dyn SensitiveContentDetecting<VisionImage>; 1] = [&detectors.data_detection];
    let Some(scan) = available(SensitiveContentScanner::scan(&image, &only, None, SensitiveContentScanOptions::FULL, &Cancel::never())) else { return };
    assert!(scan.proposals.iter().any(|p| p.kind == RedactionKind::PostalAddress), "{} proposals", scan.proposals.len());
    assert!(scan.proposals.iter().any(|p| p.kind == RedactionKind::PhoneNumber), "{} proposals", scan.proposals.len());
    assert!(!scan.proposals.iter().any(|p| p.rect.max_y() < 60.0), "the label line isn’t hidden");
}

#[test]
fn no_faces_in_text() {
    let bitmap = render((700, 160), &[("Sarah Martin 10:42", 20.0, 20.0, 28.0), ("Sure, see you tomorrow", 20.0, 90.0, 28.0)]);
    let detectors = detectors(MemoryPrivacyStore::new());
    let Some(image) = VisionImage::new(&bitmap) else { panic!("image") };
    let Some(faces) = available(detectors.faces.detect(&image, None, &Cancel::never())) else { return };
    assert!(faces.is_empty());
}

#[test]
fn image_detectors_respect_their_switches() {
    let store = MemoryPrivacyStore::new();
    store.set_settings(ProPrivacySettings { detects_faces: false, detects_codes: false, ..ProPrivacySettings::default() });
    let detectors = detectors(store);
    let bitmap = render((200, 60), &[("x", 10.0, 10.0, 20.0)]);
    let Some(image) = VisionImage::new(&bitmap) else { panic!("image") };
    assert!(detectors.faces.detect(&image, None, &Cancel::never()).unwrap().is_empty());
    assert!(detectors.codes.detect(&image, None, &Cancel::never()).unwrap().is_empty());
}

#[test]
fn a_cancelled_check_fails_as_cancelled() {
    let bitmap = render((400, 80), &[("anne@example.org", 20.0, 20.0, 28.0)]);
    let cancel = Cancel::new();
    cancel.cancel();
    let result = detectors(MemoryPrivacyStore::new()).scan(&bitmap, |_| true, None, SensitiveContentScanOptions::QUICK, &cancel);
    assert!(matches!(result, Err(DetectionError::Cancelled)));
}

#[test]
fn this_macs_identity_is_read_locally() {
    let settings = ProPrivacySettings { identity_terms: vec!["@me".into()], ..ProPrivacySettings::default() };
    let identity = current_identity(&settings);
    assert!(identity.account_name.is_some_and(|name| !name.is_empty()));
    assert_eq!(identity.extra_terms, ["@me"]);
}
