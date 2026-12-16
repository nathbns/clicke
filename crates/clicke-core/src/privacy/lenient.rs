//! The free patterns, made tolerant of what text recognition gets wrong
//! (`LenientPatternDetector.swift`):
//! - look-alikes in keys: "×" for "x", "|" for "l" or "1";
//! - values split by a space it inserted ("a martin@…", "…@mail. example.fr", a key read in two
//!   parts): the match is extended over the split-off fragment;
//! - values split into two observations on the same row: neighbouring fragments are matched
//!   together;
//! - letters for digits in dotted numbers ("1o.0.12.7"), "/" for a final "7", junk glued to a
//!   value ("_FR76 …");
//! - addresses it misread: "," for "." in the domain, "©" for "@", or an "@" read as a letter
//!   right after an address cue;
//! - and the values of environment-style assignments (`AWS_ACCESS_KEY_ID=…`).
//!
//! The free detector stays exactly as in Clické 2.0; this one only adds what it misses. Offsets
//! count characters (`char`s), as Swift counted `Character`s.

use std::ops::Range;
use std::sync::LazyLock;

use super::folded::LineMatch;
use super::settings::SMART_REDACTION;
use crate::cancel::{Cancel, Cancelled};
use crate::redact::chars::{byte_range, char_range, is_letter, is_number};
use crate::redact::lookaround::Pattern;
use crate::redact::{DetectionError, RedactionKind, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanner, SensitiveTextKind, SensitiveTextPatterns};
use crate::text::{TextDocument, TextLine};

/// The lenient patterns detector.
#[derive(Clone, Copy, Debug, Default)]
pub struct LenientPatternDetector;

/// Characters recognition puts in place of ASCII letters and digits in random-looking text, and
/// what they may stand for (one replacement per variant).
fn confusion(c: char) -> Option<&'static [char]> {
    Some(match c {
        '×' | '✕' => &['x'],
        '|' => &['l', '1'],
        '¦' | 'ǀ' | 'Ɩ' => &['l'],
        '¡' => &['i'],
        '©' | '®' => &['@'],
        '†' => &['f'],
        'б' => &['6'],
        _ => return None,
    })
}

/// What recognition invents at the start of a cut-off fragment ("• 7890 189", ": 7654 32").
const INVENTED_BULLETS: &[char] = &['•', '·', '◦', '▪', ':', ';', '|', '_', '~', ' '];

/// Short words that often come right before an address: not a split-off part of it.
const WORDS_BEFORE_ADDRESSES: &[&str] =
    &["to", "at", "by", "cc", "or", "on", "in", "me", "my", "is", "via", "for", "and", "à", "de", "et", "ou", "un", "le", "la", "par", "pour"];

/// Neighbouring observations of one row, joined with a space (bullets recognition invented at
/// the cut dropped), with a way back to each line's characters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowJoin {
    pub string: String,
    pub pieces: Vec<RowPiece>,
}

/// One line's part of a `RowJoin`, in characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowPiece {
    pub line: usize,
    /// Where the piece starts in the joined string, and in its line's text.
    pub joined_start: usize,
    pub line_start: usize,
    pub length: usize,
}

impl RowJoin {
    /// The characters of `offsets` (into `string`), line by line.
    pub fn line_offsets(&self, offsets: &Range<usize>) -> Vec<(usize, Range<usize>)> {
        self.pieces
            .iter()
            .filter_map(|piece| {
                let lower = offsets.start.max(piece.joined_start);
                let upper = offsets.end.min(piece.joined_start + piece.length);
                (lower < upper).then(|| (piece.line, piece.line_start + lower - piece.joined_start..piece.line_start + upper - piece.joined_start))
            })
            .collect()
    }
}

impl LenientPatternDetector {
    pub const IDENTIFIER: &'static str = "pro.lenientPatterns";

