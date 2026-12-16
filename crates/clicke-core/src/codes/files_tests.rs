//! The Swift `HandoffFilesTests` (the temporary-file test is in `clicke_mac::handoff`).

use super::*;
use crate::codes::{CodePayload, parse};

const NOW: f64 = 1_792_576_800.0;

/// Paris in winter: midnight of a local day is 23:00 UTC the day before.
const PARIS: FixedOffset = FixedOffset(3600);

fn event<'a>(title: &'a str, start: f64, end: Option<f64>, all_day: bool) -> IcsEvent<'a> {
    IcsEvent { title, start, end, all_day, location: None, notes: None }
}

/// Midnight of a local day, as `Calendar.current.date(from:)` gives it.
fn local_midnight(year: i32, month: u32, day: u32, zones: FixedOffset) -> f64 {
    (days_from_civil(year, month, day) * 86_400 - zones.0) as f64
}

#[test]
fn all_day_event_file() {
    let start = local_midnight(2026, 11, 15, PARIS);
    let ics = ics(&event("Lancement, version 2.1; Paris", start, None, true), NOW, "test", &PARIS);
    assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
    assert!(ics.contains("DTSTART;VALUE=DATE:20261115\r\n"));
    assert!(ics.contains("DTEND;VALUE=DATE:20261116\r\n"));
    assert!(ics.contains("SUMMARY:Lancement\\, version 2.1\\; Paris\r\n"));
    assert!(ics.contains("UID:test@clicke\r\n"));
    assert!(ics.ends_with("END:VEVENT\r\nEND:VCALENDAR\r\n"));
}

#[test]
fn all_day_events_use_local_days() {
    // West of UTC, local midnight is the same UTC day; the end day is inclusive in the code.
    let new_york = FixedOffset(-5 * 3600);
    let start = local_midnight(2026, 12, 31, new_york);
    let end = local_midnight(2027, 1, 2, new_york);
    let ics = ics(&event("Fêtes", start, Some(end), true), NOW, "x", &new_york);
    assert!(ics.contains("DTSTART;VALUE=DATE:20261231\r\nDTEND;VALUE=DATE:20270103\r\n"));
    // An end on the start day, or before it, is one day.
    let same_day = super::ics(&event("x", start, Some(start + 3600.0), true), NOW, "x", &new_york);
    assert!(same_day.contains("DTEND;VALUE=DATE:20270101\r\n"));
}

#[test]
fn timed_event_lasts_an_hour_by_default() {
    let start = 1_796_115_600.0; // 2026-12-01 09:00 UTC
    let ics = ics(&event("Démo", start, None, false), NOW, "uid", &PARIS);
    assert!(ics.contains("DTSTART:20261201T090000Z\r\n"));
    assert!(ics.contains("DTEND:20261201T100000Z\r\n"));
    assert!(ics.contains("SUMMARY:Démo\r\n"));
    // An end before the start is ignored too.
    let backwards = super::ics(&event("Démo", start, Some(start - 60.0), false), NOW, "uid", &PARIS);
    assert!(backwards.contains("DTEND:20261201T100000Z\r\n"));
}

#[test]
fn whole_file_is_byte_identical_to_swift() {
    let file = IcsEvent { title: "Démo", start: 1_796_115_600.5, end: Some(1_796_122_800.0), all_day: false, location: Some("Paris"), notes: Some("  \n") };
    assert_eq!(ics(&file, NOW, "1B4E28BA-2FA1-11D2-883F-0016D3CCA427", &PARIS), [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//Clicke//Clicke//EN",
        "CALSCALE:GREGORIAN",
        "BEGIN:VEVENT",
        "UID:1B4E28BA-2FA1-11D2-883F-0016D3CCA427@clicke",
        "DTSTAMP:20261021T100000Z",
        "DTSTART:20261201T090000Z",
        "DTEND:20261201T110000Z",
        "SUMMARY:Démo",
        "LOCATION:Paris",
        "END:VEVENT",
        "END:VCALENDAR",
    ]
    .join("\r\n") + "\r\n");

    // Output of the Swift `CalendarEventFile.ics` with TZ=Europe/Paris.
    let start = local_midnight(2026, 11, 15, PARIS);
    assert_eq!(start, 1_794_697_200.0);
    let file = IcsEvent {
        title: "Lancement, version 2.1; Paris",
        start,
        end: Some(start + 2.0 * 86_400.0 + 5.0 * 3600.0),
        all_day: true,
        location: Some("Salle\t2\r\nB"),
        notes: Some("a\\b;c,d\u{2028}e\u{7}f\u{85}g\u{200B}h"),
    };
    let swift = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Clicke//Clicke//EN\r\nCALSCALE:GREGORIAN\r\nBEGIN:VEVENT\r\nUID:a\\;b@clicke\r\nDTSTAMP:20261021T100000Z\r\nDTSTART;VALUE=DATE:20261115\r\nDTEND;VALUE=DATE:20261118\r\nSUMMARY:Lancement\\, version 2.1\\; Paris\r\nLOCATION:Salle 2\\nB\r\nDESCRIPTION:a\\\\b\\;c\\,d\\nef\\ng\u{200B}h\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    assert_eq!(ics(&file, NOW, "a;b", &PARIS), swift);
}

