//! What the Scan Codes panel shows for each code, as data (Swift `ScannedCodesView.swift` and
//! the pure parts of `ScanCodesTool.swift`). Every `&'static str` title, label and note is an
//! English source string: the exact `tr()` key.

use super::files::vcf;
use super::{CalendarEvent, CodePayload, EventDate, ScannedCode, SecretKind, Url, is_openable_web_url, is_short_link, swift_double};

/// Display name of a Vision symbology from its raw value (`VNBarcodeSymbologyQR` or `QR`).
/// English source text: the names in [`LOCALIZED_SYMBOLOGY_NAMES`] are `tr` keys, the others
/// proper names shown as they are.
pub fn symbology_name(raw: &str) -> &'static str {
    match raw.strip_prefix("VNBarcodeSymbology").unwrap_or(raw) {
        "QR" => "QR Code",
        "MicroQR" => "Micro QR Code",
        "Aztec" => "Aztec Code",
        "DataMatrix" => "Data Matrix",
        "PDF417" => "PDF417",
        "MicroPDF417" => "MicroPDF417",
        "EAN8" => "EAN-8",
        "EAN13" => "EAN-13",
        "UPCE" => "UPC-E",
        "Code39" | "Code39Checksum" | "Code39FullASCII" | "Code39FullASCIIChecksum" => "Code 39",
        "Code93" | "Code93i" => "Code 93",
        "Code128" => "Code 128",
        "I2of5" | "I2of5Checksum" => "Interleaved 2 of 5",
        "ITF14" => "ITF-14",
        "Codabar" => "Codabar",
        "GS1DataBar" | "GS1DataBarExpanded" | "GS1DataBarLimited" => "GS1 DataBar",
        "MSIPlessey" => "MSI Plessey",
        _ => "Barcode",
    }
}

/// The symbology names that are localized (`String(localized:)` in Swift).
pub const LOCALIZED_SYMBOLOGY_NAMES: [&str; 4] = ["QR Code", "Micro QR Code", "Aztec Code", "Barcode"];

/// The host of a link ("www.apple.com"), or the whole short link ("bit.ly/3xYz"), whose host
/// says nothing about the destination (`ScanCodesTool.displayName(of:)`).
pub fn display_name(url: &Url) -> String {
    let Some(host) = url.host().filter(|h| !h.is_empty()) else { return url.as_str().to_string() };
    if !is_short_link(url) {
        return host.to_string();
    }
    let path = url.path();
    if path.chars().count() > 1 { format!("{host}{path}") } else { host.to_string() }
}

/// Every code except secrets, one per line ("Copy All"); `None` when nothing is left.
pub fn copy_all_text(codes: &[ScannedCode]) -> Option<String> {
    let values: Vec<String> = codes
        .iter()
        .filter_map(|code| {
            let content = code.content();
            (!content.is_secret()).then(|| content.primary_value().unwrap_or_else(|| code.payload.clone()))
        })
        .collect();
    (!values.is_empty()).then(|| values.join("\n"))
}

/// A value shown in a code's row.
#[derive(Clone, Debug, PartialEq)]
pub enum DetailValue {
    /// Selectable, up to 4 lines, truncated in the middle.
    Text(String),
    /// A localized placeholder (a `tr` key: "Unnamed Network", "Contact Card"…).
    Localized(&'static str),
    /// A secret: 8 dots ("••••••••", accessibility label "Hidden") until Show is clicked, then
    /// the text in monospace. Show and Hide are link buttons.
    Hidden(String),
    /// Selectable monospaced text (IBAN).
    Monospaced(String),
    /// A date of an event: the complete date with the user's locale, plus the short time unless
    /// `all_day` (`clicke_mac::dates`).
    Date { date: EventDate, all_day: bool },
    /// Up to 3 lines, truncated at the end (event notes).
    Notes(String),
}

/// A row: the main value (no label) or a labeled field (`LabeledContent`).
#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    /// A `tr` key ("Security", "Password"…), `None` for the main value.
    pub label: Option<&'static str>,
    pub value: DetailValue,
}

/// What a code's row shows below its title: rows, then a secondary note.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CodeDetails {
    pub rows: Vec<DetailRow>,
    /// A `tr` key with typographic apostrophes, shown in secondary callout text.
    pub note: Option<&'static str>,
}

