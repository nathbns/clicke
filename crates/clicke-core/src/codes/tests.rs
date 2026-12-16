//! The payload tests of the Swift `ScanCodesTests` (the decoding tests need Vision: see
//! `clicke_mac::vision`), plus edge cases of the port.

use super::*;

fn link(text: &str) -> CodePayload { CodePayload::Link(Url::parse(text).unwrap()) }

fn wifi(ssid: &str, password: Option<&str>, security: Option<&str>, is_hidden: bool) -> CodePayload {
    CodePayload::Wifi(WifiNetwork { ssid: ssid.into(), password: password.map(Into::into), security: security.map(Into::into), is_hidden })
}

fn s(text: &str) -> Option<String> { Some(text.to_string()) }

fn date(year: i32, month: u32, day: u32, (hour, minute, second): (u32, u32, u32), zone: EventZone) -> EventDate {
    EventDate { year, month, day, hour, minute, second, date_only: false, zone }
}

#[test]
fn wifi_networks() {
    assert_eq!(parse("WIFI:T:WPA;S:Maison;P:se\\;cret\\:1;H:true;;"), wifi("Maison", Some("se;cret:1"), Some("WPA"), true));
    assert_eq!(parse("WIFI:S:Café;T:nopass;P:;;"), wifi("Café", None, Some("nopass"), false));
    // Without a network name, the password is still a secret.
    assert_eq!(parse("WIFI:T:WPA;P:x;;"), wifi("", Some("x"), Some("WPA"), false));
    let unnamed = CodePayload::Wifi(WifiNetwork { ssid: "a".into(), ..Default::default() });
    assert!(unnamed.is_secret());
    assert_eq!(unnamed.primary_value(), None);
}

#[test]
fn links() {
    assert_eq!(parse("https://clicke.app/pro"), link("https://clicke.app/pro"));
    assert_eq!(parse("www.clicke.app"), link("https://www.clicke.app"));
    // Look-alike hosts come back in punycode (the "а" is Cyrillic).
    let CodePayload::Link(url) = parse("https://аpple.com/login") else { panic!("expected a link") };
    assert_eq!(url.as_str(), "https://xn--pple-43d.com/login");
    assert!(is_short_link(&Url::parse("https://bit.ly/abc").unwrap()));
    assert!(is_short_link(&Url::parse("https://WWW.Bit.ly/abc").unwrap()));
    // Other schemes are copy-only.
    assert_eq!(parse("javascript:alert(1)"), CodePayload::Text("javascript:alert(1)".into()));
    assert_eq!(parse("file:///etc/passwd").openable_url(), None);
    // Spaces, or a scheme without a host, aren't links.
    assert_eq!(parse("https://exa mple.com"), CodePayload::Text("https://exa mple.com".into()));
    assert_eq!(parse("https:clicke.app"), CodePayload::Text("https:clicke.app".into()));
    assert_eq!(parse("  https://clicke.app\n").primary_value().as_deref(), Some("https://clicke.app"));
}

#[test]
fn link_titles() {
    let name = |text: &str| display_name(&Url::parse(text).unwrap());
    assert_eq!(name("https://www.apple.com/fr/iphone"), "www.apple.com");
    // A short link says nothing about the destination: the whole link is shown.
    assert_eq!(name("https://bit.ly/3xYz"), "bit.ly/3xYz");
    assert_eq!(name("https://bit.ly/"), "bit.ly");
    assert_eq!(name("mailto:jean@exemple.fr"), "mailto:jean@exemple.fr");
    // As Swift's `host()`: the look-alike letters percent-encoded.
    assert_eq!(name("https://аpple.com/login"), "%D0%B0pple.com");
}

#[test]
fn messages_and_phones() {
    assert_eq!(parse("mailto:jean@exemple.fr?subject=Bonjour"), CodePayload::Email { address: "jean@exemple.fr".into(), subject: s("Bonjour") });
    assert_eq!(parse("MATMSG:TO:jean@exemple.fr;SUB:Salut;BODY:x;;"), CodePayload::Email { address: "jean@exemple.fr".into(), subject: s("Salut") });
    assert_eq!(parse("tel:+33612345678"), CodePayload::Phone("+33612345678".into()));
    assert_eq!(parse("SMSTO:+33612345678:Coucou"), CodePayload::Sms { number: "+33612345678".into(), body: s("Coucou") });
    assert_eq!(parse("tel:+33 6 12 34 56 78").openable_url(), Url::parse("tel:+33612345678"));
    assert_eq!(parse("geo:48.8566,2.3522?q=Paris"), CodePayload::Location { latitude: 48.8566, longitude: 2.3522 });
}

