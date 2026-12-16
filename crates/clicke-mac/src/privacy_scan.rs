//! The privacy check on an image (`PrivacyDetectors.swift`, the platform parts of
//! `TextDetectors.swift` and `ImageDetectors.swift`, `PrivacyScanner.current()`): the free text
//! detector, then the Smart Redaction detectors in merge priority order, wired to Vision, Natural
//! Language, the data detectors, this Mac's user names and the preferences. Blocking: call from a
//! worker thread. Recognized text, names and rule contents are never logged.

use std::sync::Arc;

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::privacy::{
    CodeDetector, CustomRedactionRule, CustomRuleDetector, DataDetectionDetector, FaceDetector, IdentityDetector, IdentitySource, IdentityTerms, LenientPatternDetector,
    PersonNameDetector, PrivacyReport, PrivacyScanner, PrivacyStore, ProPrivacySettings, RULES_KEY, SETTINGS_KEY, SMART_REDACTION, StoredRedactionRules,
};
use clicke_core::redact::{CoreSensitiveTextDetector, DetectionError, RedactionProposal, SensitiveContentDetecting, SensitiveContentScanOptions, SensitiveContentScanner};
use clicke_core::text::{RecognitionTiling, TextDocument};
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFRetained, CFString};

use crate::vision::{self, VisionImage};
use crate::{data_detector, natural_language, prefs};

// MARK: - Store

/// The settings and custom rules in the app's preferences (same keys and JSON as the Swift app).
/// Read at every scan, so a change applies to the next one.
#[derive(Clone, Copy, Debug, Default)]
pub struct PrefsPrivacyStore;

impl PrefsPrivacyStore {
    pub fn set_settings(&self, settings: &ProPrivacySettings) { prefs::set_data(SETTINGS_KEY, &settings.encode()); }

    /// Saves the rules as stored (readable and unreadable).
    pub fn set_stored_rules(&self, rules: &StoredRedactionRules) { prefs::set_data(RULES_KEY, &rules.encode()); }

    /// Saves the readable rules, keeping the unreadable ones as stored.
    pub fn set_rules(&self, rules: Vec<CustomRedactionRule>) { self.set_stored_rules(&self.stored_rules().with_rules(rules)); }
}

impl PrivacyStore for PrefsPrivacyStore {
    fn settings(&self) -> ProPrivacySettings { prefs::data(SETTINGS_KEY).map(|bytes| ProPrivacySettings::decode(&bytes)).unwrap_or_default() }

    /// No rules stored is no rules (not an unreadable list).
    fn stored_rules(&self) -> StoredRedactionRules { prefs::data(RULES_KEY).map(|bytes| StoredRedactionRules::decode(&bytes)).unwrap_or_default() }
}

// MARK: - Identity

// SystemConfiguration: `SCDynamicStoreCopyComputerName` and `SCDynamicStoreCopyLocalHostName`
// read the local configuration (no DNS lookup); a null store uses a temporary session.
#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCopyComputerName(store: *const std::ffi::c_void, encoding: *mut u32) -> *mut CFString;
    fn SCDynamicStoreCopyLocalHostName(store: *const std::ffi::c_void) -> *mut CFString;
}

/// This Mac's user and names, plus the user's own terms. Thread-safe and local.
pub fn current_identity(settings: &ProPrivacySettings) -> IdentityTerms {
    autoreleasepool(|_| {
        let full_name = objc2_foundation::NSFullUserName().to_string();
        let account_name = objc2_foundation::NSUserName().to_string();
        // SAFETY: a null store and a null encoding are allowed; the result follows the Copy rule
        // (owned by the caller) and is null when there's no name.
        let computer_name = owned_string(unsafe { SCDynamicStoreCopyComputerName(std::ptr::null(), std::ptr::null_mut()) });
        // SAFETY: as above.
        let local_host_name = owned_string(unsafe { SCDynamicStoreCopyLocalHostName(std::ptr::null()) });
        IdentityTerms {
            full_name: Some(full_name).filter(|n| !n.is_empty()),
            account_name: Some(account_name).filter(|n| !n.is_empty()),
            computer_name,
            local_host_name,
            extra_terms: settings.identity_terms.clone(),
        }
    })
}

/// A CFString returned by a Copy function, released after reading.
fn owned_string(pointer: *mut CFString) -> Option<String> {
    let pointer = std::ptr::NonNull::new(pointer)?;
    // SAFETY: the pointer comes from a Copy function: we own one reference, released on drop.
    let string: CFRetained<CFString> = unsafe { CFRetained::from_raw(pointer) };
    Some(string.to_string()).filter(|s| !s.is_empty())
}

// MARK: - Image Detectors

/// Faces with Vision, over the whole image and its tiles (small faces are missed on a full Retina
/// capture otherwise). Rectangles only: no landmarks, no attributes.
pub struct VisionFaceDetector {
    store: Arc<dyn PrivacyStore>,
}

