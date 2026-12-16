//! People's names and addresses (`PersonNameDetector` and `DataDetectionDetector` of
//! `TextDetectors.swift`). The language analysis (NLTagger) and the data detectors are the
//! platform's (`clicke_mac::natural_language`, `clicke_mac::data_detector`), given as functions.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use super::folded::{FoldedText, JoinedLines, LineMatch, Whitespace};
use super::settings::{PrivacyStore, SMART_REDACTION};
use crate::cancel::Cancel;
use crate::redact::{DetectionError, RedactionKind, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanner};
use crate::text::TextDocument;

/// Byte ranges of the personal names the language analysis tags in a text (names joined).
pub type NameTagger = Arc<dyn Fn(&str) -> Vec<Range<usize>> + Send + Sync>;

/// People's names. Off by default (Settings): on interface text the tagger finds app and menu
/// names too, so only capitalized names are kept and common interface words dropped.
pub struct PersonNameDetector {
    store: Arc<dyn PrivacyStore>,
    tagger: NameTagger,
}

/// Words the tagger mistakes for names on screenshots: days, months, interface words (EN, FR).
pub const STOPLIST: &[&str] = &[
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
    "dimanche", "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december",
    "janvier", "fevrier", "mars", "avril", "mai", "juin", "juillet", "aout", "septembre", "octobre", "novembre", "decembre", "today",
    "yesterday", "tomorrow", "aujourd'hui", "hier", "demain", "finder", "safari", "mail", "messages", "slack", "xcode", "terminal",
    "settings", "reglages", "preferences", "file", "edit", "view", "window", "help", "fichier", "edition", "presentation", "fenetre", "aide",
    "apple", "google", "microsoft", "github", "chatgpt", "claude", "cursor",
];

impl PersonNameDetector {
    pub const IDENTIFIER: &'static str = "pro.personNames";

    pub fn new(store: Arc<dyn PrivacyStore>, tagger: NameTagger) -> PersonNameDetector { PersonNameDetector { store, tagger } }

    pub fn proposals(&self, document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if !self.store.settings().detects_person_names || document.is_empty() {
            return Ok(Vec::new());
        }
        // Names tagged with the whole text as context, then line by line.
        let joined = JoinedLines::new(document);
        let in_context: BTreeSet<String> = self.names(&joined.string).into_iter().map(|(_, folded)| folded).collect();
        let mut proposals = Vec::new();
        for line in &document.lines {
            cancel.check()?;
            for (range, folded) in self.names(line.text()) {
                let confidence = if in_context.contains(&folded) { 0.9 } else { 0.6 };
                let Some(rect) = LineMatch::area(&range, 0, line, document.image_size) else { continue };
                proposals.push(
                    RedactionProposal::new(RedactionKind::PersonName, rect)
                        .with_confidence(confidence)
                        .with_detector(Self::IDENTIFIER)
                        .with_text(&line.text()[range]),
                );
            }
        }
        // Names only found with context still count, at their line.
        let found_in_lines: BTreeSet<String> =
            proposals.iter().filter_map(|p| p.matched_text.as_deref()).map(|t| FoldedText::new(t, Whitespace::Collapse).string()).collect();
        let context_only: Vec<FoldedText> = in_context.difference(&found_in_lines).map(|n| FoldedText::new(n, Whitespace::Collapse)).collect();
        proposals.extend(
            LineMatch::proposals(&context_only, document, RedactionKind::PersonName, Self::IDENTIFIER, |_, _| true)
                .into_iter()
                .map(|p| p.with_confidence(0.6)),
        );
        Ok(SensitiveContentScanner::merged(proposals))
    }

    /// Personal names in `text` that pass the precision rules: byte ranges and folded names.
    pub fn names(&self, text: &str) -> Vec<(Range<usize>, String)> {
        if text.is_empty() {
            return Vec::new();
        }
        (self.tagger)(text)
            .into_iter()
            .filter(|r| r.start < r.end && r.end <= text.len() && text.is_char_boundary(r.start) && text.is_char_boundary(r.end))
            .filter(|r| PersonNameDetector::is_plausible_name(&text[r.clone()]))
            .map(|r| {
                let folded = FoldedText::new(&text[r.clone()], Whitespace::Collapse).string();
                (r, folded)
            })
            .collect()
    }

