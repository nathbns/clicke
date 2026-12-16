//! Classifies the text of a QR code or barcode (pure), like the Swift `CodePayloadParser`.

use std::collections::HashMap;

use super::cards::{contact_from_mecard, contact_from_vcard, event_from_icalendar, is_newline};
use super::url::{Url, encode_query, query_items, removing_percent_encoding};
use super::wallet::{is_recovery_phrase, is_wallet_key};
use super::{CodePayload, SecretKind, SepaTransfer, WifiNetwork};
use crate::redact::SensitiveTextPatterns;

/// `CharacterSet.whitespaces`: spaces (Unicode Zs) and tab, not line breaks.
pub(super) fn is_space(c: char) -> bool {
    matches!(c, '\t' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// Trimmed of spaces and tabs (`trimmingCharacters(in: .whitespaces)`).
pub(super) fn trimmed(s: &str) -> &str { s.trim_matches(is_space) }

/// `nil` for an empty string.
pub(super) fn non_empty(s: &str) -> Option<String> { (!s.is_empty()).then(|| s.to_string()) }

/// The text after the first `n` characters (`dropFirst(n)`).
fn drop_first(s: &str, n: usize) -> &str { s.char_indices().nth(n).map_or("", |(i, _)| &s[i..]) }

/// Swift's `split(separator:maxSplits:)`: empty pieces are left out and don't count as splits;
/// after `max_splits` pieces, the rest is one last piece.
pub(super) fn swift_split(text: &str, separator: char, max_splits: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if pieces.len() == max_splits {
            break;
        }
        if c == separator {
            if i > start {
                pieces.push(&text[start..i]);
            }
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        pieces.push(&text[start..]);
    }
    pieces
}

/// Classifies `payload`.
pub fn parse(payload: &str) -> CodePayload {
    let trimmed_payload = payload.trim();
    let upper = trimmed_payload.to_uppercase();
    let rest = |n: usize| drop_first(trimmed_payload, n);

    if upper.starts_with("WIFI:") {
        return CodePayload::Wifi(wifi(rest(5)));
    }
    if upper.starts_with("MAILTO:") {
        return email_from_mailto(rest(7));
    }
    if upper.starts_with("MATMSG:") {
        let fields = mecard_fields(rest(7));
        if let Some(address) = fields.get("TO").filter(|a| !a.is_empty()) {
            return CodePayload::Email { address: address.clone(), subject: fields.get("SUB").cloned() };
        }
    }
    if upper.starts_with("TEL:") {
        return CodePayload::Phone(rest(4).to_string());
    }
    if upper.starts_with("SMSTO:") {
        let parts = swift_split(rest(6), ':', 1);
        if let Some(number) = parts.first() {
            return CodePayload::Sms { number: number.to_string(), body: parts.get(1).map(|b| b.to_string()) };
        }
    }
    if upper.starts_with("SMS:") {
        let after = rest(4);
        let number = swift_split(after, '?', 1).first().map_or(after, |n| n).to_string();
        let body = Url::parse(&format!("sms:{after}")).and_then(|u| u.query_items()).and_then(|items| {
            items.into_iter().find(|i| i.name.to_lowercase() == "body").and_then(|i| i.value)
        });
        return CodePayload::Sms { number, body };
    }
    if upper.starts_with("GEO:") && let Some(location) = location(rest(4)) {
        return location;
    }
    if upper.starts_with("BEGIN:VCARD") {
        return CodePayload::Contact(contact_from_vcard(trimmed_payload));
    }
    if upper.starts_with("MECARD:") {
        return CodePayload::Contact(contact_from_mecard(trimmed_payload));
    }
    if upper.starts_with("BEGIN:VCALENDAR") || upper.starts_with("BEGIN:VEVENT") {
        return CodePayload::Event(event_from_icalendar(trimmed_payload));
    }
    if upper.starts_with("OTPAUTH:") {
        return one_time_password(trimmed_payload);
    }
    if upper.starts_with("OTPAUTH-MIGRATION:") {
        return CodePayload::Secret(SecretKind::AuthenticatorExport);
    }
    if upper.starts_with("LPA:") {
        return CodePayload::Secret(SecretKind::ESimActivation);
    }
    if (upper.starts_with("BCD\n") || upper.starts_with("BCD\r\n")) && let Some(transfer) = sepa_transfer(trimmed_payload) {
        return CodePayload::SepaTransfer(transfer);
    }
    if let Some(url) = web_url(trimmed_payload) {
        return CodePayload::Link(url);
    }
    if let Some(kind) = secret(trimmed_payload) {
        return CodePayload::Secret(kind);
    }
    CodePayload::Text(payload.to_string())
}

// MARK: Links

/// Hosts of link shorteners: the destination can't be known before opening.
pub const SHORTENER_HOSTS: [&str; 17] = [
    "bit.ly", "t.co", "tinyurl.com", "goo.gl", "ow.ly", "is.gd", "buff.ly", "rebrand.ly", "cutt.ly",
    "shorturl.at", "lnkd.in", "qrco.de", "s.id", "t.ly", "rb.gy", "tiny.cc", "bl.ink",
];

/// A link shortener's link.
pub fn is_short_link(url: &Url) -> bool {
    let Some(host) = url.host().map(str::to_lowercase) else { return false };
    let host = host.strip_prefix("www.").unwrap_or(&host);
    SHORTENER_HOSTS.contains(&host)
}

/// An `http` or `https` link with a host.
pub fn is_openable_web_url(url: &Url) -> bool {
    let Some(scheme) = url.scheme().map(str::to_lowercase) else { return false };
    (scheme == "http" || scheme == "https") && url.host().is_some_and(|h| !h.is_empty())
}

/// `http(s)://…` or `www.…` without spaces. Hosts with non-ASCII letters come back in punycode,
/// so look-alike hosts are visible.
fn web_url(text: &str) -> Option<Url> {
    if text.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = text.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Url::parse(text).filter(is_openable_web_url);
    }
    if lower.starts_with("www.") && text.contains('.') {
        return Url::parse(&format!("https://{text}")).filter(is_openable_web_url);
    }
    None
}

/// A web page of a contact card (`http` or `https` only; `www.…` gets `https://`).
pub(super) fn web_page(text: &str) -> Option<Url> {
    let text = trimmed(text);
    let candidate = if text.to_lowercase().starts_with("www.") { format!("https://{text}") } else { text.to_string() };
    Url::parse(&candidate).filter(is_openable_web_url)
}

/// Query and fragment keys whose value is a secret (the keys sensitive text patterns hide in
/// URLs), plus any key ending in "token", "secret" or "password".
pub const CREDENTIAL_KEYS: [&str; 31] = [
    "access_token", "refresh_token", "id_token", "token", "auth", "authorization", "api_key", "api-key", "apikey",
    "key", "access_key", "secret_key", "private_key", "secret", "client_secret", "password", "passwd", "pwd", "pass",
    "sig", "signature", "x-amz-signature", "x-amz-credential", "x-amz-security-token", "session", "sessionid", "sid",
    "code", "otp", "jwt", "ticket",
];

/// Whether `url` carries a password (`user:password@host`) or a token, key or password in its
/// query or fragment (`#access_token=…`).
pub fn carries_credentials(url: &Url) -> bool {
    if url.password().is_some_and(|p| !p.is_empty()) {
        return true;
    }
    let mut items = url.query_items().unwrap_or_default();
    // The decoded fragment read as a query, as `URLComponents` does when it's set as one.
    if let Some(fragment) = url.decoded_fragment().filter(|f| f.contains('=')) {
        items.extend(query_items(&encode_query(&fragment)));
    }
    items.iter().any(|item| {
        if !item.value.as_deref().is_some_and(|v| !v.is_empty()) {
            return false;
        }
        let name = item.name.to_lowercase();
        CREDENTIAL_KEYS.contains(&name.as_str()) || name.ends_with("token") || name.ends_with("secret") || name.ends_with("password")
    })
}

// MARK: Secrets

/// Secrets without a prefix of their own: private keys, recovery phrases, and links of other
/// schemes carrying credentials.
fn secret(text: &str) -> Option<SecretKind> {
    if SensitiveTextPatterns::is_private_key_header(text) {
        return Some(SecretKind::PrivateKey);
    }
    let words: Vec<&str> = text.split(char::is_whitespace).filter(|w| !w.is_empty()).collect();
    if words.len() == 1 {
        if is_wallet_key(text) {
            return Some(SecretKind::PrivateKey);
        }
        if has_scheme(text) && Url::parse(text).is_some_and(|u| carries_credentials(&u)) {
            return Some(SecretKind::Credentials);
        }
    }
    is_recovery_phrase(&words).then_some(SecretKind::RecoveryPhrase)
}

/// `^[a-zA-Z][a-zA-Z0-9+.\-]*:`
fn has_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return false;
        }
    }
    false
}

