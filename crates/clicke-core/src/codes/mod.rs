//! QR codes and barcodes: what a scanned code contains (Swift `CodePayload.swift`), the files
//! handed to Calendar and Contacts (`HandoffFiles.swift`) and what the Scan Codes panel shows
//! (`ScannedCodesView.swift`, `ScanCodesTool.swift`).
//!
//! Recognized payloads are never logged.

mod cards;
pub mod files;
pub mod panel;
mod parser;
pub mod url;
pub mod wallet;

pub use cards::{ContentLine, civil_from_days, content_lines, days_from_civil, unescaped};
pub use files::{CALENDAR_BUNDLE_ID, CONTACTS_BUNDLE_ID, Day, FixedOffset, IcsEvent, TimeZones, escaped, ics, ics_for_event, vcf};
pub use panel::{CodeAction, CodeDetails, DetailRow, DetailValue, LOCALIZED_SYMBOLOGY_NAMES, copy_all_text, display_name, symbology_name};
pub use parser::{CREDENTIAL_KEYS, SHORTENER_HOSTS, carries_credentials, is_openable_web_url, is_short_link, mecard_fields, parse};
pub use url::{QueryItem, Url};

use crate::text::Rect;

/// A QR code or barcode found in an image.
#[derive(Clone, Debug, PartialEq)]
pub struct ScannedCode {
    /// Display name of the symbology ("QR Code", "EAN-13"), English source text.
    pub symbology: String,
    /// The text of the code (empty for a code that holds only binary data).
    pub payload: String,
    /// Pixels of the image, top-left origin.
    pub rect: Rect,
    /// Vision's confidence, 0…1.
    pub confidence: f32,
}

impl ScannedCode {
    /// What the code contains, parsed from its text.
    pub fn content(&self) -> CodePayload { parse(&self.payload) }
}

/// Whether the text of a code is a secret: shown hidden, never copied automatically, copied
/// concealed, and hidden with a solid fill by redaction. Prefix-based (pure):
/// - `otpauth:` and `otpauth-migration:` (two-factor setup and export);
/// - `WIFI:`, with or without a network name;
/// - `LPA:` (eSIM activation);
/// - wallet private keys and recovery phrases, Nostr secret keys, PEM private keys;
/// - links whose query, fragment or user part carries a token, key or password.
pub fn is_secret(payload: &str) -> bool { parse(payload).is_secret() }

/// What a code contains, parsed from its text.
#[derive(Clone, Debug, PartialEq)]
pub enum CodePayload {
    Link(Url),
    Wifi(WifiNetwork),
    Email { address: String, subject: Option<String> },
    Phone(String),
    Sms { number: String, body: Option<String> },
    Location { latitude: f64, longitude: f64 },
    /// A vCard or MECARD contact.
    Contact(ContactCard),
    /// An iCalendar event (`BEGIN:VEVENT`, alone or in a `VCALENDAR`).
    Event(CalendarEvent),
    /// A two-factor setup code (`otpauth://`). The secret it holds isn't kept here; the payload
    /// is only copied, concealed.
    OneTimePassword { issuer: Option<String>, account: Option<String> },
    /// Another kind of secret: hidden, copied concealed, never opened.
    Secret(SecretKind),
    /// A SEPA credit transfer (EPC QR code, "GiroCode").
    SepaTransfer(SepaTransfer),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiNetwork {
    /// Empty when the code doesn't name the network.
    pub ssid: String,
    pub password: Option<String>,
    /// "WPA", "WEP", "nopass"…
    pub security: Option<String>,
    pub is_hidden: bool,
}

/// The fields of a contact card that are handed to Contacts (nothing else of the code is).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactCard {
    /// Full name, as shown.
    pub name: Option<String>,
    pub given_name: Option<String>,
    pub family_name: Option<String>,
    pub organization: Option<String>,
    pub phone_numbers: Vec<String>,
    pub email_addresses: Vec<String>,
    pub address: Option<PostalAddress>,
    /// A web page (`http` or `https` only).
    pub url: Option<Url>,
}

impl ContactCard {
    /// Nothing to add to Contacts.
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.organization.is_none()
            && self.phone_numbers.is_empty()
            && self.email_addresses.is_empty()
            && self.address.is_none()
            && self.url.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostalAddress {
    pub street: Option<String>,
    pub city: Option<String>,
    pub region: Option<String>,
    pub postal_code: Option<String>,
    pub country: Option<String>,
}

impl PostalAddress {
    /// One line for display ("12 rue de Rivoli, 75001 Paris, France").
    pub fn formatted(&self) -> String {
        let locality: Vec<&str> = [self.postal_code.as_deref(), self.city.as_deref()].into_iter().flatten().collect();
        let locality = locality.join(" ");
        let locality = (!locality.is_empty()).then_some(locality.as_str());
        let parts: Vec<&str> = [self.street.as_deref(), locality, self.region.as_deref(), self.country.as_deref()].into_iter().flatten().collect();
        parts.join(", ")
    }
}

/// The fields of an event that are handed to Calendar (nothing else of the code is: no
/// organizer, attendees, alarms or attachments).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CalendarEvent {
    pub title: Option<String>,
    /// As written in the code: resolved to an instant with [`TimeZones`].
    pub start: Option<EventDate>,
    pub end: Option<EventDate>,
    pub is_all_day: bool,
    pub location: Option<String>,
    pub notes: Option<String>,
}

