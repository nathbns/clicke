use super::*;

fn clients() -> CustomRedactionRule {
    CustomRedactionRule {
        id: "6F0B6E86-3B0B-4C51-9C55-3D5A7F3B8D21".into(),
        name: "Clients".into(),
        is_enabled: true,
        matcher: RuleMatcher::Words(vec!["Acme".into()]),
    }
}

fn tickets() -> CustomRedactionRule {
    CustomRedactionRule {
        id: "0E1E9A43-5C8D-4B8B-A0E4-2F3B66B2C1AA".into(),
        name: "Tickets".into(),
        is_enabled: true,
        matcher: RuleMatcher::Regex(r"JIRA-\d+".into()),
    }
}

/// A stored list with a rule from the future (unknown matcher) and a value that isn't a rule.
fn mixed_data() -> Vec<u8> {
    format!(
        r#"[{}, {{"id": "{}", "name": "From the Future", "isEnabled": true, "matcher": {{"semantic": {{"_0": "invoices"}}}}}}, 42]"#,
        clients().to_json(),
        new_uuid()
    )
    .into_bytes()
}

#[test]
fn settings_decode_tolerantly() {
    let empty = ProPrivacySettings::decode(b"{}");
    assert_eq!(empty, ProPrivacySettings::default());
    assert!(!empty.detects_person_names);
    let partial = ProPrivacySettings::decode(br#"{"detectsFaces": false, "detectsCodes": "nonsense", "copyForAI": {"layout": "singleItem"}}"#);
    assert!(!partial.detects_faces);
    assert!(partial.detects_codes);
    assert_eq!(ProPrivacySettings::decode(b"not json"), ProPrivacySettings::default());
    assert_eq!(ProPrivacySettings::decode(br#"{"identityTerms": ["a", 2]}"#).identity_terms, Vec::<String>::new());
}

#[test]
fn settings_keep_the_swift_keys() {
    let settings = ProPrivacySettings { identity_terms: vec!["@me".into()], detects_person_names: true, ..ProPrivacySettings::default() };
    let json: Value = serde_json::from_slice(&settings.encode()).unwrap();
    let mut keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["detectsAddressesAndPhones", "detectsCodes", "detectsFaces", "detectsPersonNames", "hidesIdentity", "identityTerms"]);
    assert_eq!(ProPrivacySettings::decode(&settings.encode()), settings);
}

#[test]
fn rules_are_stored_as_swift_encodes_them() {
    assert_eq!(
        clients().to_json(),
        r#"{"id":"6F0B6E86-3B0B-4C51-9C55-3D5A7F3B8D21","name":"Clients","isEnabled":true,"matcher":{"words":{"_0":["Acme"]}}}"#
    );
    assert_eq!(tickets().to_json(), r#"{"id":"0E1E9A43-5C8D-4B8B-A0E4-2F3B66B2C1AA","name":"Tickets","isEnabled":true,"matcher":{"regex":{"_0":"JIRA-\\d+"}}}"#);
    // As Swift's JSONEncoder writes it (slashes escaped, lowercase UUID read as uppercase).
    let swift = br#"[{"id":"6f0b6e86-3b0b-4c51-9c55-3d5a7f3b8d21","name":"Clients","isEnabled":true,"matcher":{"words":{"_0":["Acme"]}}},{"isEnabled":false,"name":"a\/b","id":"0E1E9A43-5C8D-4B8B-A0E4-2F3B66B2C1AA","matcher":{"regex":{"_0":"a\/b"}}}]"#;
    let stored = StoredRedactionRules::decode(swift);
    assert_eq!(stored.rules[0], clients());
    assert_eq!(stored.rules[1].name, "a/b");
    assert!(!stored.rules[1].is_enabled);
    assert!(stored.unreadable.is_empty());
}

#[test]
fn the_format_is_unchanged() {
    let rules = vec![clients(), tickets()];
    let stored = StoredRedactionRules { rules: rules.clone(), unreadable: Vec::new() };
    assert_eq!(StoredRedactionRules::decode(&stored.encode()).rules, rules);
}

#[test]
fn each_rule_is_decoded_on_its_own() {
    let stored = StoredRedactionRules::decode(&mixed_data());
    assert_eq!(stored.rules, [clients()]);
    let names: Vec<Option<&str>> = stored.unreadable.iter().map(|u| u.name.as_deref()).collect();
    assert_eq!(names, [Some("From the Future"), None]);
    assert_eq!(stored.unreadable[1].json, b"42");
}

#[test]
fn unreadable_rules_are_kept_when_saving() {
    let stored = StoredRedactionRules::decode(&mixed_data());
    assert_eq!(StoredRedactionRules::decode(&stored.encode()), stored);
}

#[test]
fn a_damaged_list_is_reported_as_unreadable() {
    let stored = StoredRedactionRules::decode(b"not json");
    assert!(stored.rules.is_empty());
    assert_eq!(stored.unreadable.len(), 1);
    assert_eq!(StoredRedactionRules::decode(br#"{"rules": []}"#).unreadable.len(), 1);
}

#[test]
fn strict_rule_decoding() {
    let decode = |json: &str| CustomRedactionRule::from_json(&serde_json::from_str(json).unwrap());
    let id = "6F0B6E86-3B0B-4C51-9C55-3D5A7F3B8D21";
    assert!(decode(&format!(r#"{{"id":"{id}","name":"x","isEnabled":true,"matcher":{{"regex":{{"_0":"a"}}}},"extra":1}}"#)).is_some());
    assert!(decode(&format!(r#"{{"id":"{id}","name":"x","matcher":{{"regex":{{"_0":"a"}}}}}}"#)).is_none());
    assert!(decode(r#"{"id":"nope","name":"x","isEnabled":true,"matcher":{"regex":{"_0":"a"}}}"#).is_none());
    assert!(decode(&format!(r#"{{"id":"{id}","name":"x","isEnabled":true,"matcher":{{"regex":{{"_0":"a"}},"words":{{"_0":[]}}}}}}"#)).is_none());
    assert!(decode(&format!(r#"{{"id":"{id}","name":"x","isEnabled":1,"matcher":{{"regex":{{"_0":"a"}}}}}}"#)).is_none());
    assert!(decode(&format!(r#"{{"id":"{id}","name":"x","isEnabled":true,"matcher":{{"words":{{"_0":["a",1]}}}}}}"#)).is_none());
}

#[test]
fn setting_the_rules_keeps_the_unreadable_ones() {
    let store = MemoryPrivacyStore::new();
    store.set_stored_rules(StoredRedactionRules::decode(&mixed_data()));
    store.set_rules(vec![tickets()]);
    assert_eq!(store.rules(), [tickets()]);
    assert_eq!(store.stored_rules().unreadable.len(), 2);
}

#[test]
fn new_rules_get_distinct_version_4_ids() {
    let a = CustomRedactionRule::new("A", RuleMatcher::Words(vec![]));
    let b = CustomRedactionRule::new("B", RuleMatcher::Words(vec![]));
    assert_ne!(a.id, b.id);
    assert_eq!(parse_uuid(&a.id).as_deref(), Some(a.id.as_str()));
    assert_eq!(&a.id[14..15], "4");
    assert!(a.is_enabled);
}
