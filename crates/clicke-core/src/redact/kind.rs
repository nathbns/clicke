//! What a detected area contains (`RedactionKind`), and the areas detectors propose to hide
//! (`RedactionProposal`). Ported from `SensitiveContent.swift`, `SensitiveTextPatterns.swift`
//! (`SensitiveTextKind`) and `RedactionKind+Presentation.swift`.

use serde::{Deserialize, Serialize};

use crate::text::Rect;

/// Kinds of sensitive text the free patterns recognize (Swift `SensitiveTextKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SensitiveTextKind {
    Email,
    PhoneNumber,
    PaymentCard,
    IpAddress,
    SecretUrl,
    AccessToken,
    Iban,
}

impl SensitiveTextKind {
    pub const ALL: [SensitiveTextKind; 7] = [
        SensitiveTextKind::Email,
        SensitiveTextKind::PhoneNumber,
        SensitiveTextKind::PaymentCard,
        SensitiveTextKind::IpAddress,
        SensitiveTextKind::SecretUrl,
        SensitiveTextKind::AccessToken,
        SensitiveTextKind::Iban,
    ];

    /// Secrets and financial numbers: blurred or pixelated text can sometimes be recovered, so
    /// these are always hidden with a solid fill.
    pub fn needs_solid_fill(self) -> bool { RedactionKind::from(self).needs_solid_fill() }

    /// The fill the redaction sheet suggests: solid for secrets, phone numbers and IP addresses.
    pub fn prefers_solid_fill(self) -> bool { RedactionKind::from(self).prefers_solid_fill() }

    /// The Swift raw value ("email", "secretURL"…).
    pub fn raw_value(self) -> &'static str { RedactionKind::from(self).raw_value() }
}

/// What a detected area contains. Serialized as the Swift raw values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RedactionKind {
    // Found by the free text detector (`SensitiveTextKind`).
    #[serde(rename = "email")]
    Email,
    #[serde(rename = "phoneNumber")]
    PhoneNumber,
    #[serde(rename = "paymentCard")]
    PaymentCard,
    #[serde(rename = "ipAddress")]
    IpAddress,
    #[serde(rename = "secretURL")]
    SecretUrl,
    #[serde(rename = "accessToken")]
    AccessToken,
    #[serde(rename = "iban")]
    Iban,
    // Found by additional detectors.
    #[serde(rename = "password")]
    Password,
    #[serde(rename = "personName")]
    PersonName,
    #[serde(rename = "postalAddress")]
    PostalAddress,
    #[serde(rename = "face")]
    Face,
    #[serde(rename = "barcode")]
    Barcode,
    #[serde(rename = "identity")]
    Identity,
    #[serde(rename = "customRule")]
    CustomRule,
    #[serde(rename = "other")]
    Other,
}

impl RedactionKind {
    /// Every kind, in the Swift declaration order (`allCases`).
    pub const ALL: [RedactionKind; 15] = [
        RedactionKind::Email,
        RedactionKind::PhoneNumber,
        RedactionKind::PaymentCard,
        RedactionKind::IpAddress,
        RedactionKind::SecretUrl,
        RedactionKind::AccessToken,
        RedactionKind::Iban,
        RedactionKind::Password,
        RedactionKind::PersonName,
        RedactionKind::PostalAddress,
        RedactionKind::Face,
        RedactionKind::Barcode,
        RedactionKind::Identity,
        RedactionKind::CustomRule,
        RedactionKind::Other,
    ];

