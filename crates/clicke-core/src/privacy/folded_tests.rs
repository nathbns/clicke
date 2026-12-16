use super::*;
use crate::redact::test_support::{contains, document, rect_of};

fn folded(text: &str) -> String { FoldedText::new(text, Whitespace::Collapse).string() }

#[test]
fn folds_case_accents_width_and_look_alikes() {
    assert_eq!(folded("Ãcmé"), "acme");
    assert_eq!(folded("ＡＣＭＥ"), "acme");
    // Cyrillic "а" and "е".
    assert_eq!(folded("Аcmе"), "acme");
    assert_eq!(folded("  Jean   Dupont "), "jean dupont");
    assert_eq!(FoldedText::new("sk-ab c 12", Whitespace::Remove).string(), "sk-abc12");
}

#[test]
fn folding_follows_foundation() {
    // Measured with Swift's `folding(options:)` (then look-alikes, then lowercased).
    assert_eq!(folded("Straße"), "strasse");
    assert_eq!(folded("Øse"), "ose");
    assert_eq!(folded("ﬁle"), "file");
    assert_eq!(folded("①"), "1");
    assert_eq!(folded("𝐀b"), "ab");
    assert_eq!(folded("İstanbul"), "istanbul");
    assert_eq!(folded("Ce\u{301}line"), "celine");
    assert_eq!(folded("Łódź"), "łodz");
}

#[test]
fn whole_word_search_maps_back_to_the_original() {
    let text = FoldedText::new("Acmé Corp, ACME-2 and acmeville", Whitespace::Collapse);
    let ranges = text.ranges(&FoldedText::new("acme", Whitespace::Collapse), true);
    let found: Vec<&str> = ranges.into_iter().map(|r| &text.original[r]).collect();
    assert_eq!(found, ["Acmé", "ACME"]);
}

#[test]
fn a_combining_accent_stays_with_its_letter() {
    let text = FoldedText::new("Acme\u{301} Corp", Whitespace::Collapse);
    let ranges = text.ranges(&FoldedText::new("acme", Whitespace::Collapse), true);
    assert_eq!(ranges.into_iter().map(|r| &text.original[r]).collect::<Vec<_>>(), ["Acme\u{301}"]);
}

#[test]
fn reading_errors_are_ignored_when_asked() {
    let folded = |text: &str| FoldedText::with_reading_errors(text, Whitespace::Remove, true).string();
    assert_eq!(folded("Ann. Lee"), folded("Ann Lee"));
    assert_eq!(folded("c0rn 1i5t"), folded("corn list"));
    assert_eq!(folded("ZEUS-42"), "zeus42");
    let text = FoldedText::with_reading_errors("Contact: Anrn Lee today", Whitespace::Remove, true);
    let found = text.offsets(&FoldedText::with_reading_errors("Anm Lee", Whitespace::Remove, true), true);
    let originals: Vec<&str> = found.iter().map(|r| &text.original[text.original_range(r)]).collect();
    assert_eq!(originals, ["Anrn Lee"]);
}

#[test]
fn approximate_search_finds_other_readings() {
    let text = FoldedText::new("Contact jean.dupont@exarnple.com today", Whitespace::Remove);
    let term = FoldedText::new("jean.dupont@example.com", Whitespace::Remove);
    let found = text.approximate_offsets(&term, 2, |_| true);
    assert_eq!(found.len(), 1);
    assert_eq!(&text.original[text.original_range(&found[0])], "jean.dupont@exarnple.com");
    assert!(text.approximate_offsets(&FoldedText::new("completely-different-value", Whitespace::Remove), 2, |_| true).is_empty());
    assert!(text.approximate_offsets(&term, 2, |_| false).is_empty());
}

#[test]
fn joined_lines_map_matches_back_to_each_line() {
    let doc = document(&["Livraison :", "12 rue de Rivoli", "75001 Paris"]);
    let joined = JoinedLines::new(&doc);
    assert_eq!(joined.string, "Livraison :\n12 rue de Rivoli\n75001 Paris");
    let start = joined.string.find("12 rue").unwrap();
    let areas = joined.areas(&(start..joined.string.len()), &doc);
    assert_eq!(areas.len(), 2);
    assert_eq!(areas[0].1, "12 rue de Rivoli");
    assert_eq!(areas[1].1, "75001 Paris");
    assert!(contains(&areas[0].0, &rect_of(0..16, 50.0)));
    assert_eq!(areas[1].0.mid_y(), 90.0);
}

#[test]
fn line_matches_find_whole_words_in_every_reading() {
    let doc = document(&["Contract with ACME and Globex", "Acmeville is not a client"]);
    let terms = [FoldedText::new("Acmé", Whitespace::Collapse), FoldedText::new("globex", Whitespace::Collapse), FoldedText::new("", Whitespace::Collapse)];
    let proposals = LineMatch::proposals(&terms, &doc, RedactionKind::CustomRule, "test", |_, _| true);
    let texts: Vec<&str> = proposals.iter().filter_map(|p| p.matched_text.as_deref()).collect();
    assert_eq!(texts, ["ACME", "Globex"]);
    assert!(proposals.iter().all(|p| p.detector_id == "test" && p.kind == RedactionKind::CustomRule));
    assert!(LineMatch::proposals(&terms, &doc, RedactionKind::CustomRule, "test", |_, _| false).is_empty());
}
