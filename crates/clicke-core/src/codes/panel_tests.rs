//! What the Scan Codes panel shows and offers (`ScannedCodesView`).

use super::*;
use crate::codes::{CONTACTS_BUNDLE_ID, PostalAddress, SepaTransfer, parse};

fn code(payload: &str) -> ScannedCode {
    ScannedCode { symbology: "QR Code".into(), payload: payload.into(), rect: Default::default(), confidence: 1.0 }
}

fn titles(actions: &[CodeAction]) -> Vec<&'static str> {
    actions
        .iter()
        .map(|a| match a {
            CodeAction::Open { title, .. }
            | CodeAction::ShowInMaps { title, .. }
            | CodeAction::AddToContacts { title, .. }
            | CodeAction::AddToCalendar { title, .. }
            | CodeAction::Copy { title, .. } => *title,
        })
        .collect()
}

#[test]
fn symbology_names() {
    assert_eq!(symbology_name("VNBarcodeSymbologyQR"), "QR Code");
    assert_eq!(symbology_name("VNBarcodeSymbologyMicroQR"), "Micro QR Code");
    assert_eq!(symbology_name("VNBarcodeSymbologyAztec"), "Aztec Code");
    assert_eq!(symbology_name("VNBarcodeSymbologyEAN13"), "EAN-13");
    assert_eq!(symbology_name("VNBarcodeSymbologyCode39FullASCIIChecksum"), "Code 39");
    assert_eq!(symbology_name("VNBarcodeSymbologyCode93i"), "Code 93");
    assert_eq!(symbology_name("VNBarcodeSymbologyI2of5Checksum"), "Interleaved 2 of 5");
    assert_eq!(symbology_name("VNBarcodeSymbologyGS1DataBarLimited"), "GS1 DataBar");
    assert_eq!(symbology_name("VNBarcodeSymbologyMSIPlessey"), "MSI Plessey");
    assert_eq!(symbology_name("ITF14"), "ITF-14");
    assert_eq!(symbology_name("VNBarcodeSymbologyFuture"), "Barcode");
    assert!(LOCALIZED_SYMBOLOGY_NAMES.contains(&symbology_name("")));
}

#[test]
fn titles_and_symbols() {
    let cases = [
        ("https://clicke.app", "Link", "link"),
        ("WIFI:S:x;;", "Wi-Fi Network", "wifi"),
        ("mailto:a@b.fr", "Email Address", "envelope"),
        ("tel:1", "Phone Number", "phone"),
        ("sms:1", "Text Message", "message"),
        ("geo:1,2", "Location", "map"),
        ("MECARD:N:A;;", "Contact", "person.crop.rectangle"),
        ("BEGIN:VEVENT\nEND:VEVENT", "Event", "calendar"),
        ("otpauth://totp/x?secret=y", "Two-Factor Setup Code", "key"),
        ("otpauth-migration://offline?data=x", "Authenticator Export", "key"),
        ("LPA:1$x$y", "eSIM Activation Code", "simcard"),
        ("nsec1vl029mgpspedva04g90vltkh6fvh240zqtv9k0t9af8935ke9laqsnlfe5", "Private Key", "key"),
        ("legal winner thank year wave sausage worth useful legal winner thank yellow", "Recovery Phrase", "key"),
        ("myapp://signin?session=abc123", "Link with Credentials", "key"),
        ("BCD\n002\n1\nSCT\nB\nN\nI\n", "Bank Transfer", "banknote"),
        ("3017620422003", "Text", "text.alignleft"),
    ];
    for (payload, title, symbol) in cases {
        let content = parse(payload);
        assert_eq!((content.title(), content.symbol()), (title, symbol), "{payload}");
    }
}

#[test]
fn copy_all_leaves_secrets_out() {
    let codes = [code("https://clicke.app"), code("WIFI:S:Maison;P:x;;"), code("geo:48.8566,2.3522"), code("BEGIN:VCARD\nFN:A\nEND:VCARD")];
    assert_eq!(copy_all_text(&codes).as_deref(), Some("https://clicke.app\n48.8566, 2.3522\nBEGIN:VCARD\nFN:A\nEND:VCARD"));
    assert_eq!(copy_all_text(&[code("WIFI:S:Maison;P:x;;"), code("otpauth://totp/x?secret=y")]), None);
    assert_eq!(copy_all_text(&[]), None);
}

#[test]
fn link_actions() {
    let content = parse("https://clicke.app/pro");
    let actions = content.actions("https://clicke.app/pro");
    assert_eq!(titles(&actions), ["Open Link", "Copy"]);
    assert!(matches!(&actions[0], CodeAction::Open { help: Some(help), .. } if help == "https://clicke.app/pro"));
    assert!(matches!(&actions[1], CodeAction::Copy { concealed: false, is_primary: true, .. }));
    // A link with a token is copied concealed; other schemes are copy-only.
    let token = parse("https://clicke.app/reset?token=1");
    assert!(matches!(token.actions("")[1], CodeAction::Copy { concealed: true, .. }));
    assert_eq!(token.details("").note, Some("This link contains a token, key or password. It’s copied without being kept by clipboard managers."));
    assert_eq!(parse("https://bit.ly/x").details("").note, Some("Short link: the destination is unknown until it’s opened."));
    assert_eq!(parse("https://clicke.app").details("").note, None);
}