impl CalendarEvent {
    /// Seconds since 1970 of the start (`Date` in Swift).
    pub fn start_instant(&self, zones: &dyn TimeZones) -> Option<f64> { self.start.as_ref().map(|d| zones.instant(d)) }

    pub fn end_instant(&self, zones: &dyn TimeZones) -> Option<f64> { self.end.as_ref().map(|d| zones.instant(d)) }
}

/// An iCalendar date or date-time as written (`20261115`, `20261115T100000`,
/// `20261115T100000Z`): an instant only once its zone is known (core has no time zone data).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// `20261115`: midnight of that day.
    pub date_only: bool,
    pub zone: EventZone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventZone {
    /// `…Z`.
    Utc,
    /// `TZID=Europe/Paris`. A name the system doesn't know means the user's zone, as in Swift.
    Named(String),
    /// No zone: the user's.
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SecretKind {
    /// `otpauth-migration:`: every account of an authenticator app.
    AuthenticatorExport,
    /// `LPA:`: an eSIM activation code, which installs the phone line on another device.
    ESimActivation,
    /// A wallet private key (WIF, extended or hex), a Nostr secret key or a PEM private key.
    PrivateKey,
    /// A wallet recovery phrase (12 to 24 seed words).
    RecoveryPhrase,
    /// A link of another kind (an app link…) carrying a token, key or password.
    Credentials,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SepaTransfer {
    pub beneficiary: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    /// As written in the code ("EUR12.30").
    pub amount: Option<String>,
    pub reference: Option<String>,
}

impl CodePayload {
    /// Whether the code holds a secret (see [`is_secret`]).
    pub fn is_secret(&self) -> bool {
        match self {
            CodePayload::Wifi(_) | CodePayload::OneTimePassword { .. } | CodePayload::Secret(_) => true,
            CodePayload::Link(url) => carries_credentials(url),
            _ => false,
        }
    }

    /// The text copied by default: the link, address, number or text itself (`None` for secrets
    /// and structured payloads).
    pub fn primary_value(&self) -> Option<String> {
        match self {
            CodePayload::Link(url) => Some(url.as_str().to_string()),
            CodePayload::Email { address, .. } => Some(address.clone()),
            CodePayload::Phone(number) | CodePayload::Sms { number, .. } => Some(number.clone()),
            CodePayload::Location { latitude, longitude } => Some(format!("{}, {}", swift_double(*latitude), swift_double(*longitude))),
            CodePayload::SepaTransfer(transfer) => transfer.iban.clone(),
            CodePayload::Text(text) => Some(text.clone()),
            CodePayload::Wifi(_) | CodePayload::Contact(_) | CodePayload::Event(_) | CodePayload::OneTimePassword { .. } | CodePayload::Secret(_) => None,
        }
    }

    /// A URL that can be opened for the user (only after they click): web links, new message,
    /// call, Maps. Other schemes are copy-only.
    pub fn openable_url(&self) -> Option<Url> {
        let dial = |number: &str| number.chars().filter(|&c| c.is_numeric() || c == '+').collect::<String>();
        match self {
            CodePayload::Link(url) => is_openable_web_url(url).then(|| url.clone()),
            CodePayload::Email { address, subject } => {
                let mut text = format!("mailto:{}", url::encode_path(address));
                if let Some(subject) = subject {
                    text.push_str(&format!("?subject={}", url::encode_query_item(subject)));
                }
                Url::parse(&text)
            }
            CodePayload::Phone(number) => Url::parse(&format!("tel:{}", dial(number))),
            CodePayload::Sms { number, .. } => Url::parse(&format!("sms:{}", dial(number))),
            CodePayload::Location { latitude, longitude } => {
                let (lat, lon) = (swift_double(*latitude), swift_double(*longitude));
                Url::parse(&format!("https://maps.apple.com/?ll={lat},{lon}&q={lat},{lon}"))
            }
            _ => None,
        }
    }
}

/// A `Double` as Swift's `description` writes it: `2.0`, `48.8566`, `1e-05`, `1e+16`.
pub fn swift_double(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.into();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    // Shortest digits that read back as the same value, and the decimal exponent.
    let scientific = format!("{:e}", value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if value < 0.0 { "-" } else { "" };
    if exponent < -4 || value.abs() > 9_007_199_254_740_992.0 {
        let fraction = if digits.len() > 1 { format!(".{}", &digits[1..]) } else { String::new() };
        let exponent_sign = if exponent < 0 { '-' } else { '+' };
        format!("{sign}{}{fraction}e{exponent_sign}{:02}", &digits[..1], exponent.abs())
    } else if exponent < 0 {
        format!("{sign}0.{}{digits}", "0".repeat((-exponent - 1) as usize))
    } else {
        let whole = exponent as usize + 1;
        if digits.len() <= whole {
            format!("{sign}{digits}{}.0", "0".repeat(whole - digits.len()))
        } else {
            format!("{sign}{}.{}", &digits[..whole], &digits[whole..])
        }
    }
}

#[cfg(test)]
mod tests;