impl VisionFaceDetector {
    pub fn new(store: Arc<dyn PrivacyStore>) -> VisionFaceDetector { VisionFaceDetector { store } }
}

impl SensitiveContentDetecting<VisionImage> for VisionFaceDetector {
    fn id(&self) -> &str { FaceDetector::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }
    fn uses_text(&self) -> bool { false }

    fn detect(&self, image: &VisionImage, _: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if !self.store.settings().detects_faces {
            return Ok(Vec::new());
        }
        let size = image.size();
        let mut faces = Vec::new();
        for area in RecognitionTiling::areas(size) {
            cancel.check()?;
            faces.extend(vision::faces_in(image, area, cancel)?);
        }
        Ok(FaceDetector::proposals(&faces, size))
    }
}

/// QR codes and barcodes with the reader of Scan QR Code (every copy, binary-only codes, tiles on
/// large images); secrets in their payload get a solid fill.
pub struct VisionCodeDetector {
    store: Arc<dyn PrivacyStore>,
}

impl VisionCodeDetector {
    pub fn new(store: Arc<dyn PrivacyStore>) -> VisionCodeDetector { VisionCodeDetector { store } }
}

impl SensitiveContentDetecting<VisionImage> for VisionCodeDetector {
    fn id(&self) -> &str { CodeDetector::IDENTIFIER }
    fn required_feature(&self) -> Option<&str> { Some(SMART_REDACTION) }
    fn uses_text(&self) -> bool { false }

    fn detect(&self, image: &VisionImage, _: Option<&TextDocument>, cancel: &Cancel) -> Result<Vec<RedactionProposal>, DetectionError> {
        if !self.store.settings().detects_codes {
            return Ok(Vec::new());
        }
        let codes = vision::all_codes(image, cancel)?;
        Ok(CodeDetector::proposals(&codes, image.size()))
    }
}

// MARK: - Detectors

/// The free text detector and the Smart Redaction detectors, wired to this Mac.
pub struct PrivacyDetectors {
    pub core: CoreSensitiveTextDetector,
    pub lenient: LenientPatternDetector,
    pub data_detection: DataDetectionDetector,
    pub identity: IdentityDetector,
    pub custom_rules: CustomRuleDetector,
    pub person_names: PersonNameDetector,
    pub faces: VisionFaceDetector,
    pub codes: VisionCodeDetector,
}

impl PrivacyDetectors {
    /// Detectors reading `store` (`Arc::new(PrefsPrivacyStore)` in the app) and hiding this
    /// Mac's identity.
    pub fn new(store: Arc<dyn PrivacyStore>) -> PrivacyDetectors { PrivacyDetectors::with_identity(store, Arc::new(current_identity)) }

    /// Detectors hiding the identity `identity` gives (tests, previews).
    pub fn with_identity(store: Arc<dyn PrivacyStore>, identity: IdentitySource) -> PrivacyDetectors {
        PrivacyDetectors {
            core: CoreSensitiveTextDetector::default(),
            lenient: LenientPatternDetector,
            data_detection: DataDetectionDetector::new(store.clone(), Arc::new(data_detector::detect)),
            identity: IdentityDetector::new(store.clone(), identity),
            custom_rules: CustomRuleDetector::new(store.clone()),
            person_names: PersonNameDetector::new(store.clone(), Arc::new(natural_language::personal_names)),
            faces: VisionFaceDetector::new(store.clone()),
            codes: VisionCodeDetector::new(store),
        }
    }

    /// Every detector in merge priority order: the free text detector, then lenient patterns,
    /// data detection, identity, custom rules, person names, faces, codes.
    pub fn all(&self) -> Vec<&dyn SensitiveContentDetecting<VisionImage>> {
        vec![&self.core, &self.lenient, &self.data_detection, &self.identity, &self.custom_rules, &self.person_names, &self.faces, &self.codes]
    }

    /// The detectors the user may use: free ones, and paid ones whose feature `is_unlocked` accepts.
    pub fn unlocked(&self, is_unlocked: impl Fn(&str) -> bool) -> Vec<&dyn SensitiveContentDetecting<VisionImage>> {
        SensitiveContentScanner::unlocked(&self.all(), is_unlocked)
    }

    /// Checks `bitmap` with the detectors `is_unlocked` allows, reusing `text` if it was already
    /// recognized with the detection options. Fails with `DetectionError::Cancelled` when cancelled.
    pub fn scan(
        &self,
        bitmap: &Bitmap,
        is_unlocked: impl Fn(&str) -> bool,
        text: Option<TextDocument>,
        options: SensitiveContentScanOptions,
        cancel: &Cancel,
    ) -> Result<PrivacyReport, DetectionError> {
        let image = VisionImage::new(bitmap).ok_or_else(|| DetectionError::Failed("The image couldn’t be read.".into()))?;
        PrivacyScanner::scan(&image, &self.unlocked(is_unlocked), text, options, cancel)
    }
}

#[cfg(test)]
#[path = "privacy_scan_tests.rs"]
mod tests;