#[test]
fn message_edge_cases() {
    assert_eq!(parse("mailto:jean%40exemple.fr"), CodePayload::Email { address: "jean@exemple.fr".into(), subject: None });
    assert_eq!(parse("sms:+33612345678?body=Salut%20toi"), CodePayload::Sms { number: "+33612345678".into(), body: s("Salut toi") });
    assert_eq!(parse("SMS:+336"), CodePayload::Sms { number: "+336".into(), body: None });
    assert_eq!(parse("SMSTO:+336"), CodePayload::Sms { number: "+336".into(), body: None });
    // MATMSG without an address isn't an email.
    assert_eq!(parse("MATMSG:SUB:x;;"), CodePayload::Text("MATMSG:SUB:x;;".into()));
    // Out of range coordinates aren't a location.
    assert_eq!(parse("geo:91,0"), CodePayload::Text("geo:91,0".into()));
    assert_eq!(parse("geo:48.85;u=35"), CodePayload::Text("geo:48.85;u=35".into()));
    assert_eq!(parse("geo:-33.9,151.2;u=35"), CodePayload::Location { latitude: -33.9, longitude: 151.2 });
}

#[test]
fn openable_urls() {
    let email = CodePayload::Email { address: "jean@exemple.fr".into(), subject: s("Salut & co = 1+1") };
    assert_eq!(email.openable_url().unwrap().as_str(), "mailto:jean@exemple.fr?subject=Salut%20%26%20co%20%3D%201+1");
    let sms = CodePayload::Sms { number: "+33 6 12".into(), body: s("x") };
    assert_eq!(sms.openable_url().unwrap().as_str(), "sms:+33612");
    let location = CodePayload::Location { latitude: 48.8566, longitude: 2.0 };
    assert_eq!(location.openable_url().unwrap().as_str(), "https://maps.apple.com/?ll=48.8566,2.0&q=48.8566,2.0");
    assert_eq!(location.primary_value().as_deref(), Some("48.8566, 2.0"));
    assert_eq!(CodePayload::Text("x".into()).openable_url(), None);
}

#[test]
fn contacts() {
    let card = "BEGIN:VCARD\nVERSION:3.0\nN:Dupont;Jean;;;\nFN:Jean Dupont\nORG:Clické;Design\nitem1.TEL;TYPE=CELL:+33 6 12 34 56 78\nEMAIL;TYPE=INTERNET:jean@exemple.fr\nADR;TYPE=WORK:;;12 rue de Rivoli;Paris;;75001;France\nURL:https://clicke.app\nPHOTO;VALUE=uri:https://tracker.example/photo.jpg\nNOTE:Hello\nEND:VCARD";
    assert_eq!(parse(card), CodePayload::Contact(ContactCard {
        name: s("Jean Dupont"),
        given_name: s("Jean"),
        family_name: s("Dupont"),
        organization: s("Clické Design"),
        phone_numbers: vec!["+33 6 12 34 56 78".into()],
        email_addresses: vec!["jean@exemple.fr".into()],
        address: Some(PostalAddress { street: s("12 rue de Rivoli"), city: s("Paris"), region: None, postal_code: s("75001"), country: s("France") }),
        url: Url::parse("https://clicke.app"),
    }));
    assert_eq!(parse("MECARD:N:Dupont,Jean;TEL:0612;URL:javascript:alert(1);;"), CodePayload::Contact(ContactCard {
        name: s("Jean Dupont"),
        given_name: s("Jean"),
        family_name: s("Dupont"),
        phone_numbers: vec!["0612".into()],
        ..Default::default()
    }));
}