#[test]
fn scanned_event_keeps_only_its_fields() {
    let payload = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Lancement\nDTSTART:20261201T090000Z\nDTEND:20261201T110000Z\nLOCATION:Paris\nDESCRIPTION:Ordre du jour\\nPoint 1\nORGANIZER;CN=Evil:mailto:organizer@evil.example\nATTENDEE:mailto:victim@exemple.fr\nATTACH:https://evil.example/payload.pdf\nBEGIN:VALARM\nTRIGGER:-PT5M\nACTION:AUDIO\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Spam\nDTSTART:20261202T090000Z\nEND:VEVENT\nEND:VCALENDAR";
    let CodePayload::Event(event) = parse(payload) else { panic!("expected an event") };
    let ics = ics_for_event(&event, "Event", &PARIS, NOW, "uid").expect("a file");
    assert!(ics.contains("SUMMARY:Lancement\r\n"));
    assert!(ics.contains("DTEND:20261201T110000Z\r\n"));
    assert!(ics.contains("LOCATION:Paris\r\n"));
    assert!(ics.contains("DESCRIPTION:Ordre du jour\\nPoint 1\r\n"));
    for absent in ["ORGANIZER", "ATTENDEE", "ATTACH", "VALARM", "Spam", "evil"] {
        assert!(!ics.contains(absent), "{absent}");
    }
    assert_eq!(ics.split("BEGIN:VEVENT").count(), 2);
}

#[test]
fn scanned_event_in_a_named_zone() {
    let CodePayload::Event(event) = parse("BEGIN:VEVENT\nDTSTART;TZID=Europe/Paris:20261201T100000\nEND:VEVENT") else { panic!() };
    let ics = ics_for_event(&event, "Évènement", &PARIS, NOW, "uid").unwrap();
    assert!(ics.contains("DTSTART:20261201T090000Z\r\nDTEND:20261201T100000Z\r\nSUMMARY:Évènement\r\n"));
    // An all-day event of a code is on its own day.
    let CodePayload::Event(day) = parse("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261115\nEND:VEVENT") else { panic!() };
    for zones in [PARIS, FixedOffset(-10 * 3600), FixedOffset(14 * 3600)] {
        let ics = ics_for_event(&day, "Event", &zones, NOW, "uid").unwrap();
        assert!(ics.contains("DTSTART;VALUE=DATE:20261115\r\nDTEND;VALUE=DATE:20261116\r\n"), "{zones:?}");
    }
}

#[test]
fn event_without_start_cant_be_added() {
    let event = CalendarEvent { title: Some("Lancement".into()), ..Default::default() };
    assert_eq!(ics_for_event(&event, "Event", &PARIS, NOW, "uid"), None);
}

#[test]
fn values_cant_start_a_property_of_their_own() {
    let ics = ics(&event("A\r\nATTENDEE:mailto:x@evil.example\rB\u{2028}C\u{0}", 1_796_115_600.0, None, false), NOW, "uid", &PARIS);
    assert!(ics.contains("SUMMARY:A\\nATTENDEE:mailto:x@evil.example\\nB\\nC\r\n"));
    assert!(!ics.contains("\r\nATTENDEE"));
    assert_eq!(escaped("a\\b\tc"), "a\\\\b c");
    assert_eq!(escaped("\n\n\u{7}\u{85}é\u{200B}"), "\\n\\n\\n\u{e9}\u{200B}");
    assert_eq!(escaped("x\r\n\r\ny"), "x\\n\\ny");
}

#[test]
fn scanned_card_keeps_only_its_fields() {
    let payload = "BEGIN:VCARD\nVERSION:3.0\nN:Dupont;Jean;;;\nFN:Jean Dupont\nORG:Clické\nTEL;TYPE=CELL:+33 6 12 34 56 78\nEMAIL:jean@exemple.fr\nADR:;;12 rue de Rivoli;Paris;;75001;France\nURL:https://clicke.app\nPHOTO;VALUE=uri:https://tracker.example/p.jpg\nNOTE:Remote content\nX-CUSTOM:value\nEND:VCARD";
    let CodePayload::Contact(card) = parse(payload) else { panic!("expected a contact") };
    let vcf = vcf(&card).expect("a card");
    assert_eq!(vcf, [
        "BEGIN:VCARD",
        "VERSION:3.0",
        "PRODID:-//Clicke//Clicke//EN",
        "N:Dupont;Jean;;;",
        "FN:Jean Dupont",
        "ORG:Clické",
        "TEL:+33 6 12 34 56 78",
        "EMAIL;TYPE=INTERNET:jean@exemple.fr",
        "ADR:;;12 rue de Rivoli;Paris;;75001;France",
        "URL:https://clicke.app",
        "END:VCARD",
    ]
    .join("\r\n") + "\r\n");
}

#[test]
fn card_values_are_escaped() {
    let card = ContactCard { name: Some("Dupont; Jean\nPHOTO:https://evil.example".into()), organization: Some("A, B".into()), ..Default::default() };
    let vcf = vcf(&card).expect("a card");
    assert!(vcf.contains("FN:Dupont\\; Jean\\nPHOTO:https://evil.example\r\n"));
    assert!(vcf.contains("ORG:A\\, B\r\n"));
    assert!(!vcf.contains("\r\nPHOTO"));
    // Without a name, the organization is the full name.
    let company = ContactCard { organization: Some("Clické".into()), ..Default::default() };
    assert!(super::vcf(&company).unwrap().contains("N:;;;;\r\nFN:Clické\r\nORG:Clické\r\n"));
}

#[test]
fn empty_card_cant_be_added() {
    assert_eq!(vcf(&ContactCard::default()), None);
}

#[test]
fn days() {
    assert_eq!(Day { year: 2026, month: 2, day: 28 }.next(), Day { year: 2026, month: 3, day: 1 });
    assert_eq!(Day { year: 2028, month: 2, day: 28 }.next().compact(), "20280229");
    assert_eq!(PARIS.local_day(local_midnight(2026, 11, 15, PARIS)), Day { year: 2026, month: 11, day: 15 });
    assert_eq!(PARIS.local_day(local_midnight(2026, 11, 15, PARIS) - 1.0), Day { year: 2026, month: 11, day: 14 });
}
