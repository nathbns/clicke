//! The privacy options as Settings edits them (in memory), and how rules are described.

use std::sync::Arc;

use clicke_core::privacy::{CustomRedactionRule, MemoryPrivacyStore, PrivacyStore, ProPrivacySettings, RuleMatcher, UnreadableRedactionRule};
use rune::TextEdit;

use super::{Privacy, display_name, list, problem, summary};

fn options() -> (Privacy, Arc<MemoryPrivacyStore>) {
    let store = MemoryPrivacyStore::new();
    (Privacy::in_memory(store.clone()), store)
}

#[test]
fn a_new_user_finds_the_defaults() {
    let (privacy, _) = options();
    assert_eq!(privacy.settings, ProPrivacySettings::default());
    assert!(privacy.settings.detects_faces && privacy.settings.detects_codes && privacy.settings.hides_identity);
    assert!(!privacy.settings.detects_person_names);
    assert!(privacy.rules.is_empty() && privacy.unreadable.is_empty());
    assert!(privacy.selected().is_none());
}

#[test]
fn switches_are_saved_at_once() {
    let (mut privacy, store) = options();
    privacy.set_settings(|s| s.detects_person_names = true);
    assert!(store.settings().detects_person_names);
    privacy.set_settings(|s| s.detects_faces = false);
    assert!(!store.settings().detects_faces);
}

#[test]
fn also_hide_is_a_comma_separated_list() {
    let (mut privacy, store) = options();
    privacy.identity_field = TextEdit::new(" paul@example.com, @pdurand ,, ".to_string());
    privacy.identity_field_changed();
    assert_eq!(store.settings().identity_terms, ["paul@example.com", "@pdurand"]);
    assert_eq!(list(""), Vec::<String>::new());
}

#[test]
fn rules_are_added_edited_and_removed() {
    let (mut privacy, store) = options();
    privacy.add_rule();
    let id = privacy.selected_rule.clone().expect("the new rule is selected");
    assert_eq!(store.rules().len(), 1);
    assert_eq!(privacy.selected().map(|r| r.name.as_str()), Some("New Rule"));

    privacy.rule_name = TextEdit::new("Clients".to_string());
    privacy.rule_words = TextEdit::new("Acme, Globex,Initech".to_string());
    privacy.rule_fields_changed();
    let saved = &store.rules()[0];
    assert_eq!(saved.name, "Clients");
    assert_eq!(saved.matcher, RuleMatcher::Words(vec!["Acme".into(), "Globex".into(), "Initech".into()]));
    assert_eq!(summary(saved), "Acme, Globex, or Initech");

    // A regular expression starts empty; switching back gives empty words.
    privacy.set_selected_matches_regex(true);
    assert_eq!(store.rules()[0].matcher, RuleMatcher::Regex(String::new()));
    privacy.rule_pattern = TextEdit::new(r"\bJIRA-\d{3,6}\b".to_string());
    privacy.rule_fields_changed();
    assert_eq!(summary(&store.rules()[0]), r"/\bJIRA-\d{3,6}\b/");

    privacy.update_rule(&id, |r| r.is_enabled = false);
    assert!(!store.rules()[0].is_enabled);

    privacy.remove_selected_rule();
    assert!(store.rules().is_empty());
    assert!(privacy.selected_rule.is_none());
}

#[test]
fn unreadable_rules_stay_until_removed() {
    let store = MemoryPrivacyStore::new();
    let unreadable = UnreadableRedactionRule { name: Some("Old rule".into()), json: br#"{"name":"Old rule"}"#.to_vec() };
    store.set_stored_rules(clicke_core::privacy::StoredRedactionRules { rules: Vec::new(), unreadable: vec![unreadable.clone()] });
    let mut privacy = Privacy::in_memory(store.clone());
    assert_eq!(privacy.unreadable, [unreadable.clone()]);

    // Saving the other rules keeps it.
    privacy.add_rule();
    assert_eq!(store.stored_rules().unreadable, [unreadable]);
    privacy.remove_unreadable(0);
    assert!(store.stored_rules().unreadable.is_empty());
    assert_eq!(store.rules().len(), 1);
}

#[test]
fn patterns_that_cant_be_used_are_explained() {
    let rule = |pattern: &str| CustomRedactionRule::new("Rule", RuleMatcher::Regex(pattern.into()));
    assert_eq!(problem(&rule("")), None);
    assert_eq!(problem(&rule(r"JIRA-\d+")), None);
    assert_eq!(problem(&CustomRedactionRule::new("Words", RuleMatcher::Words(vec!["(".into()]))), None);
    assert_eq!(problem(&rule("(")).as_deref(), Some("This isn’t a valid regular expression."));
    assert_eq!(problem(&rule(&"a".repeat(300))).as_deref(), Some("This pattern is too long (256 characters at most)."));
    assert_eq!(
        problem(&rule("(a+)+b")).as_deref(),
        Some("Patterns can’t repeat a group that itself repeats or has alternatives: it could take too long.")
    );
}

#[test]
fn names_and_lists() {
    assert_eq!(display_name(Some("Clients")), "Clients");
    assert_eq!(display_name(Some("")), "Unnamed rule");
    assert_eq!(display_name(None), "Unnamed rule");
    let parts = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(super::and_list(&parts(&["Paul Durand"])), "Paul Durand");
    assert_eq!(super::and_list(&parts(&["Paul Durand", "paul"])), "Paul Durand & paul");
    assert_eq!(super::and_list(&parts(&["Paul Durand", "paul", "Paul’s Mac"])), "Paul Durand, paul, & Paul’s Mac");
}
