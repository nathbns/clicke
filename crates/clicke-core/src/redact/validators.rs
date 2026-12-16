//! Checks that turn pattern candidates into matches (`SensitiveTextPatterns.swift`, validators).
//! Each takes the text and the candidate's byte range, and returns the (possibly narrowed)
//! range, or `None` to reject it.

use std::ops::Range;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

use super::chars::digit_value;

fn case_insensitive(pattern: &str) -> Regex { RegexBuilder::new(pattern).case_insensitive(true).build().expect("valid pattern") }

static SECRET_QUERY_KEYS: LazyLock<Regex> = LazyLock::new(|| {
    case_insensitive(
        r"[?&#;](?:access_token|refresh_token|id_token|token|auth|authorization|api[_\-]?key|key|secret|client_secret|password|passwd|pwd|sig|signature|x-amz-signature|x-amz-credential|x-amz-security-token|session|sessionid|sid|code|jwt|ticket)=",
    )
});
static URL_CREDENTIALS: LazyLock<Regex> = LazyLock::new(|| case_insensitive(r"^[a-z][a-z0-9+.\-]*://[^/\s:@]+:[^/\s@]+@"));
static CONTAINS_DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\D)(?:\d{4}[\-./]\d{1,2}[\-./]\d{1,2}|\d{1,2}[\-./]\d{1,2}[\-./]\d{4})(?:\D|$)").expect("valid pattern")
});

/// Keeps URLs with embedded credentials or secret query parameters, minus trailing punctuation.
pub(super) fn secret_url(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let mut end = range.end;
    while end > range.start {
        let Some(last) = text[range.start..end].chars().next_back() else { break };
        if !".,;:!?)]}'\"".contains(last) {
            break;
        }
        end -= last.len_utf8();
    }
    let url = &text[range.start..end];
    (URL_CREDENTIALS.is_match(url) || SECRET_QUERY_KEYS.is_match(url)).then_some(range.start..end)
}

/// HTTP Basic credentials: base64 of `user:password`.
pub(super) fn basic_credentials(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let mut encoded = text[range.clone()].to_owned();
    // Text recognition sometimes drops the trailing padding.
    let count = encoded.chars().count();
    if !count.is_multiple_of(4) {
        encoded.push_str(&"=".repeat(4 - count % 4));
    }
    base64_decode(&encoded)?.contains(&b':').then_some(range)
}

/// Strict base64 (Foundation's `Data(base64Encoded:)`): whole quanta, padding only at the end.
pub(crate) fn base64_decode(encoded: &str) -> Option<Vec<u8>> {
    let bytes = encoded.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let value = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some(u32::from(b - b'A')),
            b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut decoded = Vec::with_capacity(bytes.len() / 4 * 3);
    for (index, quantum) in bytes.chunks(4).enumerate() {
        let last = index == bytes.len() / 4 - 1;
        let padding = quantum.iter().rev().take_while(|&&b| b == b'=').count();
        if padding > 2 || (padding > 0 && !last) {
            return None;
        }
        let mut bits = 0u32;
        for &b in &quantum[..4 - padding] {
            bits = bits << 6 | value(b)?;
        }
        bits <<= 6 * padding as u32;
        let produced = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
        decoded.extend_from_slice(&produced[..3 - padding]);
    }
    Some(decoded)
}

/// Valid IBAN (mod 97). Trailing groups are dropped until the checksum matches, since the
/// pattern can run into the following words.
pub(super) fn iban(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let mut candidate = &text[range.clone()];
    loop {
        let compact: String = candidate.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        if (15..=34).contains(&compact.chars().count()) && is_valid_iban(&compact) {
            return Some(range.start..range.start + candidate.len());
        }
        let last_space = candidate.rfind(' ')?;
        candidate = &candidate[..last_space];
    }
}

fn is_valid_iban(iban: &str) -> bool {
    if !iban.is_ascii() || iban.len() < 4 {
        return false;
    }
    let mut remainder: u32 = 0;
    for byte in iban[4..].bytes().chain(iban[..4].bytes()) {
        remainder = match byte {
            b'0'..=b'9' => (remainder * 10 + u32::from(byte - b'0')) % 97,
            // A–Z expand to two digits, A = 10 … Z = 35.
            b'A'..=b'Z' => (remainder * 100 + u32::from(byte - b'A') + 10) % 97,
            _ => return false,
        };
    }
    remainder == 1
}

