//! What a privacy check found, and the names of what was found (`PrivacyScanner.swift`,
//! `PrivacyKindText.swift`). Texts are the English source strings of the Pro table; plurals
//! follow what Foundation's inflection produces in English (measured).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::cancel::Cancel;
use crate::redact::{DetectionError, RedactionKind, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanOptions, SensitiveContentScanner};
use crate::text::recognition::TextRecognizer;
use crate::text::TextDocument;

/// What a privacy check found in an image. Kept in memory only.
#[derive(Clone, Debug, PartialEq)]
pub struct PrivacyReport {
    /// Merged areas, in reading order.
    pub proposals: Vec<RedactionProposal>,
    /// The text recognized for the check (detection profile), reusable by other tools.
    pub text: Option<TextDocument>,
    pub duration: Duration,
}

impl PrivacyReport {
    /// Areas found per kind.
    pub fn counts(&self) -> BTreeMap<RedactionKind, usize> {
        let mut counts = BTreeMap::new();
        for proposal in &self.proposals {
            *counts.entry(proposal.kind).or_insert(0) += 1;
        }
        counts
    }

    pub fn total(&self) -> usize { self.proposals.len() }
    pub fn is_empty(&self) -> bool { self.proposals.is_empty() }

    /// Areas that are secrets (keys, cards, IBANs, secret codes).
    pub fn secret_count(&self) -> usize { self.proposals.iter().filter(|p| p.needs_solid_fill()).count() }

    /// "2 email addresses & 1 key or token".
    pub fn breakdown(&self) -> String { PrivacyKindText::breakdown(&self.counts()) }
}

/// Checks an image for sensitive content: text recognized once, then every detector.
pub struct PrivacyScanner;

impl PrivacyScanner {
    /// Scans `image` with `detectors` (blocking). Fails with `DetectionError::Cancelled` when
    /// cancelled. Logs nothing: the app logs counts and timings only.
    pub fn scan<I: TextRecognizer>(
        image: &I,
        detectors: &[&dyn SensitiveContentDetecting<I>],
        text: Option<TextDocument>,
        options: SensitiveContentScanOptions,
        cancel: &Cancel,
    ) -> Result<PrivacyReport, DetectionError> {
        let start = Instant::now();
        let scan = SensitiveContentScanner::scan(image, detectors, text, options, cancel)?;
        Ok(PrivacyReport { proposals: scan.proposals, text: scan.text, duration: start.elapsed() })
    }
}

/// Names of what was found, for the interface (English source text, the localization keys of
/// the Pro table) and for placeholders (stable English tokens, read by AI assistants, the same in
/// every language).
pub struct PrivacyKindText;

impl PrivacyKindText {
    /// The placeholder base for a kind: `EMAIL` gives `[EMAIL_1]` and the box label "EMAIL 1".
    pub fn token_base(kind: RedactionKind) -> &'static str {
        match kind {
            RedactionKind::Email => "EMAIL",
            RedactionKind::PhoneNumber => "PHONE",
            RedactionKind::PaymentCard => "CARD",
            RedactionKind::IpAddress => "IP",
            RedactionKind::SecretUrl => "SECRET_URL",
            RedactionKind::AccessToken => "API_KEY",
            RedactionKind::Iban => "IBAN",
            RedactionKind::Password => "PASSWORD",
            RedactionKind::PersonName => "NAME",
            RedactionKind::PostalAddress => "ADDRESS",
            RedactionKind::Face => "FACE",
            RedactionKind::Barcode => "QR_CODE",
            RedactionKind::Identity => "IDENTITY",
            RedactionKind::CustomRule | RedactionKind::Other => "HIDDEN",
        }
    }

    /// What a kind is, for lists ("Email address").
    pub fn name(kind: RedactionKind) -> &'static str {
        match kind {
            RedactionKind::Email => "Email address",
            RedactionKind::PhoneNumber => "Phone number",
            RedactionKind::PaymentCard => "Card number",
            RedactionKind::IpAddress => "IP address",
            RedactionKind::SecretUrl => "Link with a secret",
            RedactionKind::AccessToken => "Key or token",
            RedactionKind::Iban => "IBAN",
            RedactionKind::Password => "Password",
            RedactionKind::PersonName => "Name",
            RedactionKind::PostalAddress => "Postal address",
            RedactionKind::Face => "Face",
            RedactionKind::Barcode => "QR code or barcode",
            RedactionKind::Identity => "Your identity",
            RedactionKind::CustomRule => "Custom rule",
            RedactionKind::Other => "Other",
        }
    }

    /// The singular and English plural of a kind's count.
    fn forms(kind: RedactionKind) -> (&'static str, &'static str) {
        match kind {
            RedactionKind::Email => ("email address", "email addresses"),
            RedactionKind::PhoneNumber => ("phone number", "phone numbers"),
            RedactionKind::PaymentCard => ("card number", "card numbers"),
            RedactionKind::IpAddress => ("IP address", "IP addresses"),
            RedactionKind::SecretUrl => ("link with a secret", "links with a secret"),
            // As Foundation inflects it.
            RedactionKind::AccessToken => ("key or token", "key or tokens"),
            RedactionKind::Iban => ("IBAN", "IBAN"),
            RedactionKind::Password => ("password", "passwords"),
            RedactionKind::PersonName => ("name", "names"),
            RedactionKind::PostalAddress => ("postal address", "postal addresses"),
            RedactionKind::Face => ("face", "faces"),
            RedactionKind::Barcode => ("code", "codes"),
            RedactionKind::Identity => ("identity detail", "identity details"),
            RedactionKind::CustomRule => ("custom rule match", "custom rule matches"),
            RedactionKind::Other => ("other item", "other items"),
        }
    }

    /// The localization key of a kind's count (`^[%lld email address](inflect: true)`).
    pub fn count_key(kind: RedactionKind) -> String { format!("^[%lld {}](inflect: true)", PrivacyKindText::forms(kind).0) }

    /// "2 email addresses", with English plural rules.
    pub fn count(count: usize, kind: RedactionKind) -> String {
        let (one, other) = PrivacyKindText::forms(kind);
        format!("{count} {}", if count == 1 { one } else { other })
    }

    /// "2 email addresses, 1 key or token, & 1 face": most frequent first, then by kind.
    pub fn breakdown(counts: &BTreeMap<RedactionKind, usize>) -> String {
        let mut entries: Vec<(RedactionKind, usize)> = counts.iter().filter(|(_, n)| **n > 0).map(|(k, n)| (*k, *n)).collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.raw_value().cmp(b.0.raw_value())));
        let items: Vec<String> = entries.into_iter().map(|(kind, n)| PrivacyKindText::count(n, kind)).collect();
        list(&items)
    }

    /// "3 items may be sensitive" (help, VoiceOver).
    pub fn may_be_sensitive(count: usize) -> String { format!("{count} {} may be sensitive", if count == 1 { "item" } else { "items" }) }

    /// "3 Items May Be Sensitive" (result bar title).
    pub fn may_be_sensitive_title(count: usize) -> String { format!("{count} {} May Be Sensitive", if count == 1 { "Item" } else { "Items" }) }

    /// "3 items", where space is short (the preview's privacy strip).
    pub fn item_count(count: usize) -> String { format!("{count} {}", if count == 1 { "item" } else { "items" }) }
}