    /// Drops all-lowercase words, single letters and stoplist words.
    pub fn is_plausible_name(name: &str) -> bool {
        let words: Vec<&str> = name.split(char::is_whitespace).filter(|w| !w.is_empty()).collect();
        if words.is_empty() || name.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            return false;
        }
        if !words.iter().any(|w| w.chars().next().is_some_and(char::is_uppercase)) {
            return false;
        }
        !words.iter().all(|w| STOPLIST.contains(&FoldedText::new(w, Whitespace::Collapse).string().as_str()))
    }
}

impl<I: ?Sized> SensitiveContentDetecting<I> for PersonNameDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }

    fn detect(&self, _: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        text.map_or(Ok(Vec::new()), |text| self.proposals(text, cancel))
    }
}

// MARK: - Addresses and Phone Numbers

/// What a data detector found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataDetectionKind {
    PostalAddress,
    PhoneNumber,
    Email,
}

impl From<DataDetectionKind> for RedactionKind {
    fn from(kind: DataDetectionKind) -> Self {
        match kind {
            DataDetectionKind::PostalAddress => RedactionKind::PostalAddress,
            DataDetectionKind::PhoneNumber => RedactionKind::PhoneNumber,
            DataDetectionKind::Email => RedactionKind::Email,
        }
    }
}

/// Finds addresses, phone numbers and emails in a text: byte ranges and kinds.
pub type DataDetectorFn = Arc<dyn Fn(&str, &Cancel) -> Result<Vec<(Range<usize>, DataDetectionKind)>, DetectionError> + Send + Sync>;

/// Postal addresses (also over several lines) and phone numbers, with the platform's data
/// detectors on the lines joined.
pub struct DataDetectionDetector {
    store: Arc<dyn PrivacyStore>,
    detector: DataDetectorFn,
}

impl DataDetectionDetector {
    pub const IDENTIFIER: &'static str = "pro.dataDetection";

    pub fn new(store: Arc<dyn PrivacyStore>, detector: DataDetectorFn) -> DataDetectionDetector { DataDetectionDetector { store, detector } }

    pub fn proposals(&self, document: &TextDocument, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if !self.store.settings().detects_addresses_and_phones || document.is_empty() {
            return Ok(Vec::new());
        }
        let joined = JoinedLines::new(document);
        let mut proposals = Vec::new();
        for (range, kind) in (self.detector)(&joined.string, cancel)? {
            cancel.check()?;
            for (rect, text) in joined.areas(&range, document) {
                proposals.push(RedactionProposal::new(kind.into(), rect).with_confidence(0.9).with_detector(Self::IDENTIFIER).with_text(text));
            }
        }
        Ok(SensitiveContentScanner::merged(proposals))
    }
}

impl<I: ?Sized> SensitiveContentDetecting<I> for DataDetectionDetector {
    fn id(&self) -> &str { Self::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }

    fn detect(&self, _: &I, text: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        text.map_or(Ok(Vec::new()), |text| self.proposals(text, cancel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::settings::{MemoryPrivacyStore, ProPrivacySettings};
    use crate::redact::test_support::document;

    /// Tags capitalized word pairs as names (a stand-in for NLTagger).
    fn pairs_tagger() -> NameTagger {
        Arc::new(|text: &str| {
            let words: Vec<(usize, &str)> = text.split(' ').scan(0, |offset, w| {
                let start = *offset;
                *offset += w.len() + 1;
                Some((start, w))
            }).collect();
            words
                .windows(2)
                .filter(|pair| pair.iter().all(|(_, w)| w.chars().next().is_some_and(char::is_uppercase)))
                .map(|pair| pair[0].0..pair[1].0 + pair[1].1.len())
                .collect()
        })
    }

    fn names_on() -> Arc<MemoryPrivacyStore> {
        let store = MemoryPrivacyStore::new();
        store.set_settings(ProPrivacySettings { detects_person_names: true, ..ProPrivacySettings::default() });
        store
    }

    #[test]
    fn off_by_default() {
        let detector = PersonNameDetector::new(MemoryPrivacyStore::new(), pairs_tagger());
        assert!(detector.proposals(&document(&["Sarah Martin replied to Paul Durand yesterday"]), &Cancel::never()).unwrap().is_empty());
    }

    #[test]
    fn finds_names_when_turned_on() {
        let detector = PersonNameDetector::new(names_on(), pairs_tagger());
        let proposals = detector.proposals(&document(&["Sarah Martin replied to Paul Durand yesterday", "Monday meeting notes"]), &Cancel::never()).unwrap();
        let names: Vec<&str> = proposals.iter().filter_map(|p| p.matched_text.as_deref()).collect();
        assert!(names.contains(&"Sarah Martin") && names.contains(&"Paul Durand"));
        assert!(!names.iter().any(|n| n.contains("Monday")));
        assert!(proposals.iter().all(|p| p.confidence == 0.9));
    }

    #[test]
    fn names_found_only_in_context_count_at_their_line() {
        // The tagger only sees the name across the line break.
        let tagger: NameTagger = Arc::new(|text: &str| text.find("Anne\nLee").map(|s| std::iter::once(s..s + 8).collect()).unwrap_or_default());
        let detector = PersonNameDetector::new(names_on(), tagger);
        let proposals = detector.proposals(&document(&["Anne", "Lee", "Anne Lee"]), &Cancel::never()).unwrap();
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].matched_text.as_deref(), Some("Anne Lee"));
        assert_eq!(proposals[0].confidence, 0.6);
    }

    #[test]
    fn precision_rules() {
        assert!(!PersonNameDetector::is_plausible_name("monday"));
        assert!(!PersonNameDetector::is_plausible_name("J"));
        assert!(!PersonNameDetector::is_plausible_name("Safari"));
        assert!(!PersonNameDetector::is_plausible_name("Février"));
        assert!(PersonNameDetector::is_plausible_name("Jean de La Fontaine"));
    }

    fn fake_detector() -> DataDetectorFn {
        Arc::new(|text: &str, _: &Cancel| {
            let mut found = Vec::new();
            if let Some(start) = text.find("12 rue") {
                found.push((start..text.find("Paris").unwrap() + 5, DataDetectionKind::PostalAddress));
            }
            if let Some(start) = text.find("06 12") {
                found.push((start..start + 14, DataDetectionKind::PhoneNumber));
            }
            Ok(found)
        })
    }

    #[test]
    fn addresses_over_two_lines_and_phones() {
        let doc = document(&["Livraison :", "12 rue de Rivoli", "75001 Paris", "Mobile 06 12 34 56 78"]);
        let proposals = DataDetectionDetector::new(MemoryPrivacyStore::new(), fake_detector()).proposals(&doc, &Cancel::never()).unwrap();
        // Lines at y = 50 and 80, 20 px tall.
        let address_lines: Vec<f64> = proposals.iter().filter(|p| p.kind == RedactionKind::PostalAddress).map(|p| p.rect.mid_y()).collect();
        assert!(address_lines.contains(&60.0) && address_lines.contains(&90.0));
        assert!(proposals.iter().any(|p| p.kind == RedactionKind::PhoneNumber && p.matched_text.as_deref() == Some("06 12 34 56 78")));
        assert!(!proposals.iter().any(|p| p.rect.min_y() < 30.0), "the label line isn’t hidden");
        assert!(proposals.iter().all(|p| p.confidence == 0.9));
    }

    #[test]
    fn data_detection_respects_the_switch() {
        let store = MemoryPrivacyStore::new();
        store.set_settings(ProPrivacySettings { detects_addresses_and_phones: false, ..ProPrivacySettings::default() });
        let doc = document(&["12 rue de Rivoli", "75001 Paris"]);
        assert!(DataDetectionDetector::new(store, fake_detector()).proposals(&doc, &Cancel::never()).unwrap().is_empty());
    }
}