    pub fn proposals(document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, Cancelled> {
        let mut proposals = Vec::new();
        let size = document.image_size;
        for line in &document.lines {
            cancel.check()?;
            for (index, candidate) in line.candidates.iter().enumerate() {
                let original = candidate.string.as_str();
                for variant in std::iter::once(original.to_owned()).chain(LenientPatternDetector::variants(original)) {
                    let characters: Vec<char> = variant.chars().collect();
                    for found in SensitiveTextPatterns::matches(&variant) {
                        let offsets = char_range(&variant, &found.range);
                        let extended = LenientPatternDetector::extended(&offsets, found.kind, &characters);
                        // The original reading's plain matches are the free detector's: only add more.
                        if variant == original && extended == offsets {
                            continue;
                        }
                        append(&mut proposals, found.kind.into(), &extended, index, original, line, size, None);
                    }
                }
                for range in assignment_values(original) {
                    append(&mut proposals, RedactionKind::AccessToken, &char_range(original, &range), index, original, line, size, None);
                }
                for range in cued_addresses(original) {
                    append(&mut proposals, RedactionKind::Email, &char_range(original, &range), index, original, line, size, None);
                }
            }
        }
        for row in LenientPatternDetector::row_joins(document) {
            cancel.check()?;
            let row_characters: Vec<char> = row.string.chars().collect();
            for variant in std::iter::once(row.string.clone()).chain(LenientPatternDetector::variants(&row.string)) {
                for found in SensitiveTextPatterns::matches(&variant) {
                    let offsets = char_range(&variant, &found.range);
                    let parts = row.line_offsets(&offsets);
                    // Matches inside one fragment are found line by line.
                    if parts.len() < 2 {
                        continue;
                    }
                    let value: String = row_characters[offsets.start.min(row_characters.len())..offsets.end.min(row_characters.len())].iter().collect();
                    for (line_index, part) in parts {
                        let line = &document.lines[line_index];
                        append(&mut proposals, found.kind.into(), &part, 0, line.text(), line, size, Some(&value));
                    }
                }
            }
        }
        Ok(SensitiveContentScanner::merged(proposals))
    }

    /// Rows of two or more observations close to each other.
    pub fn row_joins(document: &TextDocument) -> Vec<RowJoin> {
        let lines = &document.lines;
        let mut sorted: Vec<usize> = (0..lines.len()).collect();
        sorted.sort_by(|&a, &b| lines[a].rect.min_y().total_cmp(&lines[b].rect.min_y()));
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for index in sorted {
            let joins = rows.last().and_then(|row| row.last()).is_some_and(|&last| {
                (lines[last].rect.mid_y() - lines[index].rect.mid_y()).abs() < lines[last].rect.height().min(lines[index].rect.height()) / 2.0
            });
            match rows.last_mut() {
                Some(row) if joins => row.push(index),
                _ => rows.push(vec![index]),
            }
        }
        let mut joins = Vec::new();
        for mut row in rows.into_iter().filter(|r| r.len() >= 2) {
            row.sort_by(|&a, &b| lines[a].rect.min_x().total_cmp(&lines[b].rect.min_x()));
            let mut run: Vec<usize> = Vec::new();
            for index in row {
                if let Some(&previous) = run.last() {
                    let gap = lines[index].rect.min_x() - lines[previous].rect.max_x();
                    if gap > lines[index].rect.height().max(lines[previous].rect.height()) * 2.5 {
                        flush(&mut run, lines, &mut joins);
                    }
                }
                run.push(index);
            }
            flush(&mut run, lines, &mut joins);
        }
        joins
    }

    /// Readings of `text` with what recognition likely got wrong put right, character for
    /// character so offsets carry over: look-alikes (one variant per meaning), misread
    /// addresses, junk glued to a value. Empty when there is nothing to put right.
    pub fn variants(text: &str) -> Vec<String> {
        let mut variants: Vec<String> = Vec::new();
        let add = |variant: String, variants: &mut Vec<String>| {
            if !variants.contains(&variant) {
                variants.push(variant);
            }
        };
        if text.chars().any(|c| confusion(c).is_some()) {
            for choice in 0..2 {
                let variant: String = text
                    .chars()
                    .map(|c| match confusion(c) {
                        Some(options) => options[choice.min(options.len() - 1)],
                        None => c,
                    })
                    .collect();
                add(variant, &mut variants);
            }
        }
        // Addresses read with a space around "@", or "," for "." in the domain, or both
        // ("a.martin@mail, example.fr"): the dot is restored and the space read as "-", which
        // addresses accept, so the pattern matches across it.
        if text.contains('@') {
            let mut characters: Vec<char> = text.chars().collect();
            let count = characters.len();
            for at in 0..count {
                if characters[at] != '@' {
                    continue;
                }
                if at >= 2 && characters[at - 1] == ' ' && !characters[at - 2].is_whitespace() {
                    characters[at - 1] = '-';
                }
                if at + 2 < count && characters[at + 1] == ' ' && !characters[at + 2].is_whitespace() {
                    characters[at + 1] = '-';
                }
                let mut index = at + 1;
                while index + 1 < count && !characters[index].is_whitespace() {
                    if characters[index] == ',' || characters[index] == '.' {
                        if is_letter(characters[index + 1]) {
                            characters[index] = '.';
                        } else if characters[index + 1] == ' ' && index + 2 < count && is_letter(characters[index + 2]) {
                            characters[index] = '.';
                            characters[index + 1] = '-';
                        }
                    }
                    index += 1;
                }
            }
            let variant: String = characters.iter().collect();
            if variant != text {
                add(variant, &mut variants);
            }
        }
        // Other characters recognition gets wrong in context: junk glued to the start of a value
        // ("_FR76 3000…"), and "/" for the last "7" of an address ("10.0.12./").
        let mut characters: Vec<char> = text.chars().collect();
        let mut changed = false;
        for index in 0..characters.len() {
            let next = characters.get(index + 1).copied().unwrap_or(' ');
            let previous = if index > 0 { characters[index - 1] } else { ' ' };
            let c = characters[index];
            if "_~|:;•".contains(c) && previous.is_whitespace() && (is_letter(next) || is_number(next)) {
                characters[index] = ' ';
                changed = true;
            } else if c == '/' && previous == '.' && index >= 2 && is_number(characters[index - 2]) && !(is_letter(next) || is_number(next) || next == '/') {
                characters[index] = '7';
                changed = true;
            }
        }
        // Letters read for digits in dotted numbers ("1o.0.12.7"): runs of digits, dots and
        // o/O/l/I/| with at least three dots and four digits.
        let digit_like = |c: char| match c {
            'o' | 'O' => Some('0'),
            'l' | 'I' | '|' => Some('1'),
            _ => None,
        };
        let mut start = 0;
        while start < characters.len() {
            if !(is_number(characters[start]) || digit_like(characters[start]).is_some()) {
                start += 1;
                continue;
            }
            let mut end = start;
            while end < characters.len() && (is_number(characters[end]) || characters[end] == '.' || digit_like(characters[end]).is_some()) {
                end += 1;
            }
            let run = &characters[start..end];
            let dots = run.iter().filter(|&&c| c == '.').count();
            let digits = run.iter().filter(|&&c| is_number(c)).count();
            if dots >= 3 && digits >= 4 && run.first() != Some(&'.') && run.last() != Some(&'.') && run.iter().any(|&c| digit_like(c).is_some()) {
                for c in &mut characters[start..end] {
                    if let Some(digit) = digit_like(*c) {
                        *c = digit;
                        changed = true;
                    }
                }
            }
            start = end.max(start + 1);
        }
        if changed {
            add(characters.iter().collect(), &mut variants);
        }
        variants
    }

    /// `offsets` grown over a fragment recognition split off with one space: up to 3 characters
    /// before an email ("a martin@…", not "to martin@…"), or a key-like run before or after a key.
    pub fn extended(offsets: &Range<usize>, kind: SensitiveTextKind, characters: &[char]) -> Range<usize> {
        let fragment_ending_before = |end: usize| -> Option<usize> {
            if end == 0 || characters.get(end - 1) != Some(&' ') {
                return None;
            }
            let mut start = end - 1;
            while start > 0 && !characters[start - 1].is_whitespace() {
                start -= 1;
            }
            (start < end - 1).then_some(start)
        };
        let fragment_starting_after = |start: usize| -> Option<usize> {
            if characters.get(start) != Some(&' ') {
                return None;
            }
            let mut end = start + 1;
            while end < characters.len() && !characters[end].is_whitespace() {
                end += 1;
            }
            (end > start + 1).then_some(end)
        };
        let is_key_like = |part: &[char]| {
            part.len() >= 3
                && part.iter().all(|&c| c.is_ascii_alphanumeric() || "+/=_-".contains(c))
                && part.iter().any(|&c| is_number(c))
                && part.iter().any(|&c| is_letter(c))
        };
        match kind {
            SensitiveTextKind::Email => {
                if let Some(start) = fragment_ending_before(offsets.start)
                    && offsets.start - 1 - start <= 3
                {
                    let part = &characters[start..offsets.start - 1];
                    let word: String = part.iter().collect::<String>().to_lowercase();
                    if part.iter().all(|&c| c.is_ascii_alphanumeric() || "._%+-".contains(c)) && !WORDS_BEFORE_ADDRESSES.contains(&word.as_str()) {
                        return start..offsets.end;
                    }
                }
                offsets.clone()
            }
            SensitiveTextKind::AccessToken => {
                let mut result = offsets.clone();
                if let Some(start) = fragment_ending_before(result.start)
                    && is_key_like(&characters[start..result.start - 1])
                {
                    result.start = start;
                }
                if let Some(end) = fragment_starting_after(result.end)
                    && is_key_like(&characters[result.end + 1..end])
                {
                    result.end = end;
                }
                result
            }
            _ => offsets.clone(),
        }
    }
}

/// `NAME_WITH_KEY=value`: an upper-case identifier naming a secret, then its value (group 1).
static ASSIGNMENT: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::new(
        Some("[A-Za-z0-9_]"),
        r#"[A-Z][A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD|PASSWD|PWD|PASS|CREDENTIALS?|AUTH)[A-Z0-9_]*["']?\s*[:=]\s*["']?([^\s"',;]{6,})"#,
        None,
        false,
    )
});