    /// The Swift raw value, as stored and as the stable sort key of breakdowns.
    pub fn raw_value(self) -> &'static str {
        match self {
            RedactionKind::Email => "email",
            RedactionKind::PhoneNumber => "phoneNumber",
            RedactionKind::PaymentCard => "paymentCard",
            RedactionKind::IpAddress => "ipAddress",
            RedactionKind::SecretUrl => "secretURL",
            RedactionKind::AccessToken => "accessToken",
            RedactionKind::Iban => "iban",
            RedactionKind::Password => "password",
            RedactionKind::PersonName => "personName",
            RedactionKind::PostalAddress => "postalAddress",
            RedactionKind::Face => "face",
            RedactionKind::Barcode => "barcode",
            RedactionKind::Identity => "identity",
            RedactionKind::CustomRule => "customRule",
            RedactionKind::Other => "other",
        }
    }

    pub fn from_raw_value(raw: &str) -> Option<RedactionKind> { RedactionKind::ALL.into_iter().find(|k| k.raw_value() == raw) }

    /// Secrets and financial numbers: always hidden with a solid fill.
    pub fn needs_solid_fill(self) -> bool {
        matches!(
            self,
            RedactionKind::AccessToken | RedactionKind::SecretUrl | RedactionKind::PaymentCard | RedactionKind::Iban | RedactionKind::Password
        )
    }

    /// The fill the redaction sheet suggests: solid for secrets, and for phone numbers and IP
    /// addresses, whose few digits can be guessed back from a mosaic.
    pub fn prefers_solid_fill(self) -> bool {
        self.needs_solid_fill() || self == RedactionKind::PhoneNumber || self == RedactionKind::IpAddress
    }

    /// Whether the area is text (not a face or a code), so its value can be replaced in copied text.
    pub fn is_text(self) -> bool { !matches!(self, RedactionKind::Face | RedactionKind::Barcode) }

    /// What one found item is, for lists ("Email address"). English source text, the
    /// localization key of the app's main table.
    pub fn item_name(self) -> &'static str {
        match self {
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
            RedactionKind::Identity => "Identity detail",
            RedactionKind::CustomRule => "Custom rule match",
            RedactionKind::Other => "Other item",
        }
    }

    /// The items of this kind, as a group of the findings list ("Email addresses"). English
    /// source text.
    pub fn group_name(self) -> &'static str {
        match self {
            RedactionKind::Email => "Email addresses",
            RedactionKind::PhoneNumber => "Phone numbers",
            RedactionKind::PaymentCard => "Card numbers",
            RedactionKind::IpAddress => "IP addresses",
            RedactionKind::SecretUrl => "Links with secrets",
            RedactionKind::AccessToken => "Keys and tokens",
            RedactionKind::Iban => "IBANs",
            RedactionKind::Password => "Passwords",
            RedactionKind::PersonName => "Names",
            RedactionKind::PostalAddress => "Postal addresses",
            RedactionKind::Face => "Faces",
            RedactionKind::Barcode => "QR codes and barcodes",
            RedactionKind::Identity => "Identity details",
            RedactionKind::CustomRule => "Custom rule matches",
            RedactionKind::Other => "Other items",
        }
    }

    /// The SF Symbol of the kind.
    pub fn symbol_name(self) -> &'static str {
        match self {
            RedactionKind::Email => "envelope",
            RedactionKind::PhoneNumber => "phone",
            RedactionKind::PaymentCard => "creditcard",
            RedactionKind::IpAddress => "network",
            RedactionKind::SecretUrl => "link",
            RedactionKind::AccessToken => "key",
            RedactionKind::Iban => "building.columns",
            RedactionKind::Password => "lock",
            RedactionKind::PersonName => "person",
            RedactionKind::PostalAddress => "mappin.and.ellipse",
            RedactionKind::Face => "face.smiling",
            RedactionKind::Barcode => "qrcode",
            RedactionKind::Identity => "person.text.rectangle",
            RedactionKind::CustomRule => "text.magnifyingglass",
            RedactionKind::Other => "eye.slash",
        }
    }
}

impl From<SensitiveTextKind> for RedactionKind {
    fn from(kind: SensitiveTextKind) -> Self {
        match kind {
            SensitiveTextKind::Email => RedactionKind::Email,
            SensitiveTextKind::PhoneNumber => RedactionKind::PhoneNumber,
            SensitiveTextKind::PaymentCard => RedactionKind::PaymentCard,
            SensitiveTextKind::IpAddress => RedactionKind::IpAddress,
            SensitiveTextKind::SecretUrl => RedactionKind::SecretUrl,
            SensitiveTextKind::AccessToken => RedactionKind::AccessToken,
            SensitiveTextKind::Iban => RedactionKind::Iban,
        }
    }
}

/// An area that should probably be hidden.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactionProposal {
    pub kind: RedactionKind,
    /// Pixels of the image, top-left origin, already padded.
    pub rect: Rect,
    /// 0…1.
    pub confidence: f32,
    /// Which detector found it (`SensitiveContentDetecting::id`).
    pub detector_id: String,
    /// The matched text, when the area is text. Kept in memory only, never logged or persisted.
    pub matched_text: Option<String>,
    /// Other readings of the same text (recognition candidates). Same rules as `matched_text`.
    pub other_readings: Vec<String>,
    /// The area holds a secret although its kind usually doesn't (a QR code holding a 2FA seed).
    pub is_secret: bool,
}

