//! vCards, MECARD contacts and iCalendar events in codes: only the fields handed to Contacts and
//! Calendar are kept.

use super::parser::{mecard_fields, non_empty, swift_split, trimmed, web_page};
use super::{CalendarEvent, ContactCard, EventDate, EventZone, PostalAddress};

/// A `NAME;PARAM=value:value` line of a vCard or iCalendar text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentLine {
    /// Uppercased, without a vCard group (`item1.EMAIL` is `EMAIL`).
    pub name: String,
    /// Uppercased keys, values without quotes, in order.
    pub parameters: Vec<(String, String)>,
    /// As written: still escaped, since structured values (`N`, `ADR`) split on unescaped `;`.
    pub value: String,
}

impl ContentLine {
    pub fn parameter(&self, key: &str) -> Option<&str> {
        // A repeated parameter keeps its last value, as a Swift dictionary assignment does.
        self.parameters.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// The value as text: `\n`, `\,`, `\;` and `\\` unescaped.
    pub fn text(&self) -> String { unescaped(&self.value) }

    /// The `;`-separated parts of a structured value, each unescaped.
    pub fn parts(&self) -> Vec<String> {
        let mut parts = Vec::new();
        let chars: Vec<char> = self.value.chars().collect();
        let (mut start, mut i) = (0, 0);
        while i < chars.len() {
            if chars[i] == '\\' {
                i = (i + 2).min(chars.len());
                continue;
            }
            if chars[i] == ';' {
                parts.push(unescaped(&chars[start..i].iter().collect::<String>()));
                start = i + 1;
            }
            i += 1;
        }
        parts.push(unescaped(&chars[start.min(chars.len())..].iter().collect::<String>()));
        parts
    }
}

/// Newline characters as `CharacterSet.newlines` has them.
pub(super) fn is_newline(c: char) -> bool { matches!(c, '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}') }

/// Unfolded content lines of a vCard or iCalendar text.
pub fn content_lines(text: &str) -> Vec<ContentLine> {
    let mut unfolded: Vec<String> = Vec::new();
    for line in text.split(is_newline) {
        let first = line.chars().next();
        if matches!(first, Some(' ' | '\t')) && !unfolded.is_empty() {
            if let Some(last) = unfolded.last_mut() {
                last.push_str(&line[1..]);
            }
        } else if !line.is_empty() {
            unfolded.push(line.to_string());
        }
    }
    unfolded.iter().filter_map(|line| content_line(line)).collect()
}

fn content_line(line: &str) -> Option<ContentLine> {
    // The first colon outside a quoted parameter value ends the name and parameters.
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?.0;
    let mut head = line[..colon].split(';');
    let name = head.next().and_then(|n| n.split('.').rfind(|s| !s.is_empty())).unwrap_or("").to_uppercase();
    let parameters = head
        .filter_map(|parameter| match swift_split(parameter, '=', 1)[..] {
            [key, value] => Some((key.to_uppercase(), value.trim_matches('"').to_string())),
            _ => None,
        })
        .collect();
    Some(ContentLine { name, parameters, value: line[colon + 1..].to_string() })
}

/// `\n` and `\N` are line breaks; any other escaped character is itself.
pub fn unescaped(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut escaping = false;
    for c in value.chars() {
        if escaping {
            text.push(if c == 'n' || c == 'N' { '\n' } else { c });
            escaping = false;
        } else if c == '\\' {
            escaping = true;
        } else {
            text.push(c);
        }
    }
    text
}

pub(super) fn contact_from_vcard(text: &str) -> ContactCard {
    let lines = content_lines(text);
    let first = |name: &str| lines.iter().find(|l| l.name == name);
    let mut card = ContactCard::default();
    if let Some(structured) = first("N").map(ContentLine::parts) {
        card.family_name = structured.first().and_then(|s| non_empty(trimmed(s)));
        card.given_name = structured.get(1).and_then(|s| non_empty(trimmed(s)));
    }
    card.name = first("FN").and_then(|l| non_empty(trimmed(&l.text()))).or_else(|| joined_name(&card));
    card.organization = first("ORG").and_then(|l| {
        let parts: Vec<String> = l.parts().iter().map(|p| trimmed(p).to_string()).filter(|p| !p.is_empty()).collect();
        non_empty(&parts.join(" "))
    });
    card.phone_numbers = lines
        .iter()
        .filter(|l| l.name == "TEL")
        .filter_map(|l| {
            // vCard 4 writes numbers as `tel:` URIs.
            let text = l.text();
            let number = trimmed(&text);
            let number = if number.to_lowercase().starts_with("tel:") { number.chars().skip(4).collect::<String>() } else { number.to_string() };
            non_empty(&number)
        })
        .collect();
    card.email_addresses = lines.iter().filter(|l| l.name == "EMAIL").filter_map(|l| non_empty(trimmed(&l.text()))).collect();
    card.address = first("ADR").and_then(|l| postal_address(&l.parts()));
    card.url = first("URL").and_then(|l| web_page(&l.text()));
    card
}

fn joined_name(card: &ContactCard) -> Option<String> {
    let parts: Vec<&str> = [card.given_name.as_deref(), card.family_name.as_deref()].into_iter().flatten().collect();
    non_empty(&parts.join(" "))
}

/// `MECARD:N:Dupont,Jean;ORG:…;TEL:…;EMAIL:…;ADR:…;URL:…;;`
pub(super) fn contact_from_mecard(text: &str) -> ContactCard {
    let fields = mecard_fields(&text.chars().skip(7).collect::<String>());
    let mut card = ContactCard::default();
    if let Some(n) = fields.get("N") {
        let parts: Vec<&str> = n.split(',').map(trimmed).collect();
        card.family_name = parts.first().and_then(|s| non_empty(s));
        card.given_name = parts.get(1).and_then(|s| non_empty(s));
    }
    card.name = joined_name(&card);
    card.organization = fields.get("ORG").and_then(|s| non_empty(trimmed(s)));
    card.phone_numbers = fields.get("TEL").and_then(|s| non_empty(trimmed(s))).into_iter().collect();
    card.email_addresses = fields.get("EMAIL").and_then(|s| non_empty(trimmed(s))).into_iter().collect();
    if let Some(address) = fields.get("ADR").and_then(|s| non_empty(trimmed(s))) {
        // PO box, room, street, city, region, postal code and country, or one free-form line.
        let parts: Vec<String> = address.split(',').map(str::to_string).collect();
        card.address = if parts.len() == 7 { postal_address(&parts) } else { Some(PostalAddress { street: Some(address), ..Default::default() }) };
    }
    card.url = fields.get("URL").and_then(|s| web_page(s));
    card
}

/// The parts of a vCard `ADR`: PO box, extended address, street, city, region, postal code,
/// country.
fn postal_address(parts: &[String]) -> Option<PostalAddress> {
    let part = |i: usize| parts.get(i).and_then(|p| non_empty(trimmed(p)));
    let street: Vec<String> = [part(0), part(1), part(2)].into_iter().flatten().collect();
    let address = PostalAddress { street: non_empty(&street.join(", ")), city: part(3), region: part(4), postal_code: part(5), country: part(6) };
    (address != PostalAddress::default()).then_some(address)
}

/// The first event of an iCalendar text. Properties of nested components (alarms) and of other
/// components (time zones) are ignored.
pub(super) fn event_from_icalendar(text: &str) -> CalendarEvent {
    let mut properties: Vec<ContentLine> = Vec::new();
    let mut components: Vec<String> = Vec::new();
    for line in content_lines(text) {
        match line.name.as_str() {
            "BEGIN" => components.push(trimmed(&line.value).to_uppercase()),
            "END" => {
                if components.pop().as_deref() == Some("VEVENT") {
                    break;
                }
            }
            _ => {
                if components.last().map(String::as_str) == Some("VEVENT") {
                    properties.push(line);
                }
            }
        }
    }
    let first = |name: &str| properties.iter().find(|l| l.name == name);
    let date = |line: Option<&ContentLine>| line.and_then(|l| EventDate::parse(trimmed(&l.value), l.parameter("TZID")));
    let start = first("DTSTART");
    CalendarEvent {
        title: first("SUMMARY").and_then(|l| non_empty(trimmed(&l.text()))),
        start: date(start),
        end: date(first("DTEND")),
        is_all_day: start.is_some_and(|l| l.parameter("VALUE").is_some_and(|v| v.to_uppercase() == "DATE") || trimmed(&l.value).chars().count() == 8),
        location: first("LOCATION").and_then(|l| non_empty(trimmed(&l.text()))),
        notes: first("DESCRIPTION").and_then(|l| non_empty(trimmed(&l.text()))),
    }
}

impl EventDate {
    /// `20261115`, `20261115T100000` (local, or in the zone `tzid`), `20261115T1000` or
    /// `20261115T100000Z` (UTC). `None` for anything else, or a date that doesn't exist.
    pub fn parse(value: &str, tzid: Option<&str>) -> Option<EventDate> {
        let utc = value.ends_with('Z');
        let body = if utc { &value[..value.len() - 1] } else { value };
        if !body.is_ascii() {
            return None;
        }
        let number = |range: std::ops::Range<usize>| -> Option<u32> {
            let s = body.get(range)?;
            s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse().ok())?
        };
        let (date_only, hour, minute, second) = match body.len() {
            8 if !utc => (true, 0, 0, 0),
            15 if body.as_bytes()[8] == b'T' => (false, number(9..11)?, number(11..13)?, number(13..15)?),
            13 if !utc && body.as_bytes()[8] == b'T' => (false, number(9..11)?, number(11..13)?, 0),
            _ => return None,
        };
        let (year, month, day) = (number(0..4)? as i32, number(4..6)?, number(6..8)?);
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        let zone = if utc {
            EventZone::Utc
        } else {
            tzid.map_or(EventZone::Floating, |id| EventZone::Named(id.to_string()))
        };
        Some(EventDate { year, month, day, hour, minute, second, date_only, zone })
    }

    /// Seconds since 1970 for a UTC time (`…Z`); other zones need the system's time zones
    /// (`clicke_mac::dates`).
    pub fn utc_instant(&self) -> Option<f64> {
        (self.zone == EventZone::Utc).then(|| self.instant_with_offset(0))
    }

    /// Seconds since 1970 if the wall-clock time is `offset` seconds east of UTC.
    pub fn instant_with_offset(&self, offset: i64) -> f64 {
        let days = days_from_civil(self.year, self.month, self.day);
        (days * 86_400 + i64::from(self.hour) * 3600 + i64::from(self.minute) * 60 + i64::from(self.second) - offset) as f64
    }
}

pub(super) fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a number of days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    (year, month, day)
}
