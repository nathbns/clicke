//! Smart Redaction (Clické Pro): the privacy check's detectors, beyond the free patterns of
//! [`crate::redact`]. Every detector reads its settings at every scan, so turning one off
//! applies right away. Recognized text and rule contents are never logged.
//!
//! - [`folded`]: text compared ignoring case, accents and look-alikes, lines joined, matches
//!   mapped back to image areas (`FoldedText.swift`);
//! - [`lenient`]: the free patterns, tolerant of recognition errors (`LenientPatternDetector.swift`);
//! - [`identity`], [`rules`], [`names`]: "Hide My Identity", custom rules, people's names and
//!   data detectors (`TextDetectors.swift`); the platform parts (NLTagger, NSDataDetector, the
//!   user's names) are injected by `clicke_mac`;
//! - [`image`]: how faces and codes found by Vision become proposals (`ImageDetectors.swift`);
//! - [`settings`]: what the check looks for and the custom rules, as stored (`ProPrivacySettings.swift`);
//! - [`report`]: what a check found, with its English texts (`PrivacyScanner.swift`, `PrivacyKindText.swift`).
//!
//! The detectors are listed, in merge priority order (after the free text detector), by
//! `clicke_mac::privacy_scan`: lenient patterns, data detection, identity, custom rules, person
//! names, faces, codes (`PrivacyDetectors.swift`).

pub mod folded;
pub mod identity;
pub mod image;
pub mod lenient;
pub mod names;
pub mod report;
pub mod rules;
pub mod settings;

pub use folded::{FoldedText, JoinedLines, LineMatch, Whitespace};
pub use identity::{IdentityDetector, IdentitySource, IdentityTerms};
pub use image::{CodeDetector, FaceDetector};
pub use lenient::LenientPatternDetector;
pub use names::{DataDetectionDetector, DataDetectionKind, DataDetectorFn, NameTagger, PersonNameDetector};
pub use report::{PrivacyKindText, PrivacyReport, PrivacyScanner};
pub use rules::{CustomRuleDetector, CustomRuleFailure, RegexGuard, RegexProblem};
pub use settings::{
    CustomRedactionRule, MemoryPrivacyStore, PrivacyStore, ProPrivacySettings, RuleMatcher, StoredRedactionRules, UnreadableRedactionRule, RULES_KEY,
    SETTINGS_KEY, SMART_REDACTION,
};
