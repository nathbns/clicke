//! Smart Redaction (`ProPrivacy.swift`): the privacy check (every detector on an image, on this
//! Mac: `PrivacyScanner.swift`) and its options in Settings ▸ General ▸ Advanced
//! (`ProPrivacySettingsView.swift`): the detectors, the identity to hide, the custom rules.
//! The options are saved under the Swift app's keys (`ProPrivacySettings`, `ProRedactionRules`);
//! the detectors read them each time they run.
//!
//! Where the check runs, as in the Swift app: Redact's Find Sensitive Information ([`scan`],
//! every detector, full options), and the post composer before posting ([`check`], quick
//! options; the composer arrives with Posts). Copy, Save, Share and Export don't run it, and the
//! capture preview shows no privacy strip. [`text`] names what it found.
//!
//! Not ported: `FloatingPanel` (no feature shows one in the Swift app anymore), the locked
//! section (every feature is unlocked once the app is), and the detectors' prewarm, already
//! started at launch by the tools (`vision::prewarm_barcodes`).

mod scenes;
mod settings_ui;
#[cfg(test)]
mod tests;
pub mod text;

use std::cell::OnceCell;
use std::sync::Arc;
use std::time::Instant;

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::privacy::{
    CustomRedactionRule, MemoryPrivacyStore, PrivacyReport, PrivacyStore, ProPrivacySettings, RegexGuard, RegexProblem, RuleMatcher, StoredRedactionRules,
    UnreadableRedactionRule,
};
use clicke_core::redact::{DetectionError, SensitiveContentScanOptions};
use clicke_mac::privacy_scan::{PrefsPrivacyStore, PrivacyDetectors};
use rune::{TextEdit, Tx};

use crate::app::Clicke;
use crate::i18n::{is_french, tr_pro};

pub use scenes::SCENES;
pub use settings_ui::sections as settings_sections;

// MARK: - Privacy check

/// Checks `image` for sensitive content with every detector: the free patterns, and Smart
/// Redaction's as Settings set them up (the paid app has them all once it's unlocked).
/// Blocking: call it off the UI thread. Logs counts and timings only, never what was found.
pub fn scan(image: &Bitmap, options: SensitiveContentScanOptions, cancel: &Cancel) -> Result<PrivacyReport, DetectionError> {
    let start = Instant::now();
    let detectors = PrivacyDetectors::new(Arc::new(PrefsPrivacyStore));
    let report = detectors.scan(image, |_| true, None, options, cancel)?;
    eprintln!("clické: privacy check found {} items in {} ms", report.total(), start.elapsed().as_millis());
    Ok(report)
}

/// [`scan`] off the UI thread (in place in headless runs), then `done` on the UI thread.
/// `cancel` stops it early (`done` then gets `DetectionError::Cancelled`).
#[allow(dead_code)] // For the composer's privacy check (`ComposerDependencies.sensitiveAreas`), not ported yet.
pub fn check(
    s: &mut Clicke,
    image: Bitmap,
    options: SensitiveContentScanOptions,
    cancel: Cancel,
    done: impl FnOnce(&mut Clicke, Result<PrivacyReport, DetectionError>, &mut Tx) + Send + 'static,
    tx: &mut Tx,
) {
    match crate::editor::worker_handle(s).cloned() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke-privacy-check", move || {
                let result = scan(&image, options, &cancel);
                handle.update(move |s, tx| done(s, result, tx));
            });
        }
        None => {
            let result = scan(&image, options, &cancel);
            done(s, result, tx);
        }
    }
}

// MARK: - Options

/// Where the options are saved: the preferences, or memory (tests).
enum Store {
    Prefs,
    Memory(Arc<MemoryPrivacyStore>),
}

impl Store {
    fn settings(&self) -> ProPrivacySettings {
        match self {
            Store::Prefs => PrefsPrivacyStore.settings(),
            Store::Memory(m) => m.settings(),
        }
    }

    fn stored_rules(&self) -> StoredRedactionRules {
        match self {
            Store::Prefs => PrefsPrivacyStore.stored_rules(),
            Store::Memory(m) => m.stored_rules(),
        }
    }

    fn save_settings(&self, settings: &ProPrivacySettings) {
        match self {
            Store::Prefs => PrefsPrivacyStore.set_settings(settings),
            Store::Memory(m) => m.set_settings(settings.clone()),
        }
    }