/// A word that introduces an address ("Reply to", "Mail", "Écrire à", or "To:"), then a
/// domain-like word without "@" (recognition read it as a letter) or "/" (a link): group 1.
static CUED_ADDRESS: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::new(
        Some(r"[\p{L}\p{N}]"),
        r"(?:(?:e-?mail|mail|courriel|contact|reply\s+to|write\s+to|send\s+to|écrire\s+à|ecrire\s+a|répondre\s+à)\s*:?\s+|(?:to|from|cc|bcc|de|à)\s*:\s*)([A-Za-z0-9._%+\-]{2,}\.[A-Za-z]{2,24})",
        Some(r"\z|[^\p{L}\p{N}@/]"),
        true,
    )
});

/// Domain-like words right after an address cue, in `text` (byte ranges).
pub fn cued_addresses(text: &str) -> Vec<Range<usize>> {
    if text.contains('@') {
        return Vec::new();
    }
    CUED_ADDRESS.matches(text).iter().filter_map(|found| found.group(1)).collect()
}

/// Values of secret-naming assignments in `text` (byte ranges), also when the name was read with
/// look-alike letters ("AWS_AССЕSS_KЕY_ID" with Cyrillic letters).
pub fn assignment_values(text: &str) -> Vec<Range<usize>> {
    let folded = SensitiveTextPatterns::folding_confusables(text).unwrap_or_else(|| text.to_owned());
    if folded.chars().count() != text.chars().count() {
        return Vec::new();
    }
    // Folding replaces characters one for one: character offsets carry over to `text`.
    ASSIGNMENT
        .matches(&folded)
        .iter()
        .filter_map(|found| found.group(1))
        .map(|range| byte_range(text, &char_range(&folded, &range)))
        .collect()
}