// MARK: Wi-Fi

/// `WIFI:T:WPA;S:Name;P:secret;H:false;;` (fields in any order, `\` escapes).
fn wifi(text: &str) -> WifiNetwork {
    let fields = mecard_fields(text);
    WifiNetwork {
        ssid: fields.get("S").cloned().unwrap_or_default(),
        password: fields.get("P").and_then(|s| non_empty(s)),
        security: fields.get("T").and_then(|s| non_empty(s)),
        is_hidden: fields.get("H").is_some_and(|h| h.to_lowercase() == "true"),
    }
}

/// `KEY:value;KEY:value;;` with `\;` `\:` `\,` `\\` escapes (MECARD, Wi-Fi, MATMSG). The first
/// value of a key is kept.
pub fn mecard_fields(text: &str) -> HashMap<String, String> {
    // Escaped colons are marked so the first real colon separates the key from the value.
    const ESCAPED_COLON: char = '\u{1}';
    let mut fields = HashMap::new();
    let mut field = String::new();
    let mut escaping = false;
    let mut commit = |field: &mut String| {
        if let Some((key, value)) = field.split_once(':') {
            fields.entry(key.to_uppercase()).or_insert_with(|| value.replace(ESCAPED_COLON, ":"));
        }
        field.clear();
    };
    for c in text.chars() {
        if escaping {
            field.push(if c == ':' { ESCAPED_COLON } else { c });
            escaping = false;
        } else if c == '\\' {
            escaping = true;
        } else if c == ';' {
            commit(&mut field);
        } else {
            field.push(c);
        }
    }
    commit(&mut field);
    fields
}