/// 13–19 digit numbers that pass the Luhn check.
pub(super) fn payment_card(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let digits: Vec<u32> = text[range.clone()].chars().filter_map(digit_value).collect();
    let mut distinct = digits.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if !(13..=19).contains(&digits.len()) || distinct.len() <= 1 {
        return None;
    }
    // Luhn: double every second digit from the right.
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, &digit)| {
            if index % 2 == 0 {
                digit
            } else {
                let doubled = digit * 2;
                if doubled > 9 { doubled - 9 } else { doubled }
            }
        })
        .sum();
    sum.is_multiple_of(10).then_some(range)
}

/// Addresses `inet_pton` accepts, with at least three groups (skips times and short tokens).
pub(super) fn ipv6(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let candidate = &text[range.clone()];
    let groups = candidate.split(':').filter(|g| !g.is_empty()).count();
    (groups >= 3 && candidate.parse::<std::net::Ipv6Addr>().is_ok()).then_some(range)
}

/// 9–15 digits with plausible separators; rejects dates and bare long numbers.
pub(super) fn phone_number(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let candidate = &text[range.clone()];
    let digit_count = candidate.chars().filter(|&c| digit_value(c).is_some()).count();
    if !(9..=15).contains(&digit_count) {
        return None;
    }
    if candidate.matches('(').count() != candidate.matches(')').count() {
        return None;
    }
    if candidate.contains("  ") || candidate.contains("..") || candidate.contains("--") || CONTAINS_DATE.is_match(candidate) {
        return None;
    }
    let has_separators = candidate.chars().any(|c| digit_value(c).is_none());
    // A bare run of digits is only a phone number at typical lengths (e.g. 0612345678).
    (has_separators || (10..=12).contains(&digit_count)).then_some(range)
}

pub(super) fn hex_token(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let token = &text[range.clone()];
    if !token.chars().any(char::is_numeric) || !token.chars().any(char::is_alphabetic) {
        return None;
    }
    (class_transition_ratio(token) >= 0.25).then_some(range)
}

/// Mixed-case alphanumeric runs that look random rather than like words, paths, or identifiers.
pub(super) fn base64_token(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let token = &text[range.clone()];
    if !token.chars().any(char::is_uppercase) || !token.chars().any(char::is_lowercase) || !token.chars().any(char::is_numeric) {
        return None;
    }
    let slashes = token.matches('/').count();
    if slashes >= 3 && slashes as f64 / token.chars().count() as f64 >= 0.05 {
        return None;
    }
    if word_like_ratio(token) >= 0.7 {
        return None;
    }
    (class_transition_ratio(token) >= 0.3).then_some(range)
}

/// Share of lowercase letters that sit in runs of three or more. Close to 1 for camel-case
/// words, around 0.4 for random strings.
pub(super) fn word_like_ratio(token: &str) -> f64 {
    let mut lowercase = 0;
    let mut in_long_runs = 0;
    let mut run = 0;
    for c in token.chars() {
        if c.is_lowercase() {
            lowercase += 1;
            run += 1;
        } else {
            if run >= 3 {
                in_long_runs += run;
            }
            run = 0;
        }
    }
    if run >= 3 {
        in_long_runs += run;
    }
    if lowercase == 0 { 0.0 } else { f64::from(in_long_runs) / f64::from(lowercase) }
}

