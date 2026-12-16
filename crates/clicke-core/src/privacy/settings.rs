//! What Smart Redaction looks for, and the user's custom rules, as stored
//! (`ProPrivacySettings.swift`). Same preference keys and JSON as the Swift app.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::Value;

use crate::decode::{field, object};

/// The preference key of the settings (JSON data).
pub const SETTINGS_KEY: &str = "ProPrivacySettings";
/// The preference key of the custom rules (a JSON array of rules).
pub const RULES_KEY: &str = "ProRedactionRules";
/// The paid feature every privacy detector needs (`ProFeature.smartRedaction`).
pub const SMART_REDACTION: &str = "pro.smartRedaction";

/// What Smart Redaction looks for. Decoding is tolerant: missing or invalid fields fall back to
/// their defaults.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProPrivacySettings {
    pub detects_faces: bool,
    /// Postal addresses and phone numbers (data detectors).
    pub detects_addresses_and_phones: bool,
    /// QR codes and barcodes.
    pub detects_codes: bool,
    /// "Hide My Identity": the user's name, account name, computer name and home folder.
    pub hides_identity: bool,
    /// More words that identify the user (emails, handles…), hidden with the identity.
    pub identity_terms: Vec<String>,
    /// People's names found by language analysis. Off by default: on UI text it isn't precise enough.
    pub detects_person_names: bool,
}

impl Default for ProPrivacySettings {
    fn default() -> Self {
        ProPrivacySettings {
            detects_faces: true,
            detects_addresses_and_phones: true,
            detects_codes: true,
            hides_identity: true,
            identity_terms: Vec::new(),
            detects_person_names: false,
        }
    }
}

impl ProPrivacySettings {
    /// The settings stored as `bytes`; defaults for what's missing or unreadable.
    pub fn decode(bytes: &[u8]) -> ProPrivacySettings {
        let map = object(bytes);
        let defaults = ProPrivacySettings::default();
        ProPrivacySettings {
            detects_faces: field(&map, "detectsFaces", defaults.detects_faces),
            detects_addresses_and_phones: field(&map, "detectsAddressesAndPhones", defaults.detects_addresses_and_phones),
            detects_codes: field(&map, "detectsCodes", defaults.detects_codes),
            hides_identity: field(&map, "hidesIdentity", defaults.hides_identity),
            identity_terms: field(&map, "identityTerms", defaults.identity_terms),
            detects_person_names: field(&map, "detectsPersonNames", defaults.detects_person_names),
        }
    }

    pub fn encode(&self) -> Vec<u8> { serde_json::to_vec(self).unwrap_or_default() }
}

// MARK: - Custom Rules

/// How a rule matches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RuleMatcher {
    /// Whole words, ignoring case and accents.
    Words(Vec<String>),
    /// A regular expression, ignoring case.
    Regex(String),
}

/// Words or a pattern the user always wants hidden. Rule contents are user data: never logged.
/// Stored as Swift encodes it: `{"id": UUID, "name", "isEnabled", "matcher": {"words": {"_0": […]}}}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CustomRedactionRule {
    /// An uppercase UUID string.
    pub id: String,
    pub name: String,
    pub is_enabled: bool,
    pub matcher: RuleMatcher,
}

impl CustomRedactionRule {
    /// An enabled rule with a new identifier.
    pub fn new(name: impl Into<String>, matcher: RuleMatcher) -> CustomRedactionRule {
        CustomRedactionRule { id: new_uuid(), name: name.into(), is_enabled: true, matcher }
    }

    /// The rule decoded like Swift's synthesized `Decodable`: every field required, an id that
    /// is a UUID, exactly one known matcher.
    pub fn from_json(value: &Value) -> Option<CustomRedactionRule> {
        let rule = value.as_object()?;
        let id = parse_uuid(rule.get("id")?.as_str()?)?;
        let name = rule.get("name")?.as_str()?.to_owned();
        let is_enabled = rule.get("isEnabled")?.as_bool()?;
        let matcher = rule.get("matcher")?.as_object()?;
        let known: Vec<&String> = matcher.keys().filter(|k| *k == "words" || *k == "regex").collect();
        let [key] = known.as_slice() else { return None };
        let payload = matcher.get(key.as_str())?.as_object()?.get("_0")?;
        let matcher = if key.as_str() == "words" {
            RuleMatcher::Words(payload.as_array()?.iter().map(|w| w.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>()?)
        } else {
            RuleMatcher::Regex(payload.as_str()?.to_owned())
        };
        Some(CustomRedactionRule { id, name, is_enabled, matcher })
    }

    /// The JSON Swift writes for the rule (same keys, same order).
    pub fn to_json(&self) -> String {
        let quoted = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
        let matcher = match &self.matcher {
            RuleMatcher::Words(words) => format!("{{\"words\":{{\"_0\":{}}}}}", serde_json::to_string(words).unwrap_or_else(|_| "[]".into())),
            RuleMatcher::Regex(pattern) => format!("{{\"regex\":{{\"_0\":{}}}}}", quoted(pattern)),
        };
        format!("{{\"id\":{},\"name\":{},\"isEnabled\":{},\"matcher\":{}}}", quoted(&self.id), quoted(&self.name), self.is_enabled, matcher)
    }
}

/// A stored rule this version can't read: damaged, or written by a newer version. Kept as
/// stored, so saving the other rules doesn't drop it, until the user removes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UnreadableRedactionRule {
    /// Its name, when that part can still be read.
    pub name: Option<String>,
    /// The stored JSON value (keys sorted).
    pub json: Vec<u8>,
}

