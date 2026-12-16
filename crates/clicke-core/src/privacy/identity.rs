//! "Hide My Identity" (`IdentityDetector` of `TextDetectors.swift`): the user's full name,
//! account name (in home folder paths and shell prompts), computer name and the terms they
//! added. Only the identifying part of a path is hidden: `/Users/████/Projects`.

use std::ops::Range;
use std::sync::Arc;

use super::folded::{FoldedText, LineMatch, Whitespace};
use super::settings::{PrivacyStore, ProPrivacySettings, SMART_REDACTION};
use crate::cancel::Cancel;
use crate::redact::{DetectionError, RedactionKind, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanner};
use crate::text::TextDocument;

/// What identifies the user of this Mac.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdentityTerms {
    pub full_name: Option<String>,
    pub account_name: Option<String>,
    pub computer_name: Option<String>,
    pub local_host_name: Option<String>,
    /// Added by the user (emails, handles…).
    pub extra_terms: Vec<String>,
}

/// The terms to hide for the given settings (`IdentityTerms::current` in the app:
/// `clicke_mac::privacy_scan::current_identity`).
pub type IdentitySource = Arc<dyn Fn(&ProPrivacySettings) -> IdentityTerms + Send + Sync>;

/// The identity detector.
pub struct IdentityDetector {
    store: Arc<dyn PrivacyStore>,
    terms: IdentitySource,
}

/// Account names too common to hide wherever they appear: only hidden in paths and prompts.
const GENERIC_ACCOUNT_NAMES: &[&str] = &[
    "admin", "administrator", "user", "guest", "root", "test", "dev", "developer", "mac", "home", "staff", "demo", "owner", "me", "default",
    "local", "macbook", "imac",
];

impl IdentityDetector {
    pub const IDENTIFIER: &'static str = "pro.identity";

    pub fn new(store: Arc<dyn PrivacyStore>, terms: IdentitySource) -> IdentityDetector { IdentityDetector { store, terms } }

    pub fn proposals(&self, document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        let settings = self.store.settings();
        if !settings.hides_identity || document.is_empty() {
            return Ok(Vec::new());
        }
        let identity = (self.terms)(&settings);

        let mut anywhere: Vec<String> = [&identity.full_name, &identity.computer_name, &identity.local_host_name]
            .into_iter()
            .flatten()
            .chain(&identity.extra_terms)
            .map(|t| t.trim().to_owned())
            .filter(|t| t.chars().count() >= 2)
            .collect();
        let mut in_context: Vec<String> = Vec::new();
        if let Some(account) = identity.account_name.as_deref().map(str::trim).filter(|a| a.chars().count() >= 2) {
            if account.chars().count() >= 4 && !GENERIC_ACCOUNT_NAMES.contains(&account.to_lowercase().as_str()) {
                anywhere.push(account.to_owned());
            } else {
                in_context.push(account.to_owned());
            }
        }
        // A one-word full name that is the account name follows the account's rules.
        if let Some(full_name) = &identity.full_name
            && in_context.iter().any(|a| same_ignoring_case(a, full_name))
        {
            anywhere.retain(|t| !same_ignoring_case(t, full_name));
        }

        cancel.check()?;
        let fold = |terms: &[String]| terms.iter().map(|t| FoldedText::new(t, Whitespace::Collapse)).collect::<Vec<_>>();
        let mut proposals = LineMatch::proposals(&fold(&anywhere), document, RedactionKind::Identity, Self::IDENTIFIER, |_, _| true);
        proposals.extend(LineMatch::proposals(&fold(&in_context), document, RedactionKind::Identity, Self::IDENTIFIER, |line, range| {
            IdentityDetector::is_identifying_context(line, range)
        }));
        Ok(SensitiveContentScanner::merged(proposals))
    }

    /// Whether `range` (bytes) of `line` is a path component under a home folder, or the user of
    /// a shell prompt or address (`name@host`, `~name`).
    pub fn is_identifying_context(line: &str, range: &Range<usize>) -> bool {
        let before = line[..range.start].to_lowercase();
        if before.ends_with("/users/") || before.ends_with("/home/") || before.ends_with('~') || before.ends_with("\\users\\") {
            return true;
        }
        line[range.end..].starts_with('@')
    }
}

