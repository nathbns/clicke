//! Folded text for the identity and custom-rule detectors, lines joined for detectors that need
//! context, and the image areas of matches in lines (`FoldedText.swift`).

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

use crate::redact::chars::{byte_offset, clusters, is_letter, is_number, trim_horizontal};
use crate::redact::{RecognizedTextGeometry, RedactionKind, RedactionProposal, SensitiveContentScanner, SensitiveTextDetector, SensitiveTextPatterns};
use crate::text::{Rect, TextDocument, TextLine};

/// What happens to whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whitespace {
    /// Runs of whitespace become one space (matching "Jean  Dupont" against "Jean Dupont").
    Collapse,
    /// Whitespace is dropped (matching a value text recognition split with a space).
    Remove,
}

/// A view of a string that ignores case, accents, width and look-alike characters (Cyrillic
/// "о", fullwidth "＠"…), with a map back to the original, so matches can be replaced in place.
#[derive(Clone, Debug, PartialEq)]
pub struct FoldedText {
    pub original: String,
    /// The folded characters.
    pub characters: Vec<char>,
    /// For each folded character, the bytes of the original character it comes from.
    pub sources: Vec<Range<usize>>,
}

impl FoldedText {
    pub fn new(text: &str, whitespace: Whitespace) -> FoldedText { FoldedText::with_reading_errors(text, whitespace, false) }

    /// - `ignores_reading_errors`: also ignores punctuation and what text recognition confuses
    ///   (0 and o; 1, l and i; 5 and s; rn and m), to compare two readings of a value.
    pub fn with_reading_errors(text: &str, whitespace: Whitespace, ignores_reading_errors: bool) -> FoldedText {
        let mut characters: Vec<char> = Vec::with_capacity(text.len());
        let mut sources: Vec<Range<usize>> = Vec::with_capacity(text.len());
        let mut pending_space: Option<Range<usize>> = None;
        for (start, cluster) in clusters(text) {
            let next = start + cluster.len();
            if cluster.chars().next().is_some_and(char::is_whitespace) {
                if whitespace == Whitespace::Collapse && !characters.is_empty() && pending_space.is_none() {
                    pending_space = Some(start..next);
                }
                continue;
            }
            if let Some(space) = pending_space.take() {
                characters.push(' ');
                sources.push(space);
            }
            for folded in FoldedText::fold(cluster) {
                if !ignores_reading_errors {
                    characters.push(folded);
                    sources.push(start..next);
                    continue;
                }
                if !(is_letter(folded) || is_number(folded)) {
                    continue;
                }
                let read = common_reading(folded);
                if read == 'n' && characters.last() == Some(&'r') {
                    let last = characters.len() - 1;
                    characters[last] = 'm';
                    sources[last] = sources[last].start..next;
                } else {
                    characters.push(read);
                    sources.push(start..next);
                }
            }
        }
        FoldedText { original: text.to_owned(), characters, sources }
    }

    pub fn string(&self) -> String { self.characters.iter().collect() }
    pub fn is_empty(&self) -> bool { self.characters.is_empty() }
    pub fn len(&self) -> usize { self.characters.len() }

    /// `cluster` (one character as Swift sees it) lowercased, without accents or width variants,
    /// look-alikes as ASCII.
    pub fn fold(cluster: &str) -> Vec<char> {
        if cluster.len() == 1 {
            return vec![cluster.as_bytes()[0].to_ascii_lowercase() as char];
        }
        let folded = foundation_fold(cluster);
        let ascii = SensitiveTextPatterns::folding_confusables(&folded).unwrap_or(folded);
        ascii.to_lowercase().chars().collect()
    }

    /// The original bytes of the folded characters at `range`.
    pub fn original_range(&self, range: &Range<usize>) -> Range<usize> { self.sources[range.start].start..self.sources[range.end - 1].end }

    /// Occurrences of `term` (folded the same way), as byte ranges of the original text.
    /// - `whole_words`: a term starting (ending) with a letter or digit mustn't be preceded
    ///   (followed) by one in the original text.
    pub fn ranges(&self, term: &FoldedText, whole_words: bool) -> Vec<Range<usize>> {
        self.offsets(term, whole_words).iter().map(|r| self.original_range(r)).collect()
    }

    /// Occurrences of `term`, as ranges of folded characters (not overlapping, left to right).
    pub fn offsets(&self, term: &FoldedText, whole_words: bool) -> Vec<Range<usize>> {
        let pattern = &term.characters;
        if pattern.is_empty() || pattern.len() > self.characters.len() {
            return Vec::new();
        }
        let starts_with_word = FoldedText::is_word_character(pattern[0]);
        let ends_with_word = FoldedText::is_word_character(pattern[pattern.len() - 1]);
        let mut found = Vec::new();
        let mut start = 0;
        while start + pattern.len() <= self.characters.len() {
            let range = start..start + pattern.len();
            if self.characters[range.clone()] == pattern[..]
                && (!whole_words || self.is_word_boundary(&range, starts_with_word, ends_with_word))
            {
                start = range.end;
                found.push(range);
            } else {
                start += 1;
            }
        }
        found
    }