#[test]
fn wifi_actions_and_details() {
    let content = parse("WIFI:T:WPA;S:Maison;P:secret;;");
    let actions = content.actions("WIFI:T:WPA;S:Maison;P:secret;;");
    assert_eq!(titles(&actions), ["Copy Network Name", "Copy Password"]);
    assert!(matches!(&actions[1], CodeAction::Copy { text, concealed: true, is_primary: false, .. } if text == "secret"));
    let details = content.details("");
    assert_eq!(details.rows, vec![
        DetailRow { label: None, value: DetailValue::Text("Maison".into()) },
        DetailRow { label: Some("Security"), value: DetailValue::Text("WPA".into()) },
        DetailRow { label: Some("Password"), value: DetailValue::Hidden("secret".into()) },
    ]);
    let open = parse("WIFI:T:nopass;;");
    assert!(open.actions("").is_empty());
    assert_eq!(open.details("").rows, vec![DetailRow { label: None, value: DetailValue::Localized("Unnamed Network") }]);
}

#[test]
fn message_actions() {
    assert_eq!(titles(&parse("mailto:a@b.fr").actions("mailto:a@b.fr")), ["New Message", "Copy"]);
    assert_eq!(titles(&parse("tel:+331").actions("tel:+331")), ["Call", "Copy"]);
    assert_eq!(titles(&parse("SMSTO:+331:x").actions("")), ["New Message", "Copy"]);
    let location = parse("geo:48.8566,2.3522");
    let actions = location.actions("geo:48.8566,2.3522");
    assert!(matches!(&actions[0], CodeAction::ShowInMaps { query, .. } if query == "48.8566,2.3522"));
    assert!(matches!(&actions[1], CodeAction::Copy { text, is_primary: true, .. } if text == "48.8566, 2.3522"));
}

#[test]
fn contact_and_event_actions() {
    let card = "BEGIN:VCARD\nFN:Jean\nTEL:1\nEND:VCARD";
    let actions = parse(card).actions(card);
    assert_eq!(titles(&actions), ["Add to Contacts…", "Copy"]);
    assert!(matches!(&actions[0], CodeAction::AddToContacts { vcf, .. } if vcf.contains("FN:Jean\r\nTEL:1\r\n")));
    assert!(matches!(&actions[1], CodeAction::Copy { text, is_primary: false, .. } if text == card));
    assert_eq!(CONTACTS_BUNDLE_ID, "com.apple.AddressBook");
    assert_eq!(titles(&parse("BEGIN:VCARD\nNOTE:x\nEND:VCARD").actions("")), ["Copy"]);

    let event = "BEGIN:VEVENT\nDTSTART:20261201T090000Z\nEND:VEVENT";
    assert_eq!(titles(&parse(event).actions(event)), ["Add to Calendar…", "Copy"]);
    assert_eq!(titles(&parse("BEGIN:VEVENT\nSUMMARY:x\nEND:VEVENT").actions("")), ["Copy"]);
}

#[test]
fn secret_actions() {
    let setup = "otpauth://totp?secret=y";
    assert!(matches!(&parse(setup).actions(setup)[..], [CodeAction::Copy { title: "Copy Setup Link", concealed: true, .. }]));
    let key = "nsec1vl029mgpspedva04g90vltkh6fvh240zqtv9k0t9af8935ke9laqsnlfe5";
    assert!(matches!(&parse(key).actions(key)[..], [CodeAction::Copy { title: "Copy", concealed: true, .. }]));
    assert_eq!(parse(key).details(key).rows, vec![DetailRow { label: None, value: DetailValue::Hidden(key.into()) }]);
    assert_eq!(parse(setup).details(setup).rows, vec![DetailRow { label: None, value: DetailValue::Localized("Two-factor authentication") }]);
    let named = parse("otpauth://totp/GitHub:jean?secret=y");
    assert_eq!(named.details("").rows[0].value, DetailValue::Text("GitHub · jean".into()));
}

#[test]
fn sepa_and_text_actions() {
    let transfer = CodePayload::SepaTransfer(SepaTransfer { iban: Some("FR76".into()), amount: Some("EUR1".into()), ..Default::default() });
    let actions = transfer.actions("BCD…");
    assert_eq!(titles(&actions), ["Copy IBAN", "Copy"]);
    assert!(matches!(&actions[0], CodeAction::Copy { is_primary: true, .. }));
    assert_eq!(transfer.details("").rows, vec![
        DetailRow { label: Some("IBAN"), value: DetailValue::Monospaced("FR76".into()) },
        DetailRow { label: Some("Amount"), value: DetailValue::Text("EUR1".into()) },
    ]);
    assert!(matches!(&parse("x").actions("x")[..], [CodeAction::Copy { is_primary: true, .. }]));
}

#[test]
fn contact_and_event_details() {
    let card = parse("MECARD:N:Dupont,Jean;ORG:Clické;TEL:1;ADR:,,12 rue,Paris,,75001,France;URL:www.clicke.app;;");
    let labels: Vec<Option<&str>> = card.details("").rows.iter().map(|r| r.label).collect();
    assert_eq!(labels, [None, Some("Organization"), Some("Phone"), Some("Address"), Some("Website")]);
    let CodePayload::Contact(contact) = &card else { panic!() };
    assert_eq!(contact.address.as_ref().map(PostalAddress::formatted).as_deref(), Some("12 rue, 75001 Paris, France"));

    let event = parse("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261115\nNOTES:x\nDESCRIPTION:Long\nLOCATION:Paris\nEND:VEVENT");
    let rows = event.details("").rows;
    assert_eq!(rows[0].value, DetailValue::Localized("Event"));
    assert_eq!(rows[1].label, Some("Starts"));
    assert!(matches!(&rows[1].value, DetailValue::Date { all_day: true, date } if date.date_only));
    assert_eq!(rows[2], DetailRow { label: Some("Location"), value: DetailValue::Text("Paris".into()) });
    assert_eq!(rows[3], DetailRow { label: Some("Notes"), value: DetailValue::Notes("Long".into()) });
}
