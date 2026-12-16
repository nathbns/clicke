//! Character properties as Swift's `Character` has them, for code ported from Swift.
//!
//! Swift iterates strings by grapheme cluster (`Character`); this port counts `char`s (Unicode
//! scalars) everywhere offsets matter (recognized text is nearly always precomposed, so the two
//! agree), and uses [`clusters`] where a cluster matters (folding "e" + U+0301 as one letter).

use std::sync::LazyLock;

use regex::Regex;

/// The first code point of each run of ten decimal digits (`\p{Nd}`): "٣" is 3 like "3".
const DIGIT_ZEROS: &[u32] = &[
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6, 0x0D66, 0x0DE6, 0x0E50,
    0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620,
    0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0, 0xFF10, 0x104A0, 0x10D30, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0,
    0x11450, 0x114D0, 0x11650, 0x116C0, 0x11730, 0x118E0, 0x11950, 0x11C50, 0x11D50, 0x11DA0, 0x11F50, 0x16A60, 0x16AC0,
    0x16B50, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E950, 0x1FBF0,
];

/// The value of a decimal digit of any script (Swift's `wholeNumberValue`, for `\d` characters).
pub fn digit_value(c: char) -> Option<u32> {
    if c.is_ascii_digit() {
        return Some(c as u32 - '0' as u32);
    }
    if c.is_ascii() {
        return None;
    }
    let code = c as u32;
    let run = DIGIT_ZEROS.partition_point(|&zero| zero <= code);
    let zero = *DIGIT_ZEROS.get(run.checked_sub(1)?)?;
    (code - zero < 10).then_some(code - zero)
}

/// Swift's `Character.isNumber` (a numeric type: decimal digits, letter numbers, other numbers).
pub fn is_number(c: char) -> bool { c.is_numeric() }

/// Swift's `Character.isLetter` (the Alphabetic property).
pub fn is_letter(c: char) -> bool { c.is_alphabetic() }

/// Swift's `Character.isPunctuation` (general category P*).
pub fn is_punctuation(c: char) -> bool {
    static PUNCTUATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{P}$").expect("valid pattern"));
    if c.is_ascii() {
        return c.is_ascii_punctuation() && !matches!(c, '$' | '+' | '<' | '=' | '>' | '^' | '`' | '|' | '~');
    }
    PUNCTUATION.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Foundation's `CharacterSet.whitespaces`: spaces (Zs) and tab, not line breaks.
pub fn is_horizontal_whitespace(c: char) -> bool {
    matches!(c, '\t' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// `text` without leading and trailing [`is_horizontal_whitespace`] (`trimmingCharacters(in: .whitespaces)`).
pub fn trim_horizontal(text: &str) -> &str { text.trim_matches(is_horizontal_whitespace) }

/// Whether `c` extends the character before it (combining marks, variation selectors, joiners).
fn extends(c: char) -> bool {
    unicode_normalization::char::is_combining_mark(c) || matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{200C}' | '\u{200D}')
}

/// The characters of `text` as Swift sees them, approximately: a scalar with the combining marks,
/// variation selectors and joiners that follow it. Yields (byte offset, cluster).
pub fn clusters(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let (start, first) = rest.next()?;
        let mut end = start + first.len_utf8();
        let mut joined = first == '\u{200D}';
        while let Some(&(offset, next)) = rest.peek() {
            if !(extends(next) || joined) {
                break;
            }
            joined = next == '\u{200D}';
            end = offset + next.len_utf8();
            rest.next();
        }
        Some((start, &text[start..end]))
    })
}

/// The byte offset of character (`char`) `index` of `text`, or `text.len()` past the end.
pub fn byte_offset(text: &str, index: usize) -> usize { text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset) }

/// The number of characters (`char`s) before byte `offset` of `text`.
pub fn char_offset(text: &str, offset: usize) -> usize { text[..offset.min(text.len())].chars().count() }

/// A byte range of `text` as a range of characters.
pub fn char_range(text: &str, range: &std::ops::Range<usize>) -> std::ops::Range<usize> {
    let lower = char_offset(text, range.start);
    lower..lower + text[range.start..range.end.max(range.start)].chars().count()
}

/// A range of characters of `text` as a byte range.
pub fn byte_range(text: &str, range: &std::ops::Range<usize>) -> std::ops::Range<usize> {
    let mut indices = text.char_indices().map(|(offset, _)| offset).chain(std::iter::once(text.len()));
    let lower = indices.nth(range.start).unwrap_or(text.len());
    let upper = if range.end > range.start { indices.nth(range.end - range.start - 1).unwrap_or(text.len()) } else { lower };
    lower..upper
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_of_every_script_have_their_value() {
        assert_eq!(digit_value('7'), Some(7));
        assert_eq!(digit_value('٣'), Some(3));
        assert_eq!(digit_value('४'), Some(4));
        assert_eq!(digit_value('９'), Some(9));
        assert_eq!(digit_value('a'), None);
        assert_eq!(digit_value('五'), None);
        let nd = Regex::new(r"^\p{Nd}$").unwrap();
        for &zero in DIGIT_ZEROS {
            for value in 0..10 {
                let c = char::from_u32(zero + value).unwrap();
                assert!(nd.is_match(&c.to_string()), "{:x} is a digit", zero + value);
                assert_eq!(digit_value(c), Some(value));
            }
        }
    }

    #[test]
    fn punctuation_and_spaces_follow_unicode() {
        assert!(is_punctuation('.') && is_punctuation('「') && is_punctuation('、') && is_punctuation('-'));
        assert!(!is_punctuation('+') && !is_punctuation('a') && !is_punctuation('$'));
        assert!(is_horizontal_whitespace('\u{3000}') && !is_horizontal_whitespace('\n'));
        assert_eq!(trim_horizontal("\t a b \u{A0}"), "a b");
    }

    #[test]
    fn clusters_keep_combining_marks_with_their_letter() {
        let text = "Ace\u{301} 👍🏽x👨\u{200D}👩";
        let clusters: Vec<&str> = clusters(text).map(|(_, c)| c).collect();
        assert_eq!(clusters[..4], ["A", "c", "e\u{301}", " "]);
        assert_eq!(clusters.last(), Some(&"👨\u{200D}👩"));
    }

    #[test]
    fn offsets_convert_between_bytes_and_characters() {
        let text = "é1€x";
        assert_eq!(byte_offset(text, 2), 3);
        assert_eq!(char_offset(text, 6), 3);
        assert_eq!(char_range(text, &(2..6)), 1..3);
        assert_eq!(byte_range(text, &(1..3)), 2..6);
        assert_eq!(byte_range(text, &(4..4)), 7..7);
    }
}