impl RedactionProposal {
    /// A proposal with Swift's defaults: confidence 1, no detector, no text, not a secret.
    pub fn new(kind: RedactionKind, rect: Rect) -> RedactionProposal {
        RedactionProposal {
            kind,
            rect,
            confidence: 1.0,
            detector_id: String::new(),
            matched_text: None,
            other_readings: Vec::new(),
            is_secret: false,
        }
    }

    pub fn with_detector(mut self, id: &str) -> RedactionProposal {
        self.detector_id = id.to_owned();
        self
    }

    pub fn with_text(mut self, text: impl Into<String>) -> RedactionProposal {
        self.matched_text = Some(text.into());
        self
    }

    pub fn with_confidence(mut self, confidence: f32) -> RedactionProposal {
        self.confidence = confidence;
        self
    }

    pub fn with_secret(mut self, is_secret: bool) -> RedactionProposal {
        self.is_secret = is_secret;
        self
    }

    /// Whether the area must be hidden with a solid fill.
    pub fn needs_solid_fill(&self) -> bool { self.kind.needs_solid_fill() || self.is_secret }

    /// The fill the redaction sheet suggests.
    pub fn prefers_solid_fill(&self) -> bool { self.kind.prefers_solid_fill() || self.is_secret }

    /// Every known reading of the text, most likely first, without duplicates or empty ones.
    pub fn readings(&self) -> Vec<String> {
        let mut readings: Vec<String> = Vec::new();
        for reading in self.matched_text.iter().chain(&self.other_readings) {
            if !reading.is_empty() && !readings.contains(reading) {
                readings.push(reading.clone());
            }
        }
        readings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_keep_their_swift_raw_values() {
        assert_eq!(serde_json::to_string(&RedactionKind::SecretUrl).unwrap(), "\"secretURL\"");
        assert_eq!(serde_json::from_str::<RedactionKind>("\"phoneNumber\"").unwrap(), RedactionKind::PhoneNumber);
        for kind in RedactionKind::ALL {
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{}\"", kind.raw_value()));
            assert_eq!(RedactionKind::from_raw_value(kind.raw_value()), Some(kind));
        }
        for kind in SensitiveTextKind::ALL {
            assert_eq!(RedactionKind::from(kind).raw_value(), kind.raw_value());
        }
    }

    #[test]
    fn fills_follow_the_kind_and_the_secret_flag() {
        let solid: Vec<_> = RedactionKind::ALL.into_iter().filter(|k| k.needs_solid_fill()).collect();
        assert_eq!(
            solid,
            [RedactionKind::PaymentCard, RedactionKind::SecretUrl, RedactionKind::AccessToken, RedactionKind::Iban, RedactionKind::Password]
        );
        assert!(RedactionKind::PhoneNumber.prefers_solid_fill() && !RedactionKind::PhoneNumber.needs_solid_fill());
        assert!(!RedactionKind::Face.is_text() && !RedactionKind::Barcode.is_text() && RedactionKind::Email.is_text());
        let code = RedactionProposal::new(RedactionKind::Barcode, Rect::new(0.0, 0.0, 1.0, 1.0)).with_secret(true);
        assert!(code.needs_solid_fill() && code.prefers_solid_fill());
        assert!(SensitiveTextKind::Iban.needs_solid_fill() && !SensitiveTextKind::Email.prefers_solid_fill());
    }

    #[test]
    fn readings_drop_duplicates_and_empty_ones() {
        let mut proposal = RedactionProposal::new(RedactionKind::Email, Rect::default()).with_text("a@b.io");
        proposal.other_readings = vec!["".into(), "a@b.io".into(), "a@h.io".into()];
        assert_eq!(proposal.readings(), ["a@b.io", "a@h.io"]);
    }

    #[test]
    fn every_kind_has_names_and_a_symbol() {
        for kind in RedactionKind::ALL {
            assert!(!kind.item_name().is_empty() && !kind.group_name().is_empty() && !kind.symbol_name().is_empty());
        }
        assert_eq!(RedactionKind::Barcode.group_name(), "QR codes and barcodes");
    }
}
