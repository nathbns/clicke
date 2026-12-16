//! ICU (NSRegularExpression) patterns with a one-character lookbehind at the start and a negative
//! lookahead at the end, which the `regex` crate doesn't support, run with the same results.
//!
//! - `(?<!C)R`: the lookbehind only depends on where a match starts. The `regex` crate finds the
//!   leftmost start where `R` matches, with the match a backtracking engine would prefer from
//!   there (leftmost-first); a start whose previous character is in `C` is skipped, and the
//!   search resumes after the run of such characters (linear, like ICU's check at each start).
//! - `R(?!T)`: written as `(?P<m>R)(?:T')` where `T'` consumes what `T` forbids (the next
//!   character, or the end). Leftmost-first tries `R`'s paths in the order a backtracking engine
//!   does, and `T'` succeeds exactly when the lookahead would, so the first path that succeeds is
//!   the same; only `m` is reported, and the next search starts at its end.

use std::ops::Range;

use regex::{Captures, Regex, RegexBuilder};

/// A pattern with ICU lookaround semantics at its ends.
pub(crate) struct Pattern {
    /// Characters that must not come right before a match.
    behind: Option<Regex>,
    /// ASCII answers of `behind`, precomputed.
    behind_ascii: [bool; 128],
    regex: Regex,
}

/// One match: group 0 is the whole match (without the lookahead's character), groups 1… are the
/// pattern's own groups.
pub(crate) struct Found<'t> {
    captures: Captures<'t>,
}

impl Found<'_> {
    /// The byte range of group `index`, if it took part in the match.
    pub(crate) fn group(&self, index: usize) -> Option<Range<usize>> {
        let group = if index == 0 { self.captures.name("m") } else { self.captures.get(index + 1) };
        group.map(|m| m.range())
    }
}

impl Pattern {
    /// - `behind`: a character class (`[A-Za-z0-9]`) that must not precede the match.
    /// - `body`: the pattern; its groups keep their numbers.
    /// - `ahead_complement`: what follows instead of the negative lookahead, consuming the
    ///   character(s) the lookahead looks at, e.g. `\z|[^\d]` for `(?!\d)`.
    pub(crate) fn new(behind: Option<&str>, body: &str, ahead_complement: Option<&str>, case_insensitive: bool) -> Pattern {
        let source = match ahead_complement {
            Some(tail) => format!("(?P<m>{body})(?:{tail})"),
            None => format!("(?P<m>{body})"),
        };
        let regex = RegexBuilder::new(&source).case_insensitive(case_insensitive).build().expect("valid sensitive text pattern");
        let behind = behind.map(|class| RegexBuilder::new(&format!("^{class}$")).case_insensitive(case_insensitive).build().expect("valid class"));
        let mut behind_ascii = [false; 128];
        if let Some(class) = &behind {
            for (byte, flag) in behind_ascii.iter_mut().enumerate() {
                *flag = class.is_match(&char::from(byte as u8).to_string());
            }
        }
        Pattern { behind, behind_ascii, regex }
    }

    fn is_behind(&self, c: char) -> bool {
        match &self.behind {
            None => false,
            Some(_) if c.is_ascii() => self.behind_ascii[c as usize],
            Some(class) => class.is_match(c.encode_utf8(&mut [0; 4])),
        }
    }

    /// The matches in `text`, left to right, not overlapping (like `NSRegularExpression.matches`).
    pub(crate) fn matches<'t>(&self, text: &'t str) -> Vec<Found<'t>> {
        let mut found = Vec::new();
        let mut position = 0;
        while position <= text.len() {
            let Some(captures) = self.regex.captures_at(text, position) else { break };
            let Some(whole) = captures.name("m") else { break };
            let start = whole.start();
            if text[..start].chars().next_back().is_some_and(|c| self.is_behind(c)) {
                // No match can start until a character outside the class has passed.
                let mut next = text.len() + 1;
                for (offset, c) in text[start..].char_indices() {
                    if !self.is_behind(c) {
                        next = start + offset + c.len_utf8();
                        break;
                    }
                }
                position = next;
                continue;
            }
            let end = whole.end();
            found.push(Found { captures });
            position = if end > start { end } else { end + text[end..].chars().next().map_or(1, char::len_utf8) };
        }
        found
    }

    /// Whether the pattern matches anywhere in `text`.
    #[cfg(test)]
    pub(crate) fn is_match(&self, text: &str) -> bool {
        if self.behind.is_none() {
            return self.regex.is_match(text);
        }
        !self.matches(text).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(pattern: &Pattern, text: &str, group: usize) -> Vec<String> {
        pattern.matches(text).iter().filter_map(|f| f.group(group)).map(|r| text[r].to_owned()).collect()
    }

    #[test]
    fn lookbehind_skips_starts_after_the_class() {
        let email = Pattern::new(Some(r"[A-Z0-9._%+\-]"), r"[A-Z0-9._%+\-]+@[A-Z0-9\-]+(?:\.[A-Z0-9\-]+)*\.[A-Z]{2,24}\b", None, true);
        assert_eq!(found(&email, "Mail jean.dupont@example.com, foo,bar@example.org and (x@y.io)", 0), [
            "jean.dupont@example.com",
            "bar@example.org",
            "x@y.io"
        ]);
        // ICU finds no second address: it would start right after the first one's last letter.
        assert_eq!(found(&email, "x@y.io+z@w.org", 0), ["x@y.io"]);
    }

    #[test]
    fn lookahead_backtracks_like_icu() {
        // `(?:\d[ \-]?){12,18}\d(?!\d)`: the greedy run is shortened until a non-digit follows.
        let card = Pattern::new(Some(r"\d"), r"(?:\d[ \-]?){12,18}\d", Some(r"\z|\D"), false);
        assert_eq!(found(&card, "4111 1111 1111 1111 12345", 0), ["4111 1111 1111 1111"]);
        assert_eq!(found(&card, "x 4111111111111111.", 0), ["4111111111111111"]);
        assert!(found(&card, "41111111111111111111111", 0).is_empty());
        // Two-character lookahead: `(?!\.?\d)`.
        let ip = Pattern::new(Some(r"[\d.]"), r"(?:\d{1,3}\.){3}\d{1,3}", Some(r"\z|[^.\d]|\.\z|\.\D"), false);
        assert_eq!(found(&ip, "10.0.0.1. and 10.0.0.2.3 and 10.0.0.3", 0), ["10.0.0.1", "10.0.0.3"]);
    }

    #[test]
    fn groups_keep_their_numbers() {
        let bearer = Pattern::new(Some(r"[A-Za-z0-9]"), r"bearer\s+([A-Za-z0-9\-._~+/]{16,}=*)", None, true);
        assert_eq!(found(&bearer, "Authorization: Bearer abcdefghijklmnop123", 1), ["abcdefghijklmnop123"]);
        assert!(found(&bearer, "xbearer abcdefghijklmnop123", 1).is_empty());
        assert!(bearer.is_match("BEARER abcdefghijklmnopq"));
    }

    #[test]
    fn long_runs_inside_the_class_stay_linear() {
        let hex = Pattern::new(Some(r"[0-9A-Za-z]"), r"[0-9A-Fa-f]{24,}", Some(r"\z|[^0-9A-Za-z]"), false);
        let text = format!("g{}", "abcdef0123".repeat(20_000));
        let start = std::time::Instant::now();
        assert!(hex.matches(&text).is_empty());
        assert!(start.elapsed().as_millis() < 1000);
    }
}
