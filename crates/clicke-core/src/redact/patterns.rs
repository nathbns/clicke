//! Matches text against patterns for personal data and secrets (`SensitiveTextPatterns.swift`).
//!
//! Pure string logic, safe from any thread. The ICU patterns are kept as they are; their
//! lookarounds run through `lookaround::Pattern` (same results with the `regex` crate). Ranges
//! are byte ranges of the text given.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::kind::SensitiveTextKind;
use super::lookaround::Pattern;
use super::validators;

/// A sensitive substring of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternMatch {
    pub kind: SensitiveTextKind,
    /// Bytes of the text that was searched.
    pub range: Range<usize>,
}

/// The free detector's patterns (Clické 2.0).
pub struct SensitiveTextPatterns;

type Refine = fn(&str, Range<usize>) -> Option<Range<usize>>;

struct Rule {
    kind: SensitiveTextKind,
    pattern: Pattern,
    /// Group holding the sensitive part (0 for the whole match).
    group: usize,
    refine: Option<Refine>,
}

/// Where the parts of a rule go: what must not come before, the pattern, what the negative
/// lookahead at its end allows (see `lookaround`).
struct Spec<'a> {
    behind: Option<&'a str>,
    body: &'a str,
    ahead: Option<&'a str>,
    case_insensitive: bool,
}

fn rule(kind: SensitiveTextKind, spec: Spec<'_>, group: usize, refine: Option<Refine>) -> Rule {
    Rule { kind, pattern: Pattern::new(spec.behind, spec.body, spec.ahead, spec.case_insensitive), group, refine }
}

fn plain(body: &str) -> Spec<'_> { Spec { behind: None, body, ahead: None, case_insensitive: false } }

/// Keywords whose value is a secret, as in `password: …` or `DB_PASSWORD=…`. ICU's last
/// alternative is `(?<=_)pass`; `_pass` is equivalent here: the `_` is always reachable by the
/// `[A-Z0-9_]*` before it, and no other keyword starts with `_`, so both forms find the same
/// values (see the tests).
const SECRET_KEYWORDS: &str = r"password|passwd|passphrase|passcode|pwd|secret|token|credentials?|api[_\-]?key|access[_\-]?key|secret[_\-]?key|auth[_\-]?key|client[_\-]?secret|private[_\-]?key|_pass";