/// English `.list(type: .and, width: .short)`: "a", "a & b", "a, b, & c".
fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} & {b}"),
        [rest @ .., last] => format!("{}, & {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Rect;

    fn report(kinds: &[RedactionKind]) -> PrivacyReport {
        let proposals = kinds.iter().enumerate().map(|(i, &k)| RedactionProposal::new(k, Rect::new(0.0, i as f64 * 30.0, 10.0, 10.0))).collect();
        PrivacyReport { proposals, text: None, duration: Duration::ZERO }
    }

    #[test]
    fn counts_and_secrets() {
        let report = report(&[RedactionKind::Email, RedactionKind::Email, RedactionKind::AccessToken, RedactionKind::Face]);
        assert_eq!(report.total(), 4);
        assert_eq!(report.counts()[&RedactionKind::Email], 2);
        assert_eq!(report.secret_count(), 1);
        assert!(!report.is_empty());
        assert_eq!(report.breakdown(), "2 email addresses, 1 key or token, & 1 face");
    }

    #[test]
    fn english_plurals() {
        assert_eq!(PrivacyKindText::count(1, RedactionKind::Email), "1 email address");
        assert_eq!(PrivacyKindText::count(2, RedactionKind::Email), "2 email addresses");
        assert_eq!(PrivacyKindText::count(0, RedactionKind::Email), "0 email addresses");
        assert_eq!(PrivacyKindText::count(2, RedactionKind::SecretUrl), "2 links with a secret");
        assert_eq!(PrivacyKindText::count(2, RedactionKind::Iban), "2 IBAN");
        assert_eq!(PrivacyKindText::count(3, RedactionKind::CustomRule), "3 custom rule matches");
        assert_eq!(PrivacyKindText::may_be_sensitive(3), "3 items may be sensitive");
        assert_eq!(PrivacyKindText::may_be_sensitive(1), "1 item may be sensitive");
        assert_eq!(PrivacyKindText::may_be_sensitive_title(1), "1 Item May Be Sensitive");
        assert_eq!(PrivacyKindText::may_be_sensitive_title(3), "3 Items May Be Sensitive");
        assert_eq!(PrivacyKindText::item_count(3), "3 items");
        assert_eq!(PrivacyKindText::count_key(RedactionKind::Email), "^[%lld email address](inflect: true)");
    }

    #[test]
    fn breakdown_is_most_frequent_first() {
        let mut counts = BTreeMap::new();
        counts.insert(RedactionKind::AccessToken, 1);
        counts.insert(RedactionKind::Email, 2);
        counts.insert(RedactionKind::Face, 0);
        assert_eq!(PrivacyKindText::breakdown(&counts), "2 email addresses & 1 key or token");
        counts.insert(RedactionKind::Email, 1);
        // Same count: by raw value ("accessToken" before "email").
        assert_eq!(PrivacyKindText::breakdown(&counts), "1 key or token & 1 email address");
        assert_eq!(PrivacyKindText::breakdown(&BTreeMap::new()), "");
    }

    #[test]
    fn tokens_and_names() {
        assert_eq!(PrivacyKindText::token_base(RedactionKind::AccessToken), "API_KEY");
        assert_eq!(PrivacyKindText::token_base(RedactionKind::CustomRule), "HIDDEN");
        assert_eq!(PrivacyKindText::name(RedactionKind::Identity), "Your identity");
        for kind in RedactionKind::ALL {
            assert!(!PrivacyKindText::name(kind).is_empty());
            assert!(PrivacyKindText::count(1, kind).starts_with("1 "));
        }
    }
}
