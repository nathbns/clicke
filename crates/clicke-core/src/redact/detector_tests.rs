use super::*;
use crate::redact::test_support::{FakeRecognizer, LineSpec, document, line, line_with, rect_of};

fn key_line(text: &str, x: f64, y: f64) -> KeyLine { KeyLine { candidates: vec![text.to_owned()], rect: Rect::new(x, y, 400.0, 20.0) } }

fn text_match(kind: SensitiveTextKind, rect: Rect, text: &str) -> SensitiveTextMatch {
    SensitiveTextMatch { kind, rect, texts: vec![text.to_owned()] }
}

#[test]
fn matches_in_given_text_know_what_they_matched() {
    let matches = SensitiveTextDetector::matches(&document(&["mail: anne@example.org"]));
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].kind, SensitiveTextKind::Email);
    assert_eq!(matches[0].texts, ["anne@example.org"]);
    // The word's box, padded by max(3, 20 × 0.2) = 4 px.
    assert_eq!(matches[0].rect, rect_of(6..22, 20.0).inset(-4.0, -4.0));
}

#[test]
fn every_reading_is_checked_and_merged() {
    let line = line_with("Mail: jean@exarnple.corn", LineSpec { y: 20.0, alternatives: &["Mail: jean@example.com"], ..LineSpec::default() });
    let document = TextDocument { image_size: (1000.0, 100.0), lines: vec![line] };
    let matches = SensitiveTextDetector::matches(&document);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].texts, ["jean@exarnple.corn", "jean@example.com"]);
}

#[test]
fn private_key_blocks_run_from_header_to_footer() {
    let lines = [
        key_line("-----BEGIN RSA PRIVATE KEY-----", 10.0, 0.0),
        key_line("MIIEpAIBAAKCAQEA3Tz2mr7SZiAMfQyuvBjM9Oi", 10.0, 24.0),
        // A line beside the block (another column) is skipped.
        key_line("Notes", 900.0, 30.0),
        key_line("Proc-Type: 4,ENCRYPTED", 10.0, 48.0),
        key_line("-----END RSA PRIVATE KEY-----", 10.0, 72.0),
        key_line("after the block", 10.0, 96.0),
    ];
    let blocks = SensitiveTextDetector::private_key_blocks(&lines);
    assert_eq!(blocks, [(Rect::new(10.0, 0.0, 400.0, 92.0), 20.0)]);
}

#[test]
fn cut_off_blocks_extend_over_key_data() {
    // No header visible: the footer extends upwards over the key lines.
    let lines = [
        // Prose (more than one character outside base64) isn't key data.
        key_line("Hi, see: the key below!", 10.0, 0.0),
        key_line("MIIEpAIBAAKCAQEA3Tz2mr7SZiAMfQyuvBjM9Oi", 10.0, 24.0),
        key_line("-----END PRIVATE KEY-----", 10.0, 48.0),
    ];
    assert_eq!(SensitiveTextDetector::private_key_blocks(&lines), [(Rect::new(10.0, 24.0, 400.0, 44.0), 20.0)]);
    // A gap of more than 2.5 lines ends the block.
    let far = [key_line("-----BEGIN PRIVATE KEY-----", 10.0, 0.0), key_line("MIIEpAIBAAKCAQEA3Tz2mr7SZiAMfQyuvBjM9Oi", 10.0, 80.0)];
    assert_eq!(SensitiveTextDetector::private_key_blocks(&far), [(Rect::new(10.0, 0.0, 400.0, 20.0), 20.0)]);
}

#[test]
fn key_blocks_become_access_token_matches() {
    let doc = document(&["-----BEGIN OPENSSH PRIVATE KEY-----", "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ", "-----END OPENSSH PRIVATE KEY-----"]);
    let matches = SensitiveTextDetector::matches(&doc);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].kind, SensitiveTextKind::AccessToken);
    assert!(matches[0].rect.min_y() <= 16.0 && matches[0].rect.max_y() >= 104.0);
}

#[test]
fn merging_unions_overlaps_and_secret_kinds_win() {
    let merged = SensitiveTextDetector::merged(vec![
        text_match(SensitiveTextKind::PhoneNumber, Rect::new(0.0, 0.0, 100.0, 20.0), "4111 1111"),
        text_match(SensitiveTextKind::PaymentCard, Rect::new(10.0, 0.0, 100.0, 20.0), "4111 1111 1111 1111"),
        text_match(SensitiveTextKind::Email, Rect::new(0.0, 100.0, 50.0, 20.0), "a@b.io"),
    ]);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].kind, SensitiveTextKind::PaymentCard);
    assert_eq!(merged[0].rect, Rect::new(0.0, 0.0, 110.0, 20.0));
    assert_eq!(merged[0].texts, ["4111 1111", "4111 1111 1111 1111"]);
    assert_eq!(merged[1].rect.min_y(), 100.0);
}

#[test]
fn padding_is_integral_and_clamped() {
    assert_eq!(SensitiveTextDetector::padded(Rect::new(10.5, 10.0, 20.0, 10.0), 10.0, (100.0, 100.0)), Some(Rect::new(7.0, 7.0, 27.0, 16.0)));
    assert_eq!(SensitiveTextDetector::padded(Rect::new(0.0, 0.0, 20.0, 40.0), 40.0, (100.0, 100.0)), Some(Rect::new(0.0, 0.0, 28.0, 48.0)));
    assert_eq!(SensitiveTextDetector::padded(Rect::new(200.0, 200.0, 10.0, 10.0), 10.0, (100.0, 100.0)), None);
}

#[test]
fn recognition_reads_tiles_like_clicke_2() {
    let lines = vec![line("Mail anne.martin@example.org", 40.0)];
    let recognizer = FakeRecognizer::new((2600.0, 1000.0), lines);
    let recognition = SensitiveTextDetector::recognize(&recognizer, Tiling::Always, true, &Cancel::never()).unwrap();
    let calls = recognizer.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), RecognitionTiling::areas((2600.0, 1000.0)).len());
    assert!(calls.iter().all(|(_, options)| !options.tiles_large_images && options.candidates_per_line == 3 && options.includes_word_boxes));
    // Found by every pass, merged into one.
    assert_eq!(recognition.matches.len(), 1);
    assert_eq!(recognition.document.unwrap().lines.len(), 1);
}

#[test]
fn quick_recognition_reads_tiles_only_for_small_text() {
    let readable = FakeRecognizer::new((2600.0, 1000.0), vec![line("Readable text", 40.0)]);
    SensitiveTextDetector::recognize(&readable, Tiling::WhenTextIsSmall, false, &Cancel::never()).unwrap();
    assert_eq!(readable.calls.lock().unwrap().len(), 1);
    let tiny = FakeRecognizer::new((2600.0, 1000.0), vec![line_with("Tiny text", LineSpec { y: 40.0, height: 9.0, ..LineSpec::default() })]);
    let recognition = SensitiveTextDetector::recognize(&tiny, Tiling::WhenTextIsSmall, false, &Cancel::never()).unwrap();
    assert!(tiny.calls.lock().unwrap().len() > 1);
    assert!(recognition.document.is_none());
}

#[test]
fn cancelled_recognition_stops() {
    let cancel = Cancel::new();
    cancel.cancel();
    let recognizer = FakeRecognizer::new((100.0, 100.0), Vec::new());
    assert_eq!(SensitiveTextDetector::recognize(&recognizer, Tiling::Always, true, &cancel), Err(RecognitionError::Cancelled));
}