/// Ordered by priority: when matches overlap, the earlier rule names the result.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    use SensitiveTextKind::*;
    let alnum = Some("[A-Za-z0-9]");
    let secret_assignment = format!(r#"[A-Z0-9_]*(?:{SECRET_KEYWORDS})["']?\s*[:=]+>?\s*["']?([^\s"',;]{{4,}})"#);
    vec![
        // Private key blocks (the body is found line by line by `SensitiveTextDetector`).
        rule(AccessToken, plain(r"-{2,}\s*BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?\s*-{2,}"), 0, None),
        // URLs carrying credentials or secrets in their query.
        rule(
            SecretUrl,
            Spec { case_insensitive: true, ..plain(r#"\b(?:https?|ftp|wss?)://[^\s"'<>]+"#) },
            0,
            Some(validators::secret_url),
        ),
        // Starts only where the local part starts, so a long run without "@" is read once (linear).
        rule(
            Email,
            Spec {
                behind: Some(r"[A-Z0-9._%+\-]"),
                case_insensitive: true,
                ..plain(r"[A-Z0-9._%+\-]+@[A-Z0-9\-]+(?:\.[A-Z0-9\-]+)*\.[A-Z]{2,24}\b")
            },
            0,
            None,
        ),
        // JSON Web Tokens.
        rule(AccessToken, plain(r"\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}"), 0, None),
        // Well-known API key formats: OpenAI/Anthropic, GitHub, Slack, AWS, Google, Stripe, GitLab, npm, Hugging Face.
        rule(
            AccessToken,
            Spec {
                behind: alnum,
                ..plain(
                    r"(?:sk-[A-Za-z0-9_\-]{20,}|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|xox[abposr]-[A-Za-z0-9\-]{10,}|(?:AKIA|ASIA)[A-Z0-9]{16}|AIza[0-9A-Za-z_\-]{35}|[rsp]k_(?:live|test)_[A-Za-z0-9]{16,}|glpat-[A-Za-z0-9_\-]{20,}|npm_[A-Za-z0-9]{36}|hf_[A-Za-z0-9]{30,})",
                )
            },
            0,
            None,
        ),
        // HTTP credentials: only the credential is hidden.
        rule(
            AccessToken,
            Spec {
                behind: alnum,
                case_insensitive: true,
                ..plain(
                    r#"(?:proxy-)?authorization["']?\s*[:=]\s*["']?(?:(?:basic|bearer|digest|negotiate|ntlm|token|apikey|aws4-hmac-sha256)\s+)?([^\s"',;]{6,})"#,
                )
            },
            1,
            None,
        ),
        rule(AccessToken, Spec { behind: alnum, case_insensitive: true, ..plain(r"bearer\s+([A-Za-z0-9\-._~+/]{16,}=*)") }, 1, None),
        rule(
            AccessToken,
            Spec { behind: alnum, ahead: Some(r"\z|[^A-Za-z0-9+/=]"), case_insensitive: true, body: r"basic\s+([A-Za-z0-9+/]{4,}={0,2})" },
            1,
            Some(validators::basic_credentials),
        ),
        // "password: <value>", "DB_PASSWORD=<value>", "GITHUB_TOKEN=<value>": only the value is hidden.
        rule(AccessToken, Spec { behind: alnum, case_insensitive: true, ..plain(&secret_assignment) }, 1, None),
        rule(Iban, plain(r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]){11,30}\b"), 0, Some(validators::iban)),
        rule(
            PaymentCard,
            Spec { behind: Some(r"\d"), ahead: Some(r"\z|\D"), ..plain(r"(?:\d[ \-]?){12,18}\d") },
            0,
            Some(validators::payment_card),
        ),
        rule(
            IpAddress,
            Spec {
                behind: Some(r"[\d.]"),
                ahead: Some(r"\z|[^.\d]|\.\z|\.\D"),
                ..plain(r"(?:(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.){3}(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?:/\d{1,2}|:\d{1,5})?")
            },
            0,
            None,
        ),
        rule(
            IpAddress,
            Spec { behind: Some("[0-9A-Za-z:]"), ahead: Some(r"\z|[^0-9A-Za-z:]"), ..plain(r"(?:[0-9A-Fa-f]{0,4}:){2,7}[0-9A-Fa-f]{0,4}") },
            0,
            Some(validators::ipv6),
        ),
        rule(
            PhoneNumber,
            Spec { behind: Some(r"[\w+(]"), ahead: Some(r"\z|[^\w)]"), ..plain(r"(?:\+|\()?\d[\d \-.()]{6,22}\d") },
            0,
            Some(validators::phone_number),
        ),
        // Long random-looking hex and base64 runs (hashes, keys, session IDs).
        rule(
            AccessToken,
            Spec { behind: Some("[0-9A-Za-z]"), ahead: Some(r"\z|[^0-9A-Za-z]"), ..plain(r"[0-9A-Fa-f]{24,}") },
            0,
            Some(validators::hex_token),
        ),
        rule(
            AccessToken,
            Spec { behind: Some(r"[A-Za-z0-9+/_\-]"), ahead: Some(r"\z|[^A-Za-z0-9+/_=\-]"), ..plain(r"[A-Za-z0-9+/_\-]{24,}={0,2}") },
            0,
            Some(validators::base64_token),
        ),
    ]
});

static PRIVATE_KEY_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-{2,}\s*BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?\s*-{2,}").expect("valid pattern"));
static PRIVATE_KEY_FOOTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"-{2,}\s*END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?\s*-{2,}").expect("valid pattern"));
/// Base64 lines (text recognition may split them with spaces) and PEM headers. ICU's `.` stops
/// at any line break, and `$` matches at the end (the trailing `\s*` takes a final line break).
static PRIVATE_KEY_BODY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:[A-Za-z0-9+/=][A-Za-z0-9+/= ]{3,}|(?:Proc-Type|DEK-Info|Comment|Version|Hash):[^\n\r\u{85}\u{2028}\u{2029}]*)\s*\z")
        .expect("valid pattern")
});

fn is_base64_line_character(c: char) -> bool { c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | ' ') }

impl SensitiveTextPatterns {
    /// The sensitive substrings of `text`, sorted, overlapping matches merged.
    ///
    /// Look-alike characters (Cyrillic "о", fullwidth "＠", typographic dashes…) are matched as
    /// their ASCII counterparts; the ranges still refer to `text`.
    pub fn matches(text: &str) -> Vec<PatternMatch> {
        let Some(folded) = SensitiveTextPatterns::folding_confusables(text) else {
            return raw_matches(text);
        };
        // Folding replaces characters one for one, so character offsets carry over.
        let original: Vec<usize> = text.char_indices().map(|(offset, _)| offset).chain(std::iter::once(text.len())).collect();
        let folded_starts: Vec<usize> = folded.char_indices().map(|(offset, _)| offset).chain(std::iter::once(folded.len())).collect();
        let to_original = |offset: usize| original[folded_starts.partition_point(|&start| start < offset)];
        raw_matches(&folded)
            .into_iter()
            .map(|m| PatternMatch { kind: m.kind, range: to_original(m.range.start)..to_original(m.range.end) })
            .collect()
    }

    /// Whether `text` opens a private key block (`-----BEGIN … PRIVATE KEY-----`).
    pub fn is_private_key_header(text: &str) -> bool { PRIVATE_KEY_HEADER.is_match(&folded_or_same(text)) }

