//! The user's words and patterns (Settings ▸ Privacy ▸ Custom Rules), `CustomRuleDetector` and
//! `RegexGuard` of `TextDetectors.swift`.
//!
//! Fails closed: a pattern that can't be used, or doesn't finish in time, fails the scan, so
//! nothing a rule should hide is copied or left visible without the user knowing. Patterns run on
//! the `regex` crate (linear time) where Swift used ICU: lookarounds and backreferences aren't
//! accepted, and the time budgets are checked between matches.

use std::ops::Range;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use regex::{Regex, RegexBuilder};

use super::folded::{FoldedText, LineMatch, Whitespace};
use super::settings::{PrivacyStore, RuleMatcher, SMART_REDACTION};
use crate::cancel::Cancel;
use crate::redact::{DetectionError, RedactionKind, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanner};
use crate::text::TextDocument;

/// Why the custom rules couldn't check an image. Rule contents are never shown or logged, only
/// their names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomRuleFailure {
    /// A stored pattern isn't accepted anymore (an update made the checks stricter).
    InvalidPattern { rule_name: String },
    /// A pattern took longer than the line budget on a line, or the patterns together longer
    /// than the scan budget on the image.
    TooSlow { rule_name: String },
    /// Some stored rules couldn't be read: what they hide can't be found.
    UnreadableRules,
}

impl CustomRuleFailure {
    /// The localization key (English source text, `%@` for the rule's name) of the Pro table.
    pub fn localization_key(&self) -> &'static str {
        match self {
            CustomRuleFailure::InvalidPattern { rule_name } if rule_name.is_empty() => {
                "A custom rule’s pattern isn’t valid anymore. Fix it in Settings > Privacy."
            }
            CustomRuleFailure::InvalidPattern { .. } => "The pattern of the custom rule “%@” isn’t valid anymore. Fix it in Settings > Privacy.",
            CustomRuleFailure::TooSlow { rule_name } if rule_name.is_empty() => {
                "A custom rule took too long to check this image. Simplify its pattern in Settings > Privacy."
            }
            CustomRuleFailure::TooSlow { .. } => "The custom rule “%@” took too long to check this image. Simplify its pattern in Settings > Privacy.",
            CustomRuleFailure::UnreadableRules => "Some custom rules couldn’t be read. Check them in Settings > Privacy.",
        }
    }

    /// The English message, with the rule's name.
    pub fn description(&self) -> String {
        match self {
            CustomRuleFailure::InvalidPattern { rule_name } | CustomRuleFailure::TooSlow { rule_name } => {
                self.localization_key().replace("%@", rule_name)
            }
            CustomRuleFailure::UnreadableRules => self.localization_key().to_owned(),
        }
    }
}

/// The custom rules detector.
pub struct CustomRuleDetector {
    store: Arc<dyn PrivacyStore>,
    /// The longest a pattern may take on one reading of a line.
    pub line_budget: Duration,
    /// The longest all patterns together may take on one image.
    pub scan_budget: Duration,
}

impl CustomRuleDetector {
    pub const IDENTIFIER: &'static str = "pro.customRules";
    /// Longer lines are only matched on their beginning (characters).
    pub const MAXIMUM_LINE_LENGTH: usize = 500;
    pub const LINE_TIME_BUDGET: Duration = Duration::from_millis(50);
    pub const SCAN_TIME_BUDGET: Duration = Duration::from_millis(500);

    pub fn new(store: Arc<dyn PrivacyStore>) -> CustomRuleDetector {
        CustomRuleDetector { store, line_budget: Self::LINE_TIME_BUDGET, scan_budget: Self::SCAN_TIME_BUDGET }
    }