    /// Whether the original characters just outside `range` aren't letters or digits.
    pub fn is_word_boundary(&self, range: &Range<usize>, check_start: bool, check_end: bool) -> bool {
        let original = self.original_range(range);
        if check_start && cluster_before(&self.original, original.start).is_some_and(FoldedText::is_word_character) {
            return false;
        }
        if check_end && self.original[original.end..].chars().next().is_some_and(FoldedText::is_word_character) {
            return false;
        }
        true
    }

    pub fn is_word_character(c: char) -> bool { is_letter(c) || is_number(c) }

    /// Places where `term` occurs with at most `max_distance` edits (insertions, deletions,
    /// substitutions), as non-overlapping ranges of folded characters, best matches first, then
    /// sorted by position. `accept` filters the places before the best ones are chosen.
    pub fn approximate_offsets(&self, term: &FoldedText, max_distance: usize, accept: impl Fn(&Range<usize>) -> bool) -> Vec<Range<usize>> {
        let pattern = &term.characters;
        let m = pattern.len();
        if m == 0 || self.characters.is_empty() {
            return Vec::new();
        }
        // Sellers' algorithm: edit distance with a free start, keeping where each alignment starts.
        let mut cost: Vec<usize> = (0..=m).collect();
        let mut start: Vec<usize> = vec![0; m + 1];
        let mut candidates: Vec<(Range<usize>, usize)> = Vec::new();
        for j in 1..=self.characters.len() {
            let mut previous_diagonal_cost = cost[0];
            let mut previous_diagonal_start = start[0];
            cost[0] = 0;
            start[0] = j;
            for i in 1..=m {
                let substitution = previous_diagonal_cost + usize::from(pattern[i - 1] != self.characters[j - 1]);
                let deletion = cost[i] + 1;
                let insertion = cost[i - 1] + 1;
                let (above_cost, above_start) = (cost[i], start[i]);
                if substitution <= deletion && substitution <= insertion {
                    cost[i] = substitution;
                    start[i] = previous_diagonal_start;
                } else if deletion <= insertion {
                    cost[i] = deletion;
                    start[i] = above_start;
                } else {
                    cost[i] = insertion;
                    start[i] = start[i - 1];
                }
                previous_diagonal_cost = above_cost;
                previous_diagonal_start = above_start;
            }
            let range = start[m]..j;
            if cost[m] <= max_distance && start[m] < j && accept(&range) {
                candidates.push((range, cost[m]));
            }
        }
        candidates.sort_by_key(|(range, cost)| (*cost, std::cmp::Reverse(range.len())));
        let mut chosen: Vec<Range<usize>> = Vec::new();
        for (range, _) in candidates {
            if !chosen.iter().any(|c| c.start < range.end && range.start < c.end) {
                chosen.push(range);
            }
        }
        chosen.sort_by_key(|r| r.start);
        chosen
    }
}

/// The base character of the cluster ending at byte `offset` of `text`.
fn cluster_before(text: &str, offset: usize) -> Option<char> {
    let mut before = text[..offset].chars().rev();
    let mut last = before.next()?;
    while unicode_normalization::char::is_combining_mark(last) {
        match before.next() {
            Some(c) => last = c,
            None => break,
        }
    }
    Some(last)
}

/// One character for each group that text recognition reads for one another.
fn common_reading(c: char) -> char {
    match c {
        '0' => 'o',
        '1' | 'i' => 'l',
        '5' => 's',
        _ => c,
    }
}

/// Foundation's `folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive])`:
/// case folded ("ß" is "ss"), marks dropped ("é" is "e"), fullwidth forms as ASCII, halfwidth
/// forms as their usual width.
fn foundation_fold(text: &str) -> String {
    let mut cased = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ß' | 'ẞ' => cased.push_str("ss"),
            'ﬀ' => cased.push_str("ff"),
            'ﬁ' => cased.push_str("fi"),
            'ﬂ' => cased.push_str("fl"),
            'ﬃ' => cased.push_str("ffi"),
            'ﬄ' => cased.push_str("ffl"),
            'ﬅ' | 'ﬆ' => cased.push_str("st"),
            'ŉ' => cased.push_str("ʼn"),
            'ς' => cased.push('σ'),
            _ => cased.extend(c.to_lowercase()),
        }
    }
    let unmarked: String = cased.nfd().filter(|&c| !unicode_normalization::char::is_combining_mark(c)).collect();
    let mut widened = String::with_capacity(unmarked.len());
    for c in unmarked.chars() {
        match c as u32 {
            0xFF01..=0xFF5E => widened.push(char::from_u32(c as u32 - 0xFEE0).unwrap_or(c)),
            0x3000 | 0xFF00..=0xFFEF => widened.extend(std::iter::once(c).nfkc()),
            _ => widened.push(c),
        }
    }
    widened.nfc().collect()
}

