use super::*;
use crate::redact::test_support::{LineSpec, contains, line, line_with, rect_of};

fn range_of(text: &str, part: &str) -> Range<usize> {
    let start = text.find(part).unwrap();
    start..start + part.len()
}

#[test]
fn word_spans_pair_words_with_their_offsets() {
    let line = line("Contact jean@example.com now", 0.0);
    let spans: Vec<Range<usize>> = RecognizedTextGeometry::word_spans(&line).into_iter().map(|s| s.offsets).collect();
    assert_eq!(spans, [0..7, 8..24, 25..28]);
}

#[test]
fn words_without_a_box_are_skipped() {
    let mut line = line("one two three", 0.0);
    line.words.remove(1);
    let spans: Vec<Range<usize>> = RecognizedTextGeometry::word_spans(&line).into_iter().map(|s| s.offsets).collect();
    assert_eq!(spans, [0..3, 8..13]);
}

#[test]
fn whole_words_use_their_boxes() {
    let line = line("Contact jean@example.com now", 0.0);
    let rect = RecognizedTextGeometry::rect(&range_of(line.text(), "jean@example.com"), 0, &line);
    assert_eq!(rect, rect_of(8..24, 0.0));
}

#[test]
fn partial_words_are_sliced_and_widened() {
    let line = line("KEY=sk-abcdefghijklmnop", 0.0);
    let rect = RecognizedTextGeometry::rect(&range_of(line.text(), "sk-abcdefghijklmnop"), 0, &line);
    let exact = rect_of(4..23, 0.0);
    // Covers the value, plus at most one character before it.
    assert!(contains(&rect, &exact));
    assert!(rect.min_x() >= exact.min_x() - 10.01);
}

#[test]
fn other_readings_align_with_the_top_reading() {
    // The second reading fixes one character in the middle of the email.
    let line = line_with("Mail: jean@exarnple.com", LineSpec { alternatives: &["Mail: jean@example.com"], ..LineSpec::default() });
    let alternative = line.candidates[1].string.clone();
    let rect = RecognizedTextGeometry::rect(&range_of(&alternative, "jean@example.com"), 1, &line);
    assert!(contains(&rect, &rect_of(6..23, 0.0).inset(1.0, 1.0)));
}

#[test]
fn lines_without_word_boxes_fall_back_to_proportions() {
    let line = line_with("Token: abcdefgh", LineSpec { word_boxes: false, ..LineSpec::default() });
    let rect = RecognizedTextGeometry::rect(&range_of(line.text(), "abcdefgh"), 0, &line);
    assert!(contains(&rect, &rect_of(7..15, 0.0).inset(1.0, 1.0)));
}

#[test]
fn offsets_count_characters_not_bytes() {
    let line = line("Écrire à a.martin@mail.fr", 0.0);
    let rect = RecognizedTextGeometry::rect(&range_of(line.text(), "a.martin@mail.fr"), 0, &line);
    assert_eq!(rect, rect_of(9..25, 0.0));
}

#[test]
fn alignment_maps_prefix_suffix_and_middle() {
    let alignment = RecognizedTextGeometry::align("abcXYZdef", "abcQdef");
    assert_eq!(alignment, Alignment { source_length: 9, target_length: 7, prefix: 3, suffix: 3 });
    assert_eq!(alignment.map(2), 2);
    assert_eq!(alignment.map(7), 5);
    assert_eq!(alignment.map(4), 3);
    assert!(alignment.is_exact(&(0..3)) && alignment.is_exact(&(6..9)) && !alignment.is_exact(&(4..9)));
    assert_eq!(alignment.map_range(&std::ops::Range { start: 5, end: 4 }), 4..4);
}

#[test]
fn empty_lines_and_ranges_give_the_line() {
    let line = line("hello", 0.0);
    assert_eq!(RecognizedTextGeometry::rect(&(2..2), 0, &line), line.rect);
    let empty = TextLine { candidates: Vec::new(), rect: Rect::new(1.0, 2.0, 3.0, 4.0), words: Vec::new() };
    assert_eq!(RecognizedTextGeometry::rect(&(0..1), 3, &empty), empty.rect);
}