#[test]
fn contact_edge_cases() {
    // vCard 4: `tel:` URIs, folded lines, quoted parameters with colons, escapes, no FN.
    let card = "BEGIN:VCARD\r\nVERSION:4.0\r\nN:Dupont;Jean\r\nTEL;VALUE=uri;TYPE=\"voice,cell\":tel:+33-6-12\r\nNOTE:a\r\n  b\r\nADR;LABEL=\"12: rue\":;;12 rue\\, bis;Paris\r\nURL:www.clicke.app\r\nEND:VCARD";
    let CodePayload::Contact(contact) = parse(card) else { panic!("expected a contact") };
    assert_eq!(contact.name.as_deref(), Some("Jean Dupont"));
    assert_eq!(contact.phone_numbers, vec!["+33-6-12".to_string()]);
    assert_eq!(contact.address.as_ref().and_then(|a| a.street.as_deref()), Some("12 rue, bis"));
    assert_eq!(contact.address.as_ref().map(PostalAddress::formatted).as_deref(), Some("12 rue, bis, Paris"));
    assert_eq!(contact.url.as_ref().map(Url::as_str), Some("https://www.clicke.app"));
    // MECARD: a free-form address, or seven comma-separated parts.
    let CodePayload::Contact(free) = parse("MECARD:N:Martin;ADR:12 rue de Rivoli\\, Paris;;") else { panic!() };
    assert_eq!(free.address, Some(PostalAddress { street: s("12 rue de Rivoli, Paris"), ..Default::default() }));
    let CodePayload::Contact(parts) = parse("MECARD:N:Martin;ADR:,,12 rue,Paris,,75001,France;;") else { panic!() };
    assert_eq!(parts.address.map(|a| a.formatted()).as_deref(), Some("12 rue, 75001 Paris, France"));
    assert_eq!(parts.name.as_deref(), Some("Martin"));
    // The first value of a MECARD key wins.
    assert_eq!(mecard_fields("TEL:1;TEL:2;").get("TEL").map(String::as_str), Some("1"));
}

#[test]
fn content_line_parsing() {
    let lines = content_lines("item1.EMAIL;type=\"a;b\";TYPE=work:x\\,y\\nz\nnot a line\nN:A;B\\;C;");
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].name, "EMAIL");
    assert_eq!(lines[0].parameter("TYPE"), Some("work"));
    assert_eq!(lines[0].text(), "x,y\nz");
    assert_eq!(lines[1].parts(), vec!["A".to_string(), "B;C".into(), String::new()]);
    assert_eq!(unescaped("a\\\\b\\Nc\\"), "a\\b\nc");
}

#[test]
fn events() {
    let event = "BEGIN:VEVENT\nSUMMARY:Lancement\nDTSTART:20261201T090000Z\nDTEND:20261201T100000Z\nLOCATION:Paris\\, salle 2\nEND:VEVENT";
    let expected = CalendarEvent {
        title: s("Lancement"),
        start: Some(date(2026, 12, 1, (9, 0, 0), EventZone::Utc)),
        end: Some(date(2026, 12, 1, (10, 0, 0), EventZone::Utc)),
        location: s("Paris, salle 2"),
        ..Default::default()
    };
    assert_eq!(parse(event), CodePayload::Event(expected.clone()));
    // Any time zone gives the same instants for UTC dates.
    assert_eq!(expected.start_instant(&FixedOffset(-8 * 3600)), Some(1_796_115_600.0));
    assert_eq!(expected.end_instant(&FixedOffset(5 * 3600)), Some(1_796_119_200.0));
    assert_eq!(expected.start.as_ref().and_then(EventDate::utc_instant), Some(1_796_115_600.0));

    // Only the event's own fields: not the time zone's start, nor the alarm's description.
    let calendar = "BEGIN:VCALENDAR\nBEGIN:VTIMEZONE\nTZID:Europe/Paris\nBEGIN:STANDARD\nDTSTART:19701025T030000\nEND:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT\nSUMMARY:Démo\nDTSTART;TZID=Europe/Paris:20261201T100000\nORGANIZER:mailto:x@evil.example\nBEGIN:VALARM\nDESCRIPTION:Reminder\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Spam\nEND:VEVENT\nEND:VCALENDAR";
    let paris = CalendarEvent { title: s("Démo"), start: Some(date(2026, 12, 1, (10, 0, 0), EventZone::Named("Europe/Paris".into()))), ..Default::default() };
    assert_eq!(parse(calendar), CodePayload::Event(paris.clone()));
    // Paris is an hour ahead of UTC in December.
    assert_eq!(paris.start_instant(&FixedOffset(3600)), Some(1_796_115_600.0));

    let CodePayload::Event(all_day) = parse("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261115\nEND:VEVENT") else { panic!("expected an event") };
    assert!(all_day.is_all_day);
    assert_eq!(all_day.title, None);
    assert!(all_day.start.as_ref().is_some_and(|d| d.date_only && d.zone == EventZone::Floating));
}

