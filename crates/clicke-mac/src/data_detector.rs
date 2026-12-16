//! Postal addresses, phone numbers and email addresses in text, with Foundation's data detectors
//! (`NSDataDetector`). Clické 2's Pro check used the DataDetection framework, with the text's
//! language as a hint; `NSDataDetector` finds the same kinds (emails as `mailto:` links) without
//! one. Blocking, thread-safe (a detector per call). Texts are never logged.

use std::ops::Range;

use clicke_core::cancel::Cancel;
use clicke_core::privacy::DataDetectionKind;
use clicke_core::redact::DetectionError;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSDataDetector, NSMatchingOptions, NSRange, NSString, NSTextCheckingType};

use crate::natural_language::Utf16Map;

/// The addresses, phone numbers and email addresses in `text`: byte ranges and kinds, in order.
/// Fails only when cancelled or when the system has no data detector.
pub fn detect(text: &str, cancel: &Cancel) -> Result<Vec<(Range<usize>, DataDetectionKind)>, DetectionError> {
    cancel.check()?;
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let map = Utf16Map::new(text);
    let found = autoreleasepool(|_| {
        let types = NSTextCheckingType::Address.0 | NSTextCheckingType::PhoneNumber.0 | NSTextCheckingType::Link.0;
        let detector = NSDataDetector::dataDetectorWithTypes_error(types).map_err(|_| DetectionError::Failed("Data detectors aren't available.".into()))?;
        let string = NSString::from_str(text);
        let matches = detector.matchesInString_options_range(&string, NSMatchingOptions::empty(), NSRange::new(0, string.length()));
        let mut found = Vec::new();
        for result in matches.iter() {
            let result_type = result.resultType();
            let kind = if result_type == NSTextCheckingType::Address {
                DataDetectionKind::PostalAddress
            } else if result_type == NSTextCheckingType::PhoneNumber {
                DataDetectionKind::PhoneNumber
            } else if result_type == NSTextCheckingType::Link && is_mail_link(&result) {
                DataDetectionKind::Email
            } else {
                continue;
            };
            if let Some(range) = map.byte_range(result.range()) {
                found.push((range, kind));
            }
        }
        Ok::<_, DetectionError>(found)
    })?;
    cancel.check()?;
    Ok(found)
}

/// Whether a link result is an email address (`mailto:`), not a web link.
fn is_mail_link(result: &objc2_foundation::NSTextCheckingResult) -> bool {
    result.URL().and_then(|url| url.scheme()).is_some_and(|scheme| scheme.to_string().eq_ignore_ascii_case("mailto"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(&str, DataDetectionKind)> {
        detect(text, &Cancel::never()).unwrap().into_iter().map(|(range, kind)| (&text[range], kind)).collect()
    }

    #[test]
    fn finds_phones_and_emails_but_not_links() {
        let results = found("Call +1 (408) 996-1010 or write to anne@example.org, see https://example.com");
        assert!(results.contains(&("+1 (408) 996-1010", DataDetectionKind::PhoneNumber)), "{} results", results.len());
        assert!(results.contains(&("anne@example.org", DataDetectionKind::Email)), "{} results", results.len());
        assert!(!results.iter().any(|(text, _)| text.contains("https")));
    }

    #[test]
    fn finds_addresses_over_two_lines() {
        let text = "Ship to:\n1 Infinite Loop\nCupertino, CA 95014";
        let results = found(text);
        let address = results.iter().find(|(_, kind)| *kind == DataDetectionKind::PostalAddress);
        let (address, _) = address.expect("an address");
        assert!(address.contains("Infinite Loop") && address.contains("95014"));
    }

    #[test]
    fn ranges_survive_wide_characters() {
        let results = found("🙂 é — anne@example.org");
        assert_eq!(results, [("anne@example.org", DataDetectionKind::Email)]);
    }

    #[test]
    fn cancelled_and_empty() {
        let cancel = Cancel::new();
        cancel.cancel();
        assert!(matches!(detect("anne@example.org", &cancel), Err(DetectionError::Cancelled)));
        assert!(found("").is_empty());
    }
}
