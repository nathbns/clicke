//! Dates of scanned events through Foundation: the system's time zones, the user's zone and
//! locale (`CodePayloadParser.iCalendarDate`, `ScannedCodesView.formatted`, the local days of
//! `CalendarEventFile`).

use clicke_core::codes::{Day, EventDate, EventZone, TimeZones, civil_from_days};
use objc2::rc::Retained;
use objc2_foundation::{NSCalendar, NSCalendarIdentifierGregorian, NSDate, NSDateComponents, NSDateFormatter, NSDateFormatterStyle, NSString, NSTimeZone};

/// The system's time zones, and the user's for floating dates and local days.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemTimeZones;

impl TimeZones for SystemTimeZones {
    fn instant(&self, date: &EventDate) -> f64 { instant(date) }

    fn local_day(&self, instant: f64) -> Day { day_in(&NSTimeZone::localTimeZone(), instant) }
}

/// The zone of a date: UTC, its `TZID` (the user's zone when the system doesn't know it, as
/// `TimeZone(identifier:)` failing does in Swift) or the user's.
fn zone(date: &EventDate) -> Retained<NSTimeZone> {
    match &date.zone {
        EventZone::Utc => NSTimeZone::timeZoneWithName(&NSString::from_str("UTC")).unwrap_or_else(NSTimeZone::localTimeZone),
        EventZone::Named(name) => NSTimeZone::timeZoneWithName(&NSString::from_str(name)).unwrap_or_else(NSTimeZone::localTimeZone),
        EventZone::Floating => NSTimeZone::localTimeZone(),
    }
}

/// Seconds since 1970 of a date written in a code, in its zone (Gregorian calendar).
pub fn instant(date: &EventDate) -> f64 {
    if let Some(utc) = date.utc_instant() {
        return utc;
    }
    let zone = zone(date);
    // SAFETY: reading an immutable string constant exported by Foundation.
    let identifier = unsafe { NSCalendarIdentifierGregorian };
    let Some(calendar) = NSCalendar::calendarWithIdentifier(identifier) else {
        return fallback_instant(date, &zone);
    };
    calendar.setTimeZone(&zone);
    let components = NSDateComponents::new();
    components.setYear(date.year as isize);
    components.setMonth(date.month as isize);
    components.setDay(date.day as isize);
    components.setHour(date.hour as isize);
    components.setMinute(date.minute as isize);
    components.setSecond(date.second as isize);
    match calendar.dateFromComponents(&components) {
        Some(resolved) => resolved.timeIntervalSince1970(),
        None => fallback_instant(date, &zone),
    }
}

/// The wall-clock time with the zone's offset at that time (twice, to settle near a change).
fn fallback_instant(date: &EventDate, zone: &NSTimeZone) -> f64 {
    let offset_at = |instant: f64| zone.secondsFromGMTForDate(&NSDate::dateWithTimeIntervalSince1970(instant)) as i64;
    let guess = date.instant_with_offset(offset_at(date.instant_with_offset(0)));
    date.instant_with_offset(offset_at(guess))
}

/// The calendar day of `instant` in `zone`.
fn day_in(zone: &NSTimeZone, instant: f64) -> Day {
    let offset = zone.secondsFromGMTForDate(&NSDate::dateWithTimeIntervalSince1970(instant)) as i64;
    let (year, month, day) = civil_from_days((instant.floor() as i64 + offset).div_euclid(86_400));
    Day { year, month, day }
}

/// The complete date in the user's language and calendar ("Tuesday, December 1, 2026"), with
/// the short time unless `all_day` ("… at 10:00 AM"), in the user's zone: Swift's
/// `date.formatted(date: .complete, time: .shortened / .omitted)`.
pub fn format_complete(instant: f64, all_day: bool) -> String {
    let formatter = NSDateFormatter::new();
    formatter.setDateStyle(NSDateFormatterStyle::FullStyle);
    formatter.setTimeStyle(if all_day { NSDateFormatterStyle::NoStyle } else { NSDateFormatterStyle::ShortStyle });
    formatter.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(instant)).to_string()
}