#[test]
fn event_dates() {
    let parsed = |value: &str| EventDate::parse(value, None);
    assert_eq!(parsed("20261115T1030"), Some(date(2026, 11, 15, (10, 30, 0), EventZone::Floating)));
    assert_eq!(EventDate::parse("20261115T103000", Some("America/New_York")).map(|d| d.zone), Some(EventZone::Named("America/New_York".into())));
    // Not a date: the event keeps no start.
    for value in ["2026111", "20261115Z", "20261115T1030Z", "20261315", "20260229", "20261115T246000", "2026-11-15", "20261115X103000"] {
        assert_eq!(parsed(value), None, "{value}");
    }
    assert!(parsed("20280229").is_some());
    // An all-day event because its start has 8 digits, even without VALUE=DATE.
    let CodePayload::Event(event) = parse("BEGIN:VEVENT\nDTSTART:20261115\nDTEND:BAD\nEND:VEVENT") else { panic!() };
    assert!(event.is_all_day);
    assert_eq!(event.end, None);
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(civil_from_days(days_from_civil(2026, 12, 31) + 1), (2027, 1, 1));
    assert_eq!(civil_from_days(-1), (1969, 12, 31));
}

#[test]
fn setup_codes() {
    let setup = parse("otpauth://totp/GitHub:jean@exemple.fr?secret=JBSWY3DPEHPK3PXP&issuer=GitHub");
    assert_eq!(setup, CodePayload::OneTimePassword { issuer: s("GitHub"), account: s("jean@exemple.fr") });
    assert!(setup.is_secret());
    assert_eq!(setup.primary_value(), None);
    assert_eq!(parse("otpauth:totp/Clicke:jean?secret=JBSWY3DPEHPK3PXP"), CodePayload::OneTimePassword { issuer: s("Clicke"), account: s("jean") });
    // Percent-encoded labels, a label without issuer, and no label at all.
    assert_eq!(parse("otpauth://totp/ACME%20Co:%20john?secret=X"), CodePayload::OneTimePassword { issuer: s("ACME Co"), account: s("john") });
    assert_eq!(parse("otpauth://totp/john?secret=X"), CodePayload::OneTimePassword { issuer: None, account: s("john") });
    assert_eq!(parse("otpauth://totp?secret=X&issuer=Box"), CodePayload::OneTimePassword { issuer: s("Box"), account: None });
}

const SECRETS: [&str; 24] = [
    // Two-factor setup and export.
    "otpauth://totp/GitHub:jean@exemple.fr?secret=JBSWY3DPEHPK3PXP&issuer=GitHub",
    "otpauth:hotp/Clické?secret=JBSWY3DPEHPK3PXP&counter=1",
    "otpauth-migration://offline?data=CjEKCkhlbGxvId6tvu8SGEV4YW1wbGU",
    // Wi-Fi, with or without a network name.
    "WIFI:T:WPA;S:Maison;P:motdepasse;;",
    "WIFI:T:WPA;P:motdepasse;;",
    "wifi:S:Café;T:nopass;;",
    // eSIM activation.
    "LPA:1$smdp.example.com$04386-AGYFT-A74Y8-3F815",
    // Wallet keys: WIF (uncompressed and compressed), extended, hex, Nostr.
    "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ",
    "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
    "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi",
    "0x4c0883a69102937d6231471b5dbb6204fe5129617082792ae468d01a3f362318",
    "nsec1vl029mgpspedva04g90vltkh6fvh240zqtv9k0t9af8935ke9laqsnlfe5",
    // PEM private keys.
    "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\n-----END OPENSSH PRIVATE KEY-----",
    // Recovery phrases.
    "abandon ability able about above absent absorb abstract absurd abuse access accident",
    "legal winner thank year wave sausage worth useful legal winner thank yellow",
    // Links carrying a token, key or password, in the query, fragment or user part.
    "https://clicke.app/reset?token=8f2c1e9a",
    "https://clicke.app/login#access_token=eyJhbGciOi",
    "https://maps.example.com/api?KEY=AIzaSyD",
    "https://jean:motdepasse@nas.example.com/",
    "https://example.com/oauth/callback?state=1&code=4/0AX4XfWh",
    "https://s3.example.com/f.pdf?X-Amz-Signature=abc123",
    "myapp://signin?session=abc123",
    "slack://login?auth_token=xoxp-1",
    "https://example.com/?client_secret=a",
];

