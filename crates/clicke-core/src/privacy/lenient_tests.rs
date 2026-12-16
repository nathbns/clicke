use super::*;
use crate::redact::test_support::{contains, document, line, line_with, rect_at, LineSpec};

fn detect(document: &TextDocument) -> Vec<RedactionProposal> { LenientPatternDetector::proposals(document, &Cancel::never()).unwrap() }

fn values(proposals: &[RedactionProposal]) -> Vec<&str> { proposals.iter().filter_map(|p| p.matched_text.as_deref()).collect() }

fn chars(text: &str) -> Vec<char> { text.chars().collect() }

#[test]
fn keys_with_look_alikes_are_found() {
    let proposals = detect(&document(&["export KEY=sk-proj-Q7f2LmZ9×K4vB8nR3tY6wE1u", "token ghp_A1b2C3d4E5f6G7h8|9j0K1|2M3n4O5p6Q7r8"]));
    assert_eq!(proposals.len(), 2);
    assert!(proposals.iter().all(|p| p.kind == RedactionKind::AccessToken && p.needs_solid_fill()));
    assert!(values(&proposals).contains(&"ghp_A1b2C3d4E5f6G7h8|9j0K1|2M3n4O5p6Q7r8"));
    assert!(proposals.iter().all(|p| p.detector_id == LenientPatternDetector::IDENTIFIER));
}

#[test]
fn environment_assignments_hide_their_value() {
    let proposals = detect(&document(&["AWS_ACCESS_KEY_ID=wJalrXUtnFEMI", "export DB_PASSWORD: hunter2hunter", "KEYBOARD=apple"]));
    let values = values(&proposals);
    assert!(values.contains(&"wJalrXUtnFEMI"));
    assert!(values.contains(&"hunter2hunter"));
    assert!(!values.contains(&"apple"));
}

#[test]
fn assignments_with_look_alike_names() {
    // Cyrillic "С", "Е" in the name.
    let text = "AWS_AССЕSS_KЕY_ID=wJalrXUtnFEMI";
    let ranges = assignment_values(text);
    assert_eq!(ranges.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(), ["wJalrXUtnFEMI"]);
    assert!(assignment_values("MY_KEY=short").is_empty());
    assert!(assignment_values("XMY_KEY=").is_empty());
    // Glued to a word on the left: not a name.
    assert!(assignment_values("abc_TOKEN=abcdefgh").is_empty());
}

#[test]
fn values_split_by_a_space_are_extended() {
    let email = chars("Reply to a martin@mail.example.fr");
    assert_eq!(LenientPatternDetector::extended(&(11..33), SensitiveTextKind::Email, &email), 9..33);
    // A word before an address is not a split-off part of it.
    let prose = chars("Write to martin@mail.example.fr");
    assert_eq!(LenientPatternDetector::extended(&(9..31), SensitiveTextKind::Email, &prose), 9..31);
    let key = chars("key sk-proj-abcdefghijklmnopqrstu 4v8Q now");
    assert_eq!(LenientPatternDetector::extended(&(4..33), SensitiveTextKind::AccessToken, &key), 4..38);
}

#[test]
fn misread_addresses_are_found() {
    let proposals = detect(&document(&["Reply to a.martin@mail,example.fr", "Reply to support+billingdacme-corp.io", "Visit example.com today", "Mail©example.org"]));
    let values = values(&proposals);
    assert!(values.contains(&"a.martin@mail,example.fr"));
    assert!(values.contains(&"support+billingdacme-corp.io"));
    assert!(!values.contains(&"example.com"), "a link is not an address");
    assert!(proposals.iter().all(|p| p.kind == RedactionKind::Email));
}

#[test]
fn cued_addresses_need_a_cue_and_no_link() {
    let found = |text: &str| cued_addresses(text).into_iter().map(|r| text[r].to_owned()).collect::<Vec<_>>();
    assert_eq!(found("Écrire à jean.dupontexample.fr"), ["jean.dupontexample.fr"]);
    assert_eq!(found("TO: billing.acme.io"), ["billing.acme.io"]);
    assert!(found("Contact example.com/help").is_empty());
    assert!(found("Visit example.com").is_empty());
    assert!(found("Remail example.com").is_empty());
    assert!(found("Mail anne@example.org").is_empty());
}