/// Share of adjacent characters that switch between uppercase, lowercase, digit and symbol.
pub(super) fn class_transition_ratio(token: &str) -> f64 {
    let class = |c: char| {
        if c.is_uppercase() {
            0
        } else if c.is_lowercase() {
            1
        } else if c.is_numeric() {
            2
        } else {
            3
        }
    };
    let classes: Vec<u8> = token.chars().map(class).collect();
    if classes.len() <= 1 {
        return 0.0;
    }
    let transitions = classes.windows(2).filter(|pair| pair[0] != pair[1]).count();
    transitions as f64 / (classes.len() - 1) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(f: fn(&str, Range<usize>) -> Option<Range<usize>>, text: &str) -> Option<String> {
        f(text, 0..text.len()).map(|r| text[r].to_owned())
    }

    #[test]
    fn base64_is_strict() {
        assert_eq!(base64_decode("dXNlcjpwYXNz").as_deref(), Some(&b"user:pass"[..]));
        assert_eq!(base64_decode("YQ==").as_deref(), Some(&b"a"[..]));
        assert!(base64_decode("YQ=").is_none() && base64_decode("Y===").is_none() && base64_decode("YQ==YQ==").is_none());
        assert!(base64_decode("dXNl*jpw").is_none());
        assert_eq!(whole(basic_credentials, "dXNlcjpwYXNz"), Some("dXNlcjpwYXNz".into()));
        // Padding dropped by recognition is put back.
        assert_eq!(whole(basic_credentials, "dXNlcjpwYXM"), Some("dXNlcjpwYXM".into()));
        assert_eq!(whole(basic_credentials, "aGVsbG8gd29ybGQ="), None);
    }

    #[test]
    fn urls_need_a_secret() {
        assert_eq!(whole(secret_url, "https://example.com/reset?token=abc123)."), Some("https://example.com/reset?token=abc123".into()));
        assert_eq!(whole(secret_url, "ftp://user:pass@host/file"), Some("ftp://user:pass@host/file".into()));
        assert_eq!(whole(secret_url, "https://example.com/docs?page=2"), None);
    }

    #[test]
    fn ibans_cards_and_addresses_are_checked() {
        assert_eq!(whole(iban, "FR76 3000 6000 0112 3456 7890 189 Paris"), Some("FR76 3000 6000 0112 3456 7890 189".into()));
        assert_eq!(whole(iban, "GB82 WEST 1234 5698 7654 32"), Some("GB82 WEST 1234 5698 7654 32".into()));
        assert_eq!(whole(iban, "FR76 3000 6000 0112 3456 7890 188"), None);
        assert!(whole(payment_card, "4111 1111 1111 1111").is_some());
        assert!(whole(payment_card, "4111 1111 1111 1112").is_none());
        assert!(whole(payment_card, "0000 0000 0000 0000").is_none());
        assert!(whole(ipv6, "2001:db8::8a2e:370:7334").is_some());
        assert!(whole(ipv6, "fe80::1:2").is_some());
        assert!(whole(ipv6, "fe80::1").is_none());
        assert!(whole(ipv6, "10:42:00").is_none());
        assert!(whole(ipv6, "1:2:3").is_none());
    }

    #[test]
    fn phone_numbers_exclude_dates_and_odd_runs() {
        assert!(whole(phone_number, "+33 6 12 34 56 78").is_some());
        assert!(whole(phone_number, "(415) 555-0132").is_some());
        assert!(whole(phone_number, "0612345678").is_some());
        assert!(whole(phone_number, "123456789").is_none());
        assert!(whole(phone_number, "2024-01-15 1234").is_none());
        assert!(whole(phone_number, "(415 555-0132").is_none());
        assert!(whole(phone_number, "06  12 34 56 78").is_none());
    }

    #[test]
    fn random_tokens_differ_from_words() {
        assert!(whole(hex_token, "9f86d081884c7d659a2feaa0c55ad015").is_some());
        assert!(whole(hex_token, "deadbeefdeadbeefdeadbeefdeadbeef").is_none());
        assert!(whole(base64_token, "aGVsbG8gd29ybGQgdGhpcyBpcyBh").is_some());
        assert!(whole(base64_token, "ThisIsAVeryLongCamelCaseName2").is_none());
        assert!(whole(base64_token, "abcdefghijklmnopqrstuvwxyz").is_none());
        assert!(word_like_ratio("abcDefg") > 0.99 && (word_like_ratio("abcDef") - 0.6).abs() < 1e-9 && word_like_ratio("ABC") == 0.0);
        assert!((class_transition_ratio("aA1") - 1.0).abs() < 1e-9);
    }
}
