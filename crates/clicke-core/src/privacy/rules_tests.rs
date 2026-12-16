use super::*;
use crate::privacy::settings::{CustomRedactionRule, MemoryPrivacyStore, StoredRedactionRules};
use crate::redact::test_support::document;

fn detector(rules: Vec<CustomRedactionRule>) -> CustomRuleDetector {
    let store = MemoryPrivacyStore::new();
    store.set_rules(rules);
    CustomRuleDetector::new(store)
}

fn texts(proposals: &[RedactionProposal]) -> Vec<&str> { proposals.iter().filter_map(|p| p.matched_text.as_deref()).collect() }

#[test]
fn words_ignore_case_and_accents() {
    let detector = detector(vec![CustomRedactionRule::new("Clients", RuleMatcher::Words(vec!["Acmé".into(), "globex".into()]))]);
    let proposals = detector.proposals(&document(&["Contract with ACME and Globex", "Acmeville is not a client"]), &Cancel::never()).unwrap();
    let mut found = texts(&proposals);
    found.sort_unstable();
    assert_eq!(found, ["ACME", "Globex"]);
    assert!(proposals.iter().all(|p| p.kind == RedactionKind::CustomRule && p.detector_id == CustomRuleDetector::IDENTIFIER));
}

#[test]
fn regular_expressions_match_and_disabled_rules_dont() {
    let mut off = CustomRedactionRule::new("Off", RuleMatcher::Words(vec!["Fixed".into()]));
    off.is_enabled = false;
    let detector = detector(vec![CustomRedactionRule::new("Tickets", RuleMatcher::Regex(r"\bJIRA-\d{3,6}\b".into())), off]);
    let proposals = detector.proposals(&document(&["Fixed in jira-1234 and JIRA-99"]), &Cancel::never()).unwrap();
    assert_eq!(texts(&proposals), ["jira-1234"]);
}

#[test]
fn dangerous_patterns_are_refused() {
    assert_eq!(RegexGuard::compile("(a+)+$").err(), Some(RegexProblem::NestedRepetition));
    assert_eq!(RegexGuard::compile("(a|aa)*b").err(), Some(RegexProblem::NestedRepetition));
    assert_eq!(RegexGuard::compile(r"(\w+\s?){2,}").err(), Some(RegexProblem::NestedRepetition));
    assert_eq!(RegexGuard::compile("[").err(), Some(RegexProblem::Invalid));
    assert_eq!(RegexGuard::compile(&"a".repeat(300)).err(), Some(RegexProblem::TooLong));
    assert_eq!(RegexGuard::compile("  ").err(), Some(RegexProblem::Empty));
    assert!(RegexGuard::compile(r"\bJIRA-\d{3,6}\b").is_ok());
    assert!(RegexGuard::compile("(foo|bar)").is_ok());
    // ICU-only syntax isn't accepted by this engine.
    assert_eq!(RegexGuard::compile("(?<=x)y").err(), Some(RegexProblem::Invalid));
}

#[test]
fn slow_patterns_cant_run_away() {
    // Polynomial on a backtracking engine (Swift failed the scan as too slow); linear here, so
    // the scan finishes well within its budget and finds nothing.
    let detector = detector(vec![CustomRedactionRule::new("Slow", RuleMatcher::Regex("a*a*a*a*b".into()))]);
    let start = Instant::now();
    let proposals = detector.proposals(&document(&[&"a".repeat(2000)]), &Cancel::never()).unwrap();
    assert!(proposals.is_empty());
    assert!(start.elapsed() < Duration::from_millis(500));
}

#[test]
fn the_scan_has_a_total_time_budget() {
    let mut detector = detector(vec![CustomRedactionRule::new("Tickets", RuleMatcher::Regex(r"\bJIRA-\d+\b".into()))]);
    detector.scan_budget = Duration::ZERO;
    let result = detector.proposals(&document(&["Fixed in JIRA-12"]), &Cancel::never());
    assert_eq!(result, Err(DetectionError::CustomRules(CustomRuleFailure::TooSlow { rule_name: "Tickets".into() })));
}

#[test]
fn stored_patterns_that_no_longer_compile_fail_the_scan() {
    // Saved before the checks got stricter; an empty pattern is a rule being written.
    let failing = detector(vec![
        CustomRedactionRule::new("Draft", RuleMatcher::Regex("  ".into())),
        CustomRedactionRule::new("Nested", RuleMatcher::Regex("(a+)+$".into())),
    ]);
    let result = failing.proposals(&document(&["aaa"]), &Cancel::never());
    assert_eq!(result, Err(DetectionError::CustomRules(CustomRuleFailure::InvalidPattern { rule_name: "Nested".into() })));
    let draft = detector(vec![CustomRedactionRule::new("Draft", RuleMatcher::Regex(String::new()))]);
    assert!(draft.proposals(&document(&["aaa"]), &Cancel::never()).unwrap().is_empty());
    assert!(CustomRuleFailure::InvalidPattern { rule_name: "Nested".into() }.description().contains("“Nested”"));
}

#[test]
fn unreadable_rules_fail_the_scan_even_without_text() {
    let store = MemoryPrivacyStore::new();
    store.set_stored_rules(StoredRedactionRules::decode(b"not json"));
    let detector = CustomRuleDetector::new(store);
    let result = SensitiveContentDetecting::<()>::detect(&detector, &(), None, &Cancel::never());
    assert_eq!(result, Err(DetectionError::CustomRules(CustomRuleFailure::UnreadableRules)));
}

#[test]
fn failures_have_english_messages() {
    assert_eq!(
        CustomRuleFailure::TooSlow { rule_name: String::new() }.description(),
        "A custom rule took too long to check this image. Simplify its pattern in Settings > Privacy."
    );
    assert_eq!(
        CustomRuleFailure::TooSlow { rule_name: "Slow".into() }.description(),
        "The custom rule “Slow” took too long to check this image. Simplify its pattern in Settings > Privacy."
    );
    assert_eq!(CustomRuleFailure::UnreadableRules.description(), "Some custom rules couldn’t be read. Check them in Settings > Privacy.");
}

#[test]
fn long_lines_are_matched_on_their_beginning() {
    let detector = detector(vec![CustomRedactionRule::new("End", RuleMatcher::Regex("zz".into()))]);
    let line = format!("{}zz", "é".repeat(CustomRuleDetector::MAXIMUM_LINE_LENGTH));
    assert!(detector.proposals(&document(&[&line]), &Cancel::never()).unwrap().is_empty());
}