/// A date of a scanned event as the Scan Codes panel shows it (`DetailValue::Date`).
pub fn format_event_date(date: &EventDate, all_day: bool) -> String { format_complete(instant(date), all_day) }

/// Seconds since 1970, now.
pub fn now() -> f64 { NSDate::new().timeIntervalSince1970() }

#[cfg(test)]
mod tests {
    use super::*;
    use clicke_core::codes::{CodePayload, FixedOffset, ics_for_event, parse};

    fn date(value: &str, tzid: Option<&str>) -> EventDate { EventDate::parse(value, tzid).unwrap() }

    #[test]
    fn named_zones_follow_their_rules() {
        // Paris is an hour ahead of UTC in winter and two in summer; New York five and four.
        assert_eq!(instant(&date("20261201T100000", Some("Europe/Paris"))), 1_796_115_600.0);
        assert_eq!(instant(&date("20260701T100000", Some("Europe/Paris"))), 1_782_892_800.0);
        assert_eq!(instant(&date("20261115T120000", Some("America/New_York"))), 1_794_762_000.0);
        assert_eq!(instant(&date("20261201T090000Z", None)), 1_796_115_600.0);
        // An all-day date is midnight of its zone.
        assert_eq!(instant(&date("20261201", Some("Asia/Tokyo"))), 1_796_050_800.0);
    }

    #[test]
    fn unknown_and_floating_zones_are_the_users() {
        let floating = instant(&date("20261201T100000", None));
        assert_eq!(instant(&date("20261201T100000", Some("Nowhere/City"))), floating);
        let local = NSTimeZone::localTimeZone();
        let offset = local.secondsFromGMTForDate(&NSDate::dateWithTimeIntervalSince1970(floating)) as i64;
        assert_eq!(floating, date("20261201T100000", None).instant_with_offset(offset));
    }

    #[test]
    fn local_days() {
        let tokyo = NSTimeZone::timeZoneWithName(&NSString::from_str("Asia/Tokyo")).unwrap();
        // 2026-12-01 09:00 UTC is 18:00 in Tokyo, 2026-11-30 20:00 UTC is 05:00 the next day.
        assert_eq!(day_in(&tokyo, 1_796_115_600.0), Day { year: 2026, month: 12, day: 1 });
        assert_eq!(day_in(&tokyo, 1_796_068_800.0), Day { year: 2026, month: 12, day: 1 });
        assert_eq!(day_in(&tokyo, 1_796_050_799.0), Day { year: 2026, month: 11, day: 30 });
        let utc = NSTimeZone::timeZoneWithName(&NSString::from_str("UTC")).unwrap();
        assert_eq!(day_in(&utc, -1.0), Day { year: 1969, month: 12, day: 31 });
    }

    #[test]
    fn scanned_events_resolve_like_fixed_offsets() {
        // Same file as the core tests with the system's zones, for a UTC event.
        let CodePayload::Event(event) = parse("BEGIN:VEVENT\nDTSTART:20261201T090000Z\nEND:VEVENT") else { panic!() };
        let system = ics_for_event(&event, "Event", &SystemTimeZones, 0.0, "uid");
        assert_eq!(system, ics_for_event(&event, "Event", &FixedOffset(0), 0.0, "uid"));
        // An all-day event stays on its day in the user's zone.
        let CodePayload::Event(day) = parse("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261115\nEND:VEVENT") else { panic!() };
        let file = ics_for_event(&day, "Event", &SystemTimeZones, 0.0, "uid").unwrap();
        assert!(file.contains("DTSTART;VALUE=DATE:20261115\r\nDTEND;VALUE=DATE:20261116\r\n"));
    }

    #[test]
    fn complete_dates() {
        let with_time = format_complete(1_796_115_600.0, false);
        let without = format_complete(1_796_115_600.0, true);
        assert!(with_time.starts_with(&without) || with_time.len() > without.len(), "{with_time} / {without}");
        assert!(without.contains("2026") || without.contains("٢٠٢٦"), "{without}");
        assert!(now() > 1_700_000_000.0);
    }
}