    /// Whether `text` closes a private key block (`-----END … PRIVATE KEY-----`).
    pub fn is_private_key_footer(text: &str) -> bool { PRIVATE_KEY_FOOTER.is_match(&folded_or_same(text)) }

    /// Whether `text` can be a line inside a private key block: base64 data, or a PEM header
    /// such as `Proc-Type:`.
    pub fn is_private_key_body(text: &str) -> bool {
        let folded = folded_or_same(text);
        if PRIVATE_KEY_BODY.is_match(&folded) {
            return true;
        }
        // Text recognition can misread a few characters of a long base64 line.
        let line = super::chars::trim_horizontal(&folded);
        let count = line.chars().count();
        let misread = line.chars().filter(|&c| !is_base64_line_character(c)).count();
        count >= 16 && misread <= (count / 20).max(1)
    }

    /// `text` with look-alike characters replaced by their ASCII counterparts, character for
    /// character, or `None` when there is nothing to replace.
    pub fn folding_confusables(text: &str) -> Option<String> {
        if text.is_ascii() {
            return None;
        }
        let mut changed = false;
        let folded: String = text
            .chars()
            .map(|c| match ascii_look_alike(c) {
                Some(replacement) => {
                    changed = true;
                    replacement
                }
                None => c,
            })
            .collect();
        changed.then_some(folded)
    }
}

fn folded_or_same(text: &str) -> std::borrow::Cow<'_, str> {
    SensitiveTextPatterns::folding_confusables(text).map_or(std::borrow::Cow::Borrowed(text), std::borrow::Cow::Owned)
}

/// Matches `text` as is, without folding look-alike characters.
fn raw_matches(text: &str) -> Vec<PatternMatch> {
    let mut found: Vec<(usize, PatternMatch)> = Vec::new();
    for (priority, rule) in RULES.iter().enumerate() {
        for m in rule.pattern.matches(text) {
            let Some(range) = m.group(rule.group) else { continue };
            let refined = match rule.refine {
                Some(refine) => refine(text, range),
                None => Some(range),
            };
            if let Some(refined) = refined.filter(|r| !r.is_empty()) {
                found.push((priority, PatternMatch { kind: rule.kind, range: refined }));
            }
        }
    }
    merged(found)
}

/// Sorts matches and merges overlapping ones, keeping the highest-priority kind.
fn merged(mut found: Vec<(usize, PatternMatch)>) -> Vec<PatternMatch> {
    found.sort_by_key(|(_, m)| m.range.start);
    let mut result: Vec<(usize, PatternMatch)> = Vec::new();
    for item in found {
        match result.last_mut() {
            Some(last) if item.1.range.start < last.1.range.end => {
                let range = last.1.range.start..last.1.range.end.max(item.1.range.end);
                let (priority, kind) = if item.0 < last.0 { (item.0, item.1.kind) } else { (last.0, last.1.kind) };
                *last = (priority, PatternMatch { kind, range });
            }
            _ => result.push(item),
        }
    }
    result.into_iter().map(|(_, m)| m).collect()
}

// MARK: - Look-Alike Characters

/// Characters from other scripts that render like ASCII letters and symbols.
const LOOK_ALIKES: &[(&str, &str)] = &[
    // Cyrillic
    ("аеорсхуіјѕԁһԛԝӏк", "aeopcxyijsdhqwlk"),
    ("АВЕКМНОРСТХУІЈЅԚԜӀҮЗ", "ABEKMHOPCTXYIJSQWIY3"),
    // Greek
    ("αοριυνκϲϳ", "aopiuvkcj"),
    ("ΑΒΕΖΗΙΚΜΝΟΡΤΥΧϹ", "ABEZHIKMNOPTYXC"),
    // Armenian and Latin variants; "Ø" is how slashed zeros of code fonts are read.
    ("օսոɑɡıȷØø", "ounagij0o"),
    // Punctuation
    ("‐‑‒–—―−﹘﹣", "---------"),
    ("‘’‚‛′", "'''''"),
    ("“”„‟″", "\"\"\"\"\""),
    ("∕⁄", "//"),
    ("∶꞉ː", ":::"),
];

/// The ASCII character `c` looks like, if any: cross-script look-alikes, then compatibility
/// forms such as fullwidth or mathematical letters (NFKC to one ASCII character).
pub(crate) fn ascii_look_alike(c: char) -> Option<char> {
    if c.is_ascii() {
        return None;
    }
    for (sources, targets) in LOOK_ALIKES {
        if let Some(index) = sources.chars().position(|s| s == c) {
            return targets.chars().nth(index);
        }
    }
    let mut compatible = std::iter::once(c).nfkc();
    match (compatible.next(), compatible.next()) {
        (Some(only), None) if only.is_ascii() => Some(only),
        _ => None,
    }
}

#[cfg(test)]
#[path = "patterns_tests.rs"]
mod tests;