    fn save_rules(&self, rules: &StoredRedactionRules) {
        match self {
            Store::Prefs => PrefsPrivacyStore.set_stored_rules(rules),
            Store::Memory(m) => m.set_stored_rules(rules.clone()),
        }
    }
}

/// The privacy options as Settings edits them (`ProPrivacySettingsModel`), `s.privacy`.
pub struct Privacy {
    store: Store,
    pub settings: ProPrivacySettings,
    pub rules: Vec<CustomRedactionRule>,
    /// Stored rules this version can't read, shown so the user can remove them.
    pub unreadable: Vec<UnreadableRedactionRule>,
    /// The rule being edited.
    pub selected_rule: Option<String>,
    /// "Also hide": edited as typed, the list is parsed from it.
    pub identity_field: TextEdit,
    /// The selected rule's name, words and pattern, edited as typed.
    pub rule_name: TextEdit,
    pub rule_words: TextEdit,
    pub rule_pattern: TextEdit,
    /// This Mac's identity ("Paul Durand, paul, & Paul’s MacBook"), shown so the user knows
    /// what is hidden. Read when Settings first shows it, not at launch.
    identity_summary: OnceCell<String>,
}

impl Default for Privacy {
    /// The options saved in the preferences.
    fn default() -> Privacy { Privacy::new(Store::Prefs) }
}

impl Privacy {
    fn new(store: Store) -> Privacy {
        let settings = store.settings();
        let stored = store.stored_rules();
        Privacy {
            identity_field: TextEdit::new(settings.identity_terms.join(", ")),
            settings,
            rules: stored.rules,
            unreadable: stored.unreadable,
            selected_rule: None,
            rule_name: TextEdit::default(),
            rule_words: TextEdit::default(),
            rule_pattern: TextEdit::default(),
            identity_summary: OnceCell::new(),
            store,
        }
    }

    /// This Mac's identity: the user's full name, account name and computer name.
    pub fn identity_summary(&self) -> &str {
        self.identity_summary.get_or_init(|| {
            let identity = clicke_mac::privacy_scan::current_identity(&ProPrivacySettings::default());
            let parts: Vec<String> = [identity.full_name, identity.account_name, identity.computer_name].into_iter().flatten().filter(|p| !p.is_empty()).collect();
            and_list(&parts)
        })
    }

    /// Options kept in memory (tests, scenes).
    fn in_memory(store: Arc<MemoryPrivacyStore>) -> Privacy { Privacy::new(Store::Memory(store)) }

    pub fn selected(&self) -> Option<&CustomRedactionRule> { self.selected_rule.as_ref().and_then(|id| self.rules.iter().find(|r| &r.id == id)) }

    fn selected_mut(&mut self) -> Option<&mut CustomRedactionRule> {
        let id = self.selected_rule.clone()?;
        self.rules.iter_mut().find(|r| r.id == id)
    }