/// A button of a code's row, in order (right-aligned).
#[derive(Clone, Debug, PartialEq)]
pub enum CodeAction {
    /// `ToolHandoff.open(url)`. `help` is the tooltip ("Open Link" shows the link).
    Open { title: &'static str, url: Url, help: Option<String> },
    /// `ToolHandoff.showInMaps(query)`, query "lat,lon".
    ShowInMaps { title: &'static str, query: String },
    /// "Add to Contacts…": `Contact.vcf` opened with Contacts ([`super::CONTACTS_BUNDLE_ID`]).
    AddToContacts { title: &'static str, vcf: String },
    /// "Add to Calendar…": `Event.ics` opened with Calendar ([`super::CALENDAR_BUNDLE_ID`]),
    /// built when clicked with [`super::ics_for_event`] (untitled: `tr("Event")`).
    AddToCalendar { title: &'static str, event: CalendarEvent },
    /// A copy button. `concealed`: copied without being kept by clipboard managers.
    /// `is_primary`: `text` is the code's primary value, so the button starts as "copied" when
    /// this code was copied as the panel opened.
    Copy { title: &'static str, text: String, concealed: bool, is_primary: bool },
}

/// File names of the hand-off files.
pub const CONTACT_FILE_NAME: &str = "Contact.vcf";
pub const EVENT_FILE_NAME: &str = "Event.ics";

impl CodePayload {
    /// The row title (`ScannedCodesView.title(of:)`), a `tr` key.
    pub fn title(&self) -> &'static str {
        match self {
            CodePayload::Link(_) => "Link",
            CodePayload::Wifi(_) => "Wi-Fi Network",
            CodePayload::Email { .. } => "Email Address",
            CodePayload::Phone(_) => "Phone Number",
            CodePayload::Sms { .. } => "Text Message",
            CodePayload::Location { .. } => "Location",
            CodePayload::Contact(_) => "Contact",
            CodePayload::Event(_) => "Event",
            CodePayload::OneTimePassword { .. } => "Two-Factor Setup Code",
            CodePayload::Secret(SecretKind::AuthenticatorExport) => "Authenticator Export",
            CodePayload::Secret(SecretKind::ESimActivation) => "eSIM Activation Code",
            CodePayload::Secret(SecretKind::PrivateKey) => "Private Key",
            CodePayload::Secret(SecretKind::RecoveryPhrase) => "Recovery Phrase",
            CodePayload::Secret(SecretKind::Credentials) => "Link with Credentials",
            CodePayload::SepaTransfer(_) => "Bank Transfer",
            CodePayload::Text(_) => "Text",
        }
    }

    /// The SF Symbol of the row title.
    pub fn symbol(&self) -> &'static str {
        match self {
            CodePayload::Link(_) => "link",
            CodePayload::Wifi(_) => "wifi",
            CodePayload::Email { .. } => "envelope",
            CodePayload::Phone(_) => "phone",
            CodePayload::Sms { .. } => "message",
            CodePayload::Location { .. } => "map",
            CodePayload::Contact(_) => "person.crop.rectangle",
            CodePayload::Event(_) => "calendar",
            CodePayload::OneTimePassword { .. } => "key",
            CodePayload::Secret(SecretKind::ESimActivation) => "simcard",
            CodePayload::Secret(_) => "key",
            CodePayload::SepaTransfer(_) => "banknote",
            CodePayload::Text(_) => "text.alignleft",
        }
    }

    /// What the row shows (`ScannedCodesView.details(of:payload:index:)`). `payload` is the
    /// code's text (shown hidden for secrets).
    pub fn details(&self, payload: &str) -> CodeDetails {
        let main = |value: DetailValue| DetailRow { label: None, value };
        let text = |s: &str| main(DetailValue::Text(s.to_string()));
        let field = |label: &'static str, value: DetailValue| DetailRow { label: Some(label), value };
        let plain = |label: &'static str, s: &str| field(label, DetailValue::Text(s.to_string()));
        let mut rows = Vec::new();
        let mut note = None;
        match self {
            CodePayload::Link(url) => {
                rows.push(text(url.as_str()));
                note = if self.is_secret() {
                    Some("This link contains a token, key or password. It’s copied without being kept by clipboard managers.")
                } else if is_short_link(url) {
                    Some("Short link: the destination is unknown until it’s opened.")
                } else if !is_openable_web_url(url) {
                    Some("This kind of link can only be copied.")
                } else {
                    None
                };
            }
            CodePayload::Wifi(network) => {
                rows.push(if network.ssid.is_empty() { main(DetailValue::Localized("Unnamed Network")) } else { text(&network.ssid) });
                if let Some(security) = network.security.as_deref().filter(|s| s.to_lowercase() != "nopass") {
                    rows.push(plain("Security", security));
                }
                if let Some(password) = &network.password {
                    rows.push(field("Password", DetailValue::Hidden(password.clone())));
                }
            }
            CodePayload::Email { address, subject } => {
                rows.push(text(address));
                if let Some(subject) = subject {
                    rows.push(plain("Subject", subject));
                }
            }
            CodePayload::Phone(number) => rows.push(text(number)),
            CodePayload::Sms { number, body } => {
                rows.push(text(number));
                if let Some(body) = body {
                    rows.push(plain("Message", body));
                }
            }
            CodePayload::Location { latitude, longitude } => {
                rows.push(text(&format!("{}, {}", swift_double(*latitude), swift_double(*longitude))));
            }
            CodePayload::Contact(card) => {
                rows.push(match card.name.as_ref().or(card.organization.as_ref()) {
                    Some(name) => text(name),
                    None => main(DetailValue::Localized("Contact Card")),
                });
                if card.name.is_some() && let Some(organization) = &card.organization {
                    rows.push(plain("Organization", organization));
                }
                rows.extend(card.phone_numbers.iter().map(|n| plain("Phone", n)));
                rows.extend(card.email_addresses.iter().map(|e| plain("Email", e)));
                if let Some(address) = &card.address {
                    rows.push(plain("Address", &address.formatted()));
                }
                if let Some(url) = &card.url {
                    rows.push(plain("Website", url.as_str()));
                }
            }
            CodePayload::Event(event) => {
                rows.push(match &event.title {
                    Some(title) => text(title),
                    None => main(DetailValue::Localized("Event")),
                });
                let date = |d: &EventDate| DetailValue::Date { date: d.clone(), all_day: event.is_all_day };
                if let Some(start) = &event.start {
                    rows.push(field("Starts", date(start)));
                }
                if let Some(end) = &event.end {
                    rows.push(field("Ends", date(end)));
                }
                if let Some(location) = &event.location {
                    rows.push(plain("Location", location));
                }
                if let Some(notes) = &event.notes {
                    rows.push(field("Notes", DetailValue::Notes(notes.clone())));
                }
            }
            CodePayload::OneTimePassword { issuer, account } => {
                let parts: Vec<&str> = [issuer.as_deref(), account.as_deref()].into_iter().flatten().collect();
                let label = parts.join(" · ");
                rows.push(if label.is_empty() { main(DetailValue::Localized("Two-factor authentication")) } else { text(&label) });
                note = Some("Anyone with this code can generate your sign-in codes. It’s hidden here and copied without being kept by clipboard managers.");
            }
            CodePayload::Secret(_) => {
                rows.push(main(DetailValue::Hidden(payload.to_string())));
                note = Some("Anyone with this code may be able to use what it protects. It’s hidden here and copied without being kept by clipboard managers.");
            }
            CodePayload::SepaTransfer(transfer) => {
                if let Some(beneficiary) = &transfer.beneficiary {
                    rows.push(plain("Beneficiary", beneficiary));
                }
                if let Some(iban) = &transfer.iban {
                    rows.push(field("IBAN", DetailValue::Monospaced(iban.clone())));
                }
                if let Some(amount) = &transfer.amount {
                    rows.push(plain("Amount", amount));
                }
                if let Some(reference) = &transfer.reference {
                    rows.push(plain("Reference", reference));
                }
            }
            CodePayload::Text(value) => rows.push(text(value)),
        }
        CodeDetails { rows, note }
    }

    /// The row's buttons (`ScannedCodesView.actions(of:payload:index:)`).
    pub fn actions(&self, payload: &str) -> Vec<CodeAction> {
        let primary = self.primary_value();
        let copy = |text: &str, title: &'static str, concealed: bool| CodeAction::Copy {
            title,
            text: text.to_string(),
            concealed,
            is_primary: primary.as_deref() == Some(text),
        };
        let primary_or_payload = primary.clone().unwrap_or_else(|| payload.to_string());
        let open = |title: &'static str| self.openable_url().map(|url| CodeAction::Open { title, url, help: None });
        let mut actions = Vec::new();
        match self {
            CodePayload::Link(url) => {
                if let Some(openable) = self.openable_url() {
                    actions.push(CodeAction::Open { title: "Open Link", url: openable, help: Some(url.as_str().to_string()) });
                }
                actions.push(copy(url.as_str(), "Copy", self.is_secret()));
            }
            CodePayload::Wifi(network) => {
                if !network.ssid.is_empty() {
                    actions.push(copy(&network.ssid, "Copy Network Name", false));
                }
                if let Some(password) = &network.password {
                    actions.push(copy(password, "Copy Password", true));
                }
            }
            CodePayload::Email { .. } | CodePayload::Sms { .. } => {
                actions.extend(open("New Message"));
                actions.push(copy(&primary_or_payload, "Copy", false));
            }
            CodePayload::Phone(_) => {
                actions.extend(open("Call"));
                actions.push(copy(&primary_or_payload, "Copy", false));
            }
            CodePayload::Location { latitude, longitude } => {
                let query = format!("{},{}", swift_double(*latitude), swift_double(*longitude));
                actions.push(CodeAction::ShowInMaps { title: "Show in Maps", query });
                actions.push(copy(&primary_or_payload, "Copy", false));
            }
            CodePayload::Contact(card) => {
                if let Some(file) = vcf(card) {
                    actions.push(CodeAction::AddToContacts { title: "Add to Contacts…", vcf: file });
                }
                actions.push(copy(payload, "Copy", false));
            }
            CodePayload::Event(event) => {
                if event.start.is_some() {
                    actions.push(CodeAction::AddToCalendar { title: "Add to Calendar…", event: event.clone() });
                }
                actions.push(copy(payload, "Copy", false));
            }
            CodePayload::OneTimePassword { .. } => actions.push(copy(payload, "Copy Setup Link", true)),
            CodePayload::Secret(_) => actions.push(copy(payload, "Copy", true)),
            CodePayload::SepaTransfer(transfer) => {
                if let Some(iban) = &transfer.iban {
                    actions.push(copy(iban, "Copy IBAN", false));
                }
                actions.push(copy(payload, "Copy", false));
            }
            CodePayload::Text(text) => actions.push(copy(text, "Copy", false)),
        }
        actions
    }
}

#[cfg(test)]
#[path = "panel_tests.rs"]
mod tests;