// MARK: - Joined Lines

/// A line's part of `JoinedLines::string`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub line_index: usize,
    /// Bytes of the joined string.
    pub range: Range<usize>,
}

/// The lines of a `TextDocument` joined into one string (one line per text line), so detectors
/// that need context (addresses on two lines, names in a sentence) see it, with a way back to
/// the image areas of a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedLines {
    pub string: String,
    pub segments: Vec<Segment>,
}

impl JoinedLines {
    pub fn new(document: &TextDocument) -> JoinedLines {
        let mut string = String::new();
        let mut segments = Vec::with_capacity(document.lines.len());
        for (line_index, line) in document.lines.iter().enumerate() {
            if !string.is_empty() {
                string.push('\n');
            }
            let start = string.len();
            string.push_str(line.text());
            segments.push(Segment { line_index, range: start..string.len() });
        }
        JoinedLines { string, segments }
    }

    /// The padded image areas of `range` (bytes of `string`; one per line it touches), with the
    /// text of each part.
    pub fn areas(&self, range: &Range<usize>, document: &TextDocument) -> Vec<(Rect, String)> {
        self.segments
            .iter()
            .filter_map(|segment| {
                let lower = segment.range.start.max(range.start);
                let upper = segment.range.end.min(range.end);
                if lower >= upper || !self.string.is_char_boundary(lower) || !self.string.is_char_boundary(upper) {
                    return None;
                }
                let part = &self.string[lower..upper];
                if trim_horizontal(part).is_empty() {
                    return None;
                }
                let line = &document.lines[segment.line_index];
                let line_text = &self.string[segment.range.clone()];
                let offsets = line_text[..lower - segment.range.start].chars().count()..line_text[..upper - segment.range.start].chars().count();
                let bounds = RecognizedTextGeometry::rect_for_offsets(&offsets, line.text(), line);
                let rect = SensitiveTextDetector::padded(bounds, bounds.height(), document.image_size)?;
                Some((rect, part.to_owned()))
            })
            .collect()
    }
}

// MARK: - Line Matches

/// Image areas of matches in lines.
pub struct LineMatch;

impl LineMatch {
    /// The padded image area of `range` (bytes) of candidate `candidate` of `line`.
    pub fn area(range: &Range<usize>, candidate: usize, line: &TextLine, image_size: (f64, f64)) -> Option<Rect> {
        let bounds = RecognizedTextGeometry::rect(range, candidate, line);
        SensitiveTextDetector::padded(bounds, bounds.height(), image_size)
    }

    /// The padded image area of characters `offsets` (chars) of `text`, candidate `candidate` of `line`.
    pub fn area_of_characters(offsets: &Range<usize>, text: &str, candidate: usize, line: &TextLine, image_size: (f64, f64)) -> Option<Rect> {
        let range = byte_offset(text, offsets.start)..byte_offset(text, offsets.end);
        LineMatch::area(&range, candidate, line, image_size)
    }

    /// Proposals for every whole-word occurrence of `terms` in every reading of every line.
    /// `accept` gets the reading and the byte range found in it.
    pub fn proposals(
        terms: &[FoldedText],
        document: &TextDocument,
        kind: RedactionKind,
        detector_id: &str,
        accept: impl Fn(&str, &Range<usize>) -> bool,
    ) -> Vec<RedactionProposal> {
        let terms: Vec<&FoldedText> = terms.iter().filter(|t| !t.is_empty()).collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let mut proposals = Vec::new();
        for line in &document.lines {
            for (index, candidate) in line.candidates.iter().enumerate() {
                let folded = FoldedText::new(&candidate.string, Whitespace::Collapse);
                for term in &terms {
                    for range in folded.ranges(term, true) {
                        if !accept(&candidate.string, &range) {
                            continue;
                        }
                        let Some(rect) = LineMatch::area(&range, index, line, document.image_size) else { continue };
                        proposals.push(RedactionProposal::new(kind, rect).with_detector(detector_id).with_text(&candidate.string[range]));
                    }
                }
            }
        }
        SensitiveContentScanner::merged(proposals)
    }
}

#[cfg(test)]
#[path = "folded_tests.rs"]
mod tests;