/// Joins `run` (two or more lines) and empties it.
fn flush(run: &mut Vec<usize>, lines: &[TextLine], joins: &mut Vec<RowJoin>) {
    if run.len() >= 2 {
        let mut join = RowJoin::default();
        let mut length = 0;
        for &index in run.iter() {
            let text: Vec<char> = lines[index].text().chars().collect();
            let mut skip = 0;
            if !join.string.is_empty() {
                join.string.push(' ');
                length += 1;
                while skip < text.len() && INVENTED_BULLETS.contains(&text[skip]) {
                    skip += 1;
                }
            }
            join.pieces.push(RowPiece { line: index, joined_start: length, line_start: skip, length: text.len() - skip });
            join.string.extend(&text[skip..]);
            length += text.len() - skip;
        }
        joins.push(join);
    }
    run.clear();
}

/// Adds a proposal for characters `offsets` of `original` (candidate `index` of `line`).
#[allow(clippy::too_many_arguments)]
fn append(
    proposals: &mut Vec<RedactionProposal>,
    kind: RedactionKind,
    offsets: &Range<usize>,
    index: usize,
    original: &str,
    line: &TextLine,
    image_size: (f64, f64),
    matched_text: Option<&str>,
) {
    let range = byte_range(original, offsets);
    let Some(rect) = LineMatch::area(&range, index, line, image_size) else { return };
    let text = matched_text.map_or_else(|| original[range].to_owned(), str::to_owned);
    proposals.push(RedactionProposal::new(kind, rect).with_detector(LenientPatternDetector::IDENTIFIER).with_text(text));
}

impl<I: ?Sized> SensitiveContentDetecting<I> for LenientPatternDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }

    fn detect(&self, _: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        match text {
            Some(text) if !text.is_empty() => Ok(LenientPatternDetector::proposals(text, cancel)?),
            _ => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
#[path = "lenient_tests.rs"]
mod tests;