/// The custom rules as stored (a JSON array). Each rule is decoded on its own, so one that can't
/// be read doesn't take the others with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredRedactionRules {
    pub rules: Vec<CustomRedactionRule>,
    /// Rules that couldn't be read. Detectors that must not miss anything refuse to run then.
    pub unreadable: Vec<UnreadableRedactionRule>,
}

impl StoredRedactionRules {
    pub fn decode(bytes: &[u8]) -> StoredRedactionRules {
        let Ok(Value::Array(elements)) = serde_json::from_slice::<Value>(bytes) else {
            // Not a list at all: nothing to keep, but say a rule was lost.
            return StoredRedactionRules { rules: Vec::new(), unreadable: vec![UnreadableRedactionRule { name: None, json: b"null".to_vec() }] };
        };
        let mut stored = StoredRedactionRules::default();
        for element in &elements {
            match CustomRedactionRule::from_json(element) {
                Some(rule) => stored.rules.push(rule),
                None => stored.unreadable.push(UnreadableRedactionRule {
                    name: element.get("name").and_then(Value::as_str).map(str::to_owned),
                    json: sorted_json(element).into_bytes(),
                }),
            }
        }
        stored
    }

    /// The stored form: the rules, then the unreadable ones as they were.
    pub fn encode(&self) -> Vec<u8> {
        let mut elements: Vec<String> = self.rules.iter().map(CustomRedactionRule::to_json).collect();
        elements.extend(self.unreadable.iter().map(|u| String::from_utf8_lossy(&u.json).into_owned()));
        format!("[{}]", elements.join(",")).into_bytes()
    }

    /// The same storage with `rules` as its readable rules, keeping the unreadable ones.
    pub fn with_rules(&self, rules: Vec<CustomRedactionRule>) -> StoredRedactionRules {
        StoredRedactionRules { rules, unreadable: self.unreadable.clone() }
    }
}

/// `value` as JSON with object keys sorted (JSONSerialization's `.sortedKeys`).
fn sorted_json(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> =
                keys.into_iter().map(|k| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), sorted_json(&map[k]))).collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => format!("[{}]", items.iter().map(sorted_json).collect::<Vec<_>>().join(",")),
        other => serde_json::to_string(other).unwrap_or_else(|_| "null".into()),
    }
}

/// `text` as an uppercase UUID, if it is one (Foundation's `UUID(uuidString:)`).
fn parse_uuid(text: &str) -> Option<String> {
    let groups: Vec<&str> = text.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|g| g.len()).collect();
    (lengths == [8, 4, 4, 4, 12] && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))).then(|| text.to_ascii_uppercase())
}

/// A random (version 4) UUID, uppercase.
pub fn new_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut bytes = [0u8; 16];
    for (index, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        hasher.write_usize(index);
        if let Ok(elapsed) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            hasher.write_u128(elapsed.as_nanos());
        }
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

// MARK: - Store

/// Where the detectors read the settings and rules, at every scan (so a change applies to the
/// next one). The app's store reads the preferences (`clicke_mac::privacy_scan::PrefsPrivacyStore`).
pub trait PrivacyStore: Send + Sync {
    fn settings(&self) -> ProPrivacySettings;
    /// Every stored rule, readable or not.
    fn stored_rules(&self) -> StoredRedactionRules;
    /// The rules that can be read.
    fn rules(&self) -> Vec<CustomRedactionRule> { self.stored_rules().rules }
}

/// A store in memory, for tests and previews.
#[derive(Default)]
pub struct MemoryPrivacyStore {
    settings: Mutex<ProPrivacySettings>,
    rules: Mutex<StoredRedactionRules>,
}

impl MemoryPrivacyStore {
    pub fn new() -> Arc<MemoryPrivacyStore> { Arc::new(MemoryPrivacyStore::default()) }

    pub fn set_settings(&self, settings: ProPrivacySettings) { *self.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings; }

    pub fn set_stored_rules(&self, rules: StoredRedactionRules) { *self.rules.lock().unwrap_or_else(|e| e.into_inner()) = rules; }

    /// Sets the readable rules, keeping the unreadable ones.
    pub fn set_rules(&self, rules: Vec<CustomRedactionRule>) {
        let mut stored = self.rules.lock().unwrap_or_else(|e| e.into_inner());
        *stored = stored.with_rules(rules);
    }
}

impl PrivacyStore for MemoryPrivacyStore {
    fn settings(&self) -> ProPrivacySettings { self.settings.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    fn stored_rules(&self) -> StoredRedactionRules { self.rules.lock().unwrap_or_else(|e| e.into_inner()).clone() }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