/// `caseInsensitiveCompare(_:) == .orderedSame`.
fn same_ignoring_case(a: &str, b: &str) -> bool { a.to_lowercase() == b.to_lowercase() }

impl<I: ?Sized> SensitiveContentDetecting<I> for IdentityDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }

    fn detect(&self, _: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        match text {
            Some(text) => self.proposals(text, cancel),
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::settings::MemoryPrivacyStore;
    use crate::redact::test_support::{contains, document, rect_of};

    fn detector(store: Arc<MemoryPrivacyStore>, account: &'static str) -> IdentityDetector {
        IdentityDetector::new(
            store,
            Arc::new(move |settings: &ProPrivacySettings| IdentityTerms {
                full_name: Some("Jean Dupont".into()),
                account_name: Some(account.into()),
                computer_name: Some("Jean’s MacBook Pro".into()),
                local_host_name: Some("Jeans-MacBook-Pro".into()),
                extra_terms: settings.identity_terms.clone(),
            }),
        )
    }

    #[test]
    fn only_the_account_part_of_a_path_is_hidden() {
        let proposals = detector(MemoryPrivacyStore::new(), "jdupont").proposals(&document(&["cd /Users/jdupont/Projects/app"]), &Cancel::never()).unwrap();
        assert_eq!(proposals.len(), 1);
        let rect = proposals[0].rect;
        // "/Users/" is offsets 3..10, "/Projects" 17..26: only about a character around the
        // account is hidden with it, so "/User" and "Projects" stay readable.
        assert!(contains(&rect, &rect_of(10..17, 20.0).inset(1.0, 1.0)));
        assert!(rect.min_x() >= rect_of(8..9, 20.0).min_x());
        assert!(rect.max_x() <= rect_of(18..19, 20.0).max_x());
        assert_eq!(proposals[0].matched_text.as_deref(), Some("jdupont"));
    }

    #[test]
    fn name_computer_and_prompts_are_hidden() {
        let doc = document(&["Signed by JEAN  DUPONT", "jdupont@Jeans-MacBook-Pro ~ %", "Jean's MacBook Pro is sharing"]);
        let proposals = detector(MemoryPrivacyStore::new(), "jdupont").proposals(&doc, &Cancel::never()).unwrap();
        let texts: Vec<String> = proposals.iter().flat_map(RedactionProposal::readings).collect();
        for expected in ["JEAN  DUPONT", "jdupont", "Jeans-MacBook-Pro", "Jean's MacBook Pro"] {
            assert!(texts.iter().any(|t| t == expected), "{expected} in {texts:?}");
        }
    }

    #[test]
    fn generic_account_names_are_only_hidden_in_paths_and_prompts() {
        let doc = document(&["Ask the admin team", "cd /Users/admin/Desktop", "admin@server login"]);
        let proposals = detector(MemoryPrivacyStore::new(), "admin").proposals(&doc, &Cancel::never()).unwrap();
        assert_eq!(proposals.len(), 2);
        assert!(proposals.iter().all(|p| p.rect.min_y() > 30.0));
    }

    #[test]
    fn extra_terms_and_the_switch_are_respected() {
        let store = MemoryPrivacyStore::new();
        let mut settings = ProPrivacySettings { identity_terms: vec!["@jdupont_dev".into()], ..ProPrivacySettings::default() };
        store.set_settings(settings.clone());
        let doc = document(&["Follow @jdupont_dev for updates"]);
        assert_eq!(detector(store.clone(), "jdupont").proposals(&doc, &Cancel::never()).unwrap().len(), 1);
        settings.hides_identity = false;
        store.set_settings(settings);
        assert!(detector(store, "jdupont").proposals(&doc, &Cancel::never()).unwrap().is_empty());
    }

    #[test]
    fn identifying_contexts() {
        let line = "C:\\Users\\nath\\x and ~nath and nath@host and nath";
        let range_at = |start: usize| start..start + 4;
        assert!(IdentityDetector::is_identifying_context(line, &range_at(9)));
        assert!(IdentityDetector::is_identifying_context(line, &range_at(21)));
        assert!(IdentityDetector::is_identifying_context(line, &range_at(30)));
        assert!(!IdentityDetector::is_identifying_context(line, &range_at(44)));
    }
}