    /// The rules' proposals in `document`.
    pub fn proposals(&self, document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        let stored = self.store.stored_rules();
        if !stored.unreadable.is_empty() {
            return Err(DetectionError::CustomRules(CustomRuleFailure::UnreadableRules));
        }
        let rules: Vec<_> = stored.rules.into_iter().filter(|r| r.is_enabled).collect();
        if rules.is_empty() || document.is_empty() {
            return Ok(Vec::new());
        }
        let mut words: Vec<FoldedText> = Vec::new();
        let mut patterns: Vec<(String, Regex)> = Vec::new();
        for rule in rules {
            match rule.matcher {
                RuleMatcher::Words(list) => {
                    words.extend(list.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).map(|w| FoldedText::new(w, Whitespace::Collapse)));
                }
                RuleMatcher::Regex(pattern) => match RegexGuard::compile(&pattern) {
                    Ok(regex) => patterns.push((rule.name, regex)),
                    // Nothing to match yet (a rule being written).
                    Err(RegexProblem::Empty) => {}
                    Err(_) => return Err(DetectionError::CustomRules(CustomRuleFailure::InvalidPattern { rule_name: rule.name })),
                },
            }
        }
        let mut proposals = LineMatch::proposals(&words, document, RedactionKind::CustomRule, Self::IDENTIFIER, |_, _| true);
        proposals.extend(self.matches(&patterns, document, cancel)?);
        Ok(SensitiveContentScanner::merged(proposals))
    }

    fn matches(&self, patterns: &[(String, Regex)], document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if patterns.is_empty() {
            return Ok(Vec::new());
        }
        let deadline = Instant::now() + self.scan_budget;
        let mut proposals = Vec::new();
        for line in &document.lines {
            cancel.check()?;
            for (index, candidate) in line.candidates.iter().enumerate() {
                let end = candidate.string.char_indices().nth(Self::MAXIMUM_LINE_LENGTH).map_or(candidate.string.len(), |(offset, _)| offset);
                let string = &candidate.string[..end];
                for (name, regex) in patterns {
                    let budget = self.line_budget.min(deadline.saturating_duration_since(Instant::now()));
                    let ranges = if budget.is_zero() { None } else { CustomRuleDetector::ranges(regex, string, budget) };
                    let Some(ranges) = ranges else {
                        return Err(DetectionError::CustomRules(CustomRuleFailure::TooSlow { rule_name: name.clone() }));
                    };
                    for range in ranges {
                        let Some(rect) = LineMatch::area(&range, index, line, document.image_size) else { continue };
                        proposals.push(
                            RedactionProposal::new(RedactionKind::CustomRule, rect).with_detector(Self::IDENTIFIER).with_text(&string[range]),
                        );
                    }
                }
            }
        }
        Ok(proposals)
    }

    /// The non-empty matches of `regex` in `string` (bytes), or `None` if matching took longer
    /// than `budget`.
    pub fn ranges(regex: &Regex, string: &str, budget: Duration) -> Option<Vec<Range<usize>>> {
        let deadline = Instant::now() + budget;
        let mut ranges = Vec::new();
        for found in regex.find_iter(string) {
            if Instant::now() > deadline {
                return None;
            }
            if !found.is_empty() {
                ranges.push(found.range());
            }
        }
        (Instant::now() <= deadline).then_some(ranges)
    }
}

impl<I: ?Sized> SensitiveContentDetecting<I> for CustomRuleDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }

    fn detect(&self, _: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        // Unreadable rules fail the scan even without text, as in Swift.
        let empty = TextDocument::default();
        self.proposals(text.unwrap_or(&empty), cancel)
    }
}

/// Why a pattern is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegexProblem {
    Empty,
    TooLong,
    Invalid,
    NestedRepetition,
}

/// Checks user patterns before they run: patterns that could take exponential time on a
/// backtracking engine are refused, as in Swift (the stored rules stay valid in both apps).
pub struct RegexGuard;

/// A repeated group containing a repetition or an alternative: `(a+)+`, `(a|aa)*`, `(\w+\s?){2,}`.
static NESTED_REPETITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\((?:[^()\\]|\\.)*(?:[+*|]|\{\d+,?\d*\})(?:[^()\\]|\\.)*\)\s*(?:[+*]|\{\d+,\d*\})").expect("valid pattern")
});

impl RegexGuard {
    /// Characters.
    pub const MAXIMUM_PATTERN_LENGTH: usize = 256;

    /// The pattern compiled, ignoring case.
    pub fn compile(pattern: &str) -> Result<Regex, RegexProblem> {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return Err(RegexProblem::Empty);
        }
        if trimmed.chars().count() > Self::MAXIMUM_PATTERN_LENGTH {
            return Err(RegexProblem::TooLong);
        }
        if NESTED_REPETITION.is_match(trimmed) {
            return Err(RegexProblem::NestedRepetition);
        }
        RegexBuilder::new(trimmed).case_insensitive(true).size_limit(1 << 20).build().map_err(|_| RegexProblem::Invalid)
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
