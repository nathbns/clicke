//! Files handed to Calendar and Contacts (Swift `HandoffFiles.swift`), which show their own
//! import window, so Clické needs no calendar or contacts permission.
//!
//! Built from known fields only, escaped: whatever else a scanned code carries (organizer,
//! attendees, alarms, attachments, more events, a remote photo, custom fields) never reaches
//! Calendar or Contacts.

use super::cards::{civil_from_days, days_from_civil, is_newline};
use super::{CalendarEvent, ContactCard, EventDate, EventZone, is_openable_web_url};

/// Calendar, which opens `.ics` files.
pub const CALENDAR_BUNDLE_ID: &str = "com.apple.iCal";
/// Contacts, which opens `.vcf` files.
pub const CONTACTS_BUNDLE_ID: &str = "com.apple.AddressBook";

/// A calendar day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Day {
    /// The day after (Gregorian calendar).
    pub fn next(self) -> Day {
        let (year, month, day) = civil_from_days(days_from_civil(self.year, self.month, self.day) + 1);
        Day { year, month, day }
    }

    /// `yyyyMMdd`.
    pub fn compact(self) -> String { format!("{:04}{:02}{:02}", self.year, self.month, self.day) }
}

/// The time zones a date needs: the system's (`clicke_mac::dates::SystemTimeZones`), or a fixed
/// offset in tests.
pub trait TimeZones {
    /// Seconds since 1970 of a date written in a code: UTC, in its named zone (an unknown name
    /// is the user's zone) or floating (the user's zone).
    fn instant(&self, date: &EventDate) -> f64;
    /// The calendar day of `instant` in the user's zone.
    fn local_day(&self, instant: f64) -> Day;
}

/// Every zone (the user's and named ones) `0` seconds east of UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedOffset(pub i64);

impl TimeZones for FixedOffset {
    fn instant(&self, date: &EventDate) -> f64 {
        date.instant_with_offset(if date.zone == EventZone::Utc { 0 } else { self.0 })
    }

    fn local_day(&self, instant: f64) -> Day {
        let (year, month, day) = civil_from_days((instant.floor() as i64 + self.0).div_euclid(86_400));
        Day { year, month, day }
    }
}

/// `yyyyMMdd'T'HHmmss'Z'` (fractions of a second dropped).
fn utc_stamp(instant: f64) -> String {
    let seconds = instant.floor() as i64;
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", time / 3600, time % 3600 / 60, time % 60)
}

/// One event for [`ics`]. Instants are seconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IcsEvent<'a> {
    pub title: &'a str,
    pub start: f64,
    pub end: Option<f64>,
    pub all_day: bool,
    pub location: Option<&'a str>,
    pub notes: Option<&'a str>,
}

/// An iCalendar file with one event (`CalendarEventFile.ics`). `now` is the `DTSTAMP`; `uid`
/// (a UUID) is made unique with `@clicke`. All-day events use the user's calendar days.
pub fn ics(event: &IcsEvent<'_>, now: f64, uid: &str, zones: &dyn TimeZones) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//Clicke//Clicke//EN".into(),
        "CALSCALE:GREGORIAN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}@clicke", escaped(uid)),
        format!("DTSTAMP:{}", utc_stamp(now)),
    ];
    if event.all_day {
        let start_day = zones.local_day(event.start);
        let end_day = event.end.map(|end| zones.local_day(end)).filter(|&day| day > start_day);
        // DTEND is exclusive for all-day events: the day after the last day.
        let exclusive_end = end_day.unwrap_or(start_day).next();
        lines.push(format!("DTSTART;VALUE=DATE:{}", start_day.compact()));
        lines.push(format!("DTEND;VALUE=DATE:{}", exclusive_end.compact()));
    } else {
        let finish = event.end.filter(|&end| end > event.start).unwrap_or(event.start + 3600.0);
        lines.push(format!("DTSTART:{}", utc_stamp(event.start)));
        lines.push(format!("DTEND:{}", utc_stamp(finish)));
    }
    lines.push(format!("SUMMARY:{}", escaped(event.title)));
    if let Some(location) = event.location.filter(|s| has_text(s)) {
        lines.push(format!("LOCATION:{}", escaped(location)));
    }
    if let Some(notes) = event.notes.filter(|s| has_text(s)) {
        lines.push(format!("DESCRIPTION:{}", escaped(notes)));
    }
    lines.push("END:VEVENT".into());
    lines.push("END:VCALENDAR".into());
    lines.join("\r\n") + "\r\n"
}

/// The event of a scanned code, or `None` when it has no start date. `untitled` is the
/// localized "Event", used when the code has no title.
pub fn ics_for_event(event: &CalendarEvent, untitled: &str, zones: &dyn TimeZones, now: f64, uid: &str) -> Option<String> {
    let start = event.start_instant(zones)?;
    let file = IcsEvent {
        title: event.title.as_deref().unwrap_or(untitled),
        start,
        end: event.end_instant(zones),
        all_day: event.is_all_day,
        location: event.location.as_deref(),
        notes: event.notes.as_deref(),
    };
    Some(ics(&file, now, uid, zones))
}

/// Not only spaces and line breaks.
fn has_text(text: &str) -> bool { !text.trim().is_empty() }

/// RFC 5545 (and RFC 6350) text escaping. Line breaks become `\n` and other control characters
/// are dropped, so a value can never start a property of its own.
pub fn escaped(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => result.push_str("\\\\"),
            ';' => result.push_str("\\;"),
            ',' => result.push_str("\\,"),
            '\t' => result.push(' '),
            _ if is_newline(c) => {
                // CR LF is one character (one line break) in Swift.
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                result.push_str("\\n");
            }
            _ if c.is_control() => {}
            _ => result.push(c),
        }
    }
    result
}

/// A vCard 3.0 of the card (`ContactCardFile.vcf`), or `None` when there's nothing to add.
pub fn vcf(card: &ContactCard) -> Option<String> {
    if card.is_empty() {
        return None;
    }
    let text = |value: Option<&String>| escaped(value.map_or("", String::as_str));
    let mut lines = vec!["BEGIN:VCARD".to_string(), "VERSION:3.0".into(), "PRODID:-//Clicke//Clicke//EN".into()];
    lines.push(format!("N:{};{};;;", text(card.family_name.as_ref()), text(card.given_name.as_ref())));
    lines.push(format!("FN:{}", text(card.name.as_ref().or(card.organization.as_ref()))));
    if let Some(organization) = &card.organization {
        lines.push(format!("ORG:{}", escaped(organization)));
    }
    lines.extend(card.phone_numbers.iter().map(|n| format!("TEL:{}", escaped(n))));
    lines.extend(card.email_addresses.iter().map(|e| format!("EMAIL;TYPE=INTERNET:{}", escaped(e))));
    if let Some(a) = &card.address {
        let parts = [None, None, a.street.as_ref(), a.city.as_ref(), a.region.as_ref(), a.postal_code.as_ref(), a.country.as_ref()];
        lines.push(format!("ADR:{}", parts.map(text).join(";")));
    }
    if let Some(url) = card.url.as_ref().filter(|u| is_openable_web_url(u)) {
        lines.push(format!("URL:{}", escaped(url.as_str())));
    }
    lines.push("END:VCARD".into());
    Some(lines.join("\r\n") + "\r\n")
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