// MARK: Email, Location

fn email_from_mailto(rest: &str) -> CodePayload {
    let address = swift_split(rest, '?', 1).first().map_or(rest, |a| a).to_string();
    let subject = Url::parse(&format!("mailto:{rest}")).and_then(|u| u.query_items()).and_then(|items| {
        items.into_iter().find(|i| i.name.to_lowercase() == "subject").and_then(|i| i.value)
    });
    let address = removing_percent_encoding(&address).unwrap_or(address);
    CodePayload::Email { address, subject }
}

/// `geo:48.8566,2.3522` (optionally `;u=…` or `?q=…`).
fn location(text: &str) -> Option<CodePayload> {
    let head: String = text.chars().take_while(|&c| c != '?' && c != ';').collect();
    let coordinates: Vec<&str> = head.split(',').filter(|s| !s.is_empty()).collect();
    if coordinates.len() < 2 {
        return None;
    }
    let latitude: f64 = coordinates[0].parse().ok()?;
    let longitude: f64 = coordinates[1].parse().ok()?;
    ((-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude)).then_some(CodePayload::Location { latitude, longitude })
}

// MARK: Two-Factor Setup

/// `otpauth://totp/Issuer:account?secret=…&issuer=Issuer`. The secret isn't kept.
fn one_time_password(text: &str) -> CodePayload {
    let url = Url::parse(text);
    let mut path = url.as_ref().map(Url::decoded_path).unwrap_or_default();
    // `otpauth:totp/Label` (no "//") puts the type in the path.
    if url.as_ref().and_then(Url::host).is_none() && let Some((_, after)) = path.split_once('/') {
        path = after.to_string();
    }
    let path = path.trim_matches('/');
    let label = removing_percent_encoding(path).unwrap_or_default();
    let parts: Vec<&str> = swift_split(&label, ':', 1).into_iter().map(trimmed).collect();
    let issuer = url
        .as_ref()
        .and_then(Url::query_items)
        .and_then(|items| items.into_iter().find(|i| i.name == "issuer"))
        .and_then(|i| i.value)
        .or_else(|| (parts.len() > 1).then(|| parts[0].to_string()));
    let account = parts.last().and_then(|a| non_empty(a));
    CodePayload::OneTimePassword { issuer, account }
}

// MARK: SEPA

/// The EPC069-12 QR code: `BCD`, version, charset, `SCT`, BIC, name, IBAN, amount, purpose,
/// reference, text.
fn sepa_transfer(text: &str) -> Option<SepaTransfer> {
    // A CR LF pair is one line break here (the Swift app split it in two, losing the fields of
    // CR LF codes, which the "BCD\r\n" prefix check meant to accept).
    let lines: Vec<&str> = text.split("\r\n").flat_map(|l| l.split(is_newline)).map(trimmed).collect();
    if lines.len() < 7 || lines[3].to_uppercase() != "SCT" {
        return None;
    }
    let field = |i: usize| lines.get(i).and_then(|l| non_empty(l));
    Some(SepaTransfer {
        beneficiary: field(5),
        iban: field(6).map(|s| s.replace(' ', "")),
        bic: field(4),
        amount: field(7),
        reference: field(9).or_else(|| field(10)),
    })
}