#[test]
fn values_split_across_observations_of_a_row_are_found() {
    // Recognition cut the row in three and invented bullets at the cuts.
    let first = line("Virement vers FR76 3000 6000 0112 3456", 20.0);
    let second = line_with("• 7890 189", LineSpec { x: first.rect.max_x() + 12.0, y: 20.0, ..LineSpec::default() });
    let third = line_with("•(see above)", LineSpec { x: second.rect.max_x() + 12.0, y: 20.0, ..LineSpec::default() });
    let spaced = line("Écrire à a.martin@mail. example.fr", 60.0);
    let doc = TextDocument { image_size: (2000.0, 100.0), lines: vec![first, second.clone(), third.clone(), spaced] };
    let proposals = detect(&doc);
    let iban: Vec<&RedactionProposal> = proposals.iter().filter(|p| p.kind == RedactionKind::Iban).collect();
    assert_eq!(iban.len(), 2);
    assert!(iban.iter().all(|p| p.matched_text.as_deref() == Some("FR76 3000 6000 0112 3456 7890 189")));
    // "7890 189" (after the invented "• ") is hidden.
    assert!(iban.iter().any(|p| contains(&p.rect, &rect_at(2..10, 20.0, second.rect.min_x()))));
    assert!(!proposals.iter().any(|p| p.rect.intersects(&third.rect.inset(15.0, 1.0))));
    assert!(proposals.iter().any(|p| p.kind == RedactionKind::Email && p.matched_text.as_deref() == Some("a.martin@mail. example.fr")));
}

#[test]
fn row_joins_skip_invented_bullets_and_far_lines() {
    let first = line("abc", 20.0);
    let second = line_with("• def", LineSpec { x: first.rect.max_x() + 12.0, y: 20.0, ..LineSpec::default() });
    let far = line_with("ghi", LineSpec { x: second.rect.max_x() + 200.0, y: 20.0, ..LineSpec::default() });
    let below = line("jkl", 60.0);
    let doc = TextDocument { image_size: (2000.0, 100.0), lines: vec![far, below, second, first] };
    let joins = LenientPatternDetector::row_joins(&doc);
    assert_eq!(joins.len(), 1);
    assert_eq!(joins[0].string, "abc def");
    assert_eq!(joins[0].line_offsets(&(2..7)), [(3, 2..3), (2, 2..5)]);
}

#[test]
fn misread_characters_in_context_are_put_right() {
    let proposals = detect(&document(&[
        "ssh admin@1o.0.12.7",
        "ssh admin@10.0.12./",
        "IBAN _FR76 3000 6000 0112 3456 7890 189",
        "Reply to a.martin@mail, example.fr",
    ]));
    let values = values(&proposals);
    assert!(values.contains(&"1o.0.12.7"));
    assert!(values.contains(&"10.0.12./"));
    assert!(values.contains(&"FR76 3000 6000 0112 3456 7890 189"));
    assert!(values.contains(&"a.martin@mail, example.fr"));
    // Paths and versions are left alone.
    assert!(detect(&document(&["cd ./build/ios/1.2.3/", "Version 26.1 (25B78)"])).is_empty());
}

#[test]
fn variants_change_characters_one_for_one() {
    assert!(LenientPatternDetector::variants("plain text").is_empty());
    assert_eq!(LenientPatternDetector::variants("a|b"), ["alb", "a1b"]);
    for variant in LenientPatternDetector::variants("ssh admin@1o.0.12.7 × Mail©x") {
        assert_eq!(variant.chars().count(), "ssh admin@1o.0.12.7 × Mail©x".chars().count());
    }
}

#[test]
fn plain_matches_are_left_to_the_free_detector() {
    assert!(detect(&document(&["mail anne@example.org"])).is_empty());
}

#[test]
fn cancellation_stops_the_detector() {
    let cancel = Cancel::new();
    cancel.cancel();
    assert!(LenientPatternDetector::proposals(&document(&["AWS_ACCESS_KEY_ID=wJalrXUtnFEMI"]), &cancel).is_err());
}