    /// Changes the options and saves them.
    pub fn set_settings(&mut self, change: impl FnOnce(&mut ProPrivacySettings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings != before {
            self.store.save_settings(&self.settings);
        }
    }

    /// The "Also hide" field changed.
    fn identity_field_changed(&mut self) {
        let terms = list(&self.identity_field.text);
        self.set_settings(|s| s.identity_terms = terms);
    }

    fn save_rules(&mut self) { self.store.save_rules(&StoredRedactionRules { rules: self.rules.clone(), unreadable: self.unreadable.clone() }); }

    /// Changes the rule `id` and saves the rules.
    pub fn update_rule(&mut self, id: &str, change: impl FnOnce(&mut CustomRedactionRule)) {
        let Some(rule) = self.rules.iter_mut().find(|r| r.id == id) else { return };
        let before = rule.clone();
        change(rule);
        if *rule != before {
            self.save_rules();
        }
    }

    /// Selects a rule (`None`: none) and loads its fields.
    pub fn select_rule(&mut self, id: Option<String>) {
        self.selected_rule = id.filter(|id| self.rules.iter().any(|r| &r.id == id));
        let (name, words, pattern) = match self.selected().map(|r| (r.name.clone(), r.matcher.clone())) {
            Some((name, RuleMatcher::Words(words))) => (name, words.join(", "), String::new()),
            Some((name, RuleMatcher::Regex(pattern))) => (name, String::new(), pattern),
            None => Default::default(),
        };
        self.rule_name = TextEdit::new(name);
        self.rule_words = TextEdit::new(words);
        self.rule_pattern = TextEdit::new(pattern);
    }

    /// Adds "New Rule" (words, none yet) and selects it.
    pub fn add_rule(&mut self) {
        let rule = CustomRedactionRule::new(tr_pro("New Rule"), RuleMatcher::Words(Vec::new()));
        let id = rule.id.clone();
        self.rules.push(rule);
        self.save_rules();
        self.select_rule(Some(id));
    }

    pub fn remove_selected_rule(&mut self) {
        let Some(id) = self.selected_rule.take() else { return };
        self.rules.retain(|r| r.id != id);
        self.save_rules();
        self.select_rule(None);
    }

    pub fn remove_unreadable(&mut self, index: usize) {
        if index < self.unreadable.len() {
            self.unreadable.remove(index);
            self.save_rules();
        }
    }

    /// The selected rule's fields changed: the rule follows them.
    fn rule_fields_changed(&mut self) {
        let name = self.rule_name.text.clone();
        let words = list(&self.rule_words.text);
        let pattern = self.rule_pattern.text.clone();
        let Some(id) = self.selected_rule.clone() else { return };
        self.update_rule(&id, |rule| {
            rule.name = name;
            rule.matcher = match rule.matcher {
                RuleMatcher::Words(_) => RuleMatcher::Words(words),
                RuleMatcher::Regex(_) => RuleMatcher::Regex(pattern),
            };
        });
    }

    /// Words or a regular expression, for the selected rule: switching starts the other empty.
    pub fn set_selected_matches_regex(&mut self, regex: bool) {
        let Some(rule) = self.selected_mut() else { return };
        let is_regex = matches!(rule.matcher, RuleMatcher::Regex(_));
        if is_regex == regex {
            return;
        }
        rule.matcher = if regex { RuleMatcher::Regex(String::new()) } else { RuleMatcher::Words(Vec::new()) };
        self.save_rules();
        self.rule_words = TextEdit::default();
        self.rule_pattern = TextEdit::default();
    }
}

// MARK: - Text

/// Comma-separated words as a list.
pub fn list(text: &str) -> Vec<String> { text.split(',').map(str::trim).filter(|w| !w.is_empty()).map(str::to_string).collect() }

/// "a, b and c" (`.list(type: .and, width: .short)`): "a, b, & c" in English.
fn and_list(parts: &[String]) -> String { joined(parts, if is_french() { "et" } else { "&" }) }

/// "a, b or c" (`.list(type: .or, width: .short)`).
fn or_list(parts: &[String]) -> String { joined(parts, if is_french() { "ou" } else { "or" }) }

fn joined(parts: &[String], word: &str) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [rest @ .., last] => {
            // English keeps the serial comma, French doesn't.
            let comma = if is_french() { "" } else { "," };
            format!("{}{comma} {word} {last}", rest.join(", "))
        }
    }
}

/// What a rule matches, in the list: "Acme, Globex or Initech", "/\bJIRA-\d+\b/".
pub fn summary(rule: &CustomRedactionRule) -> String {
    match &rule.matcher {
        RuleMatcher::Words(words) => or_list(words),
        RuleMatcher::Regex(pattern) => format!("/{pattern}/"),
    }
}

/// The name shown for a rule, also when it has none.
pub fn display_name(name: Option<&str>) -> String {
    match name {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => tr_pro("Unnamed rule"),
    }
}

/// Why a rule's pattern can't be used, or `None` if it can (or is still empty).
pub fn problem(rule: &CustomRedactionRule) -> Option<String> {
    let RuleMatcher::Regex(pattern) = &rule.matcher else { return None };
    if pattern.is_empty() {
        return None;
    }
    Some(tr_pro(match RegexGuard::compile(pattern).err()? {
        RegexProblem::Empty => return None,
        RegexProblem::TooLong => "This pattern is too long (256 characters at most).",
        RegexProblem::Invalid => "This isn’t a valid regular expression.",
        RegexProblem::NestedRepetition => "Patterns can’t repeat a group that itself repeats or has alternatives: it could take too long.",
    }))
}