#[test]
fn secrets_are_recognized() {
    for payload in SECRETS {
        assert!(is_secret(payload), "{payload}");
        let content = parse(payload);
        assert!(content.is_secret(), "{payload}");
        assert!(!matches!(content, CodePayload::Text(_)), "a secret parsed as plain text: {payload}");
    }
}

#[test]
fn other_codes_are_not_secrets() {
    for payload in [
        "https://clicke.app/pro?ref=test",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://clicke.app/reset?token=",
        "Bonjour de Clicke",
        "3017620422003",
        "mailto:jean@exemple.fr",
        "tel:+33612345678",
        "BEGIN:VCARD\nFN:Jean Dupont\nEND:VCARD",
        // A Bitcoin address is public (a payment request), not a key.
        "bitcoin:1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2?amount=0.01",
        "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2",
        // A broken checksum isn't a key.
        "5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTK",
        // Sentences have short words or punctuation.
        "the meeting is moved to room four on the second floor today",
        "javascript:alert(1)",
        // A user name alone, or an empty password, isn't a credential.
        "https://jean@nas.example.com/",
        "https://jean:@nas.example.com/",
        "",
    ] {
        assert!(!is_secret(payload), "{payload}");
    }
}

#[test]
fn secret_kinds() {
    assert_eq!(parse("otpauth-migration://offline?data=Cj"), CodePayload::Secret(SecretKind::AuthenticatorExport));
    assert_eq!(parse("lpa:1$smdp.example.com$X"), CodePayload::Secret(SecretKind::ESimActivation));
    assert_eq!(parse("KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn"), CodePayload::Secret(SecretKind::PrivateKey));
    assert_eq!(parse("legal winner thank year wave sausage worth useful legal winner thank yellow"), CodePayload::Secret(SecretKind::RecoveryPhrase));
    assert_eq!(parse("myapp://signin?session=abc123"), CodePayload::Secret(SecretKind::Credentials));
    // A web link with a token stays a link (it can be opened), but is a secret.
    let token = parse("https://clicke.app/reset?token=8f2c1e9a");
    assert_eq!(token, link("https://clicke.app/reset?token=8f2c1e9a"));
    assert!(token.is_secret());
    // Any key ending in "token", "secret" or "password", in the fragment too.
    assert!(is_secret("app://x#my_password=1"));
    assert!(is_secret("https://x.com/?apiToken=1"));
    assert!(!is_secret("https://x.com/?tokens=1"));
}

#[test]
fn sepa_transfers() {
    let expected = CodePayload::SepaTransfer(SepaTransfer {
        beneficiary: s("Clické SAS"),
        iban: s("FR7630004000031234567890143"),
        bic: s("BNPAFRPP"),
        amount: s("EUR12.30"),
        reference: s("FACTURE-118"),
    });
    let epc = "BCD\n002\n1\nSCT\nBNPAFRPP\nClické SAS\nFR76 3000 4000 0312 3456 7890 143\nEUR12.30\n\nFACTURE-118\n";
    assert_eq!(parse(epc), expected);
    // CR LF line breaks (the Swift app read these as text).
    assert_eq!(parse(&epc.replace('\n', "\r\n")), expected);
    // Not a credit transfer.
    let instant = "BCD\n002\n1\nINST\nX\nY\nZ\n";
    assert_eq!(parse(instant), CodePayload::Text(instant.into()));
}

#[test]
fn product_numbers_are_text() {
    assert_eq!(parse("3017620422003"), CodePayload::Text("3017620422003".into()));
    // Text keeps its spaces and line breaks.
    assert_eq!(parse(" Bonjour\n"), CodePayload::Text(" Bonjour\n".into()));
    let code = ScannedCode { symbology: "EAN-13".into(), payload: "3017620422003".into(), rect: Default::default(), confidence: 1.0 };
    assert_eq!(code.content(), CodePayload::Text("3017620422003".into()));
}

#[test]
fn swift_doubles() {
    for (value, text) in [
        (2.0, "2.0"),
        (48.8566, "48.8566"),
        (-180.0, "-180.0"),
        (0.0001, "0.0001"),
        (0.00015, "0.00015"),
        (1.5e-5, "1.5e-05"),
        (1e15, "1000000000000000.0"),
        (9_007_199_254_740_992.0, "9007199254740992.0"),
        (9.999999999999998e15, "9.999999999999998e+15"),
        (0.1 + 0.2, "0.30000000000000004"),
        (-0.0, "-0.0"),
    ] {
        assert_eq!(swift_double(value), text);
    }
}
