use super::*;

#[test]
fn web_links() {
    let url = Url::parse("https://www.apple.com/fr/iphone?x=1#top").unwrap();
    assert_eq!(url.scheme(), Some("https"));
    assert_eq!(url.host(), Some("www.apple.com"));
    assert_eq!(url.path(), "/fr/iphone");
    assert_eq!(url.query(), Some("x=1"));
    assert_eq!(url.fragment(), Some("top"));
    assert_eq!(url.as_str(), "https://www.apple.com/fr/iphone?x=1#top");
    assert_eq!(Url::parse("https://bit.ly/").unwrap().path(), "/");
    assert_eq!(Url::parse("https://clicke.app").unwrap().path(), "");
}

#[test]
fn look_alike_hosts_come_back_in_punycode() {
    // The "а" is Cyrillic.
    assert_eq!(Url::parse("https://аpple.com/login").unwrap().as_str(), "https://xn--pple-43d.com/login");
    assert_eq!(punycode("bücher").as_deref(), Some("bcher-kva"));
    assert_eq!(punycode("münchen").as_deref(), Some("mnchen-3ya"));
    // `host()` gives the IDNA form percent-encoded, as Swift's `url.host()`.
    let books = Url::parse("https://Bücher.EXAMPLE/%41").unwrap();
    assert_eq!(books.as_str(), "https://xn--bcher-kva.example/%41");
    assert_eq!(books.host(), Some("b%C3%BCcher.example"));
    assert_eq!(Url::parse("https://☃.net/").unwrap().as_str(), "https://xn--n3h.net/");
    assert_eq!(Url::parse("https://аpple.com:8080/x").unwrap().host(), Some("%D0%B0pple.com"));
}

#[test]
fn invalid_characters_are_encoded() {
    assert_eq!(Url::parse("https://example.com/café?q=a b").unwrap().as_str(), "https://example.com/caf%C3%A9?q=a%20b");
    // A valid component stays as written; an invalid one is encoded entirely, `%` included
    // (checked against Foundation).
    let cases = [
        ("https://example.com/a%20b%zz", "https://example.com/a%2520b%25zz"),
        ("https://example.com/a%20b", "https://example.com/a%20b"),
        ("https://ex.com/a%41?x= b", "https://ex.com/a%41?x=%20b"),
        ("https://ex.com/a%41 b?x=%41", "https://ex.com/a%2541%20b?x=%41"),
        ("https://ex.com/a?b=%41#x y%41", "https://ex.com/a?b=%41#x%20y%2541"),
        ("https://ex.com/ü?x=%41", "https://ex.com/%C3%BC?x=%41"),
        ("https://jean:p%41 x@ex.com/", "https://jean:p%2541%20x@ex.com/"),
        ("https://ex.com/a|b{c}\"d^e`f", "https://ex.com/a%7Cb%7Bc%7D%22d%5Ee%60f"),
        ("https://ex.com/#a#b", "https://ex.com/#a%23b"),
        ("https://ex.com/[x]", "https://ex.com/%5Bx%5D"),
        ("https://ex.com?x=[1]", "https://ex.com?x=%5B1%5D"),
        ("https://ex.com:/x", "https://ex.com:/x"),
        ("HTTPS://EX.COM/X", "HTTPS://EX.COM/X"),
        ("https://ex%41.com/", "https://ex%41.com/"),
        ("tel:+٣3", "tel:+%D9%A33"),
    ];
    for (text, expected) in cases {
        assert_eq!(Url::parse(text).unwrap().as_str(), expected);
    }
    assert_eq!(Url::parse("https://ex.com/a?b=%41#x y%41").unwrap().decoded_fragment().as_deref(), Some("x y%41"));
}

#[test]
fn impossible_hosts_and_ports_fail() {
    assert!(Url::parse("https://exa<mple.com/").is_none());
    assert!(Url::parse("https://example.com:80a/").is_none());
    assert!(Url::parse("").is_none());
    assert!(Url::parse("https://ex.com\\x").is_none());
    assert!(Url::parse("https://exa mple.com/").is_none());
    assert_eq!(Url::parse("http://[::1]:8080/x").unwrap().host(), Some("::1"));
}

#[test]
fn user_and_password() {
    let url = Url::parse("https://jean:mot%20de@nas.example.com/").unwrap();
    assert_eq!(url.user().as_deref(), Some("jean"));
    assert_eq!(url.password().as_deref(), Some("mot de"));
    assert_eq!(url.host(), Some("nas.example.com"));
    assert_eq!(Url::parse("https://nas.example.com/").unwrap().password(), None);
}

#[test]
fn schemes_without_authority() {
    let url = Url::parse("otpauth:totp/Clicke:jean?secret=X").unwrap();
    assert_eq!(url.host(), None);
    assert_eq!(url.path(), "totp/Clicke:jean");
    let mail = Url::parse("mailto:jean@exemple.fr?subject=Bonjour%20toi").unwrap();
    assert_eq!(mail.path(), "jean@exemple.fr");
    assert_eq!(mail.query_items().unwrap(), vec![QueryItem { name: "subject".into(), value: Some("Bonjour toi".into()) }]);
    // A relative URL, as Foundation reads text without a scheme.
    assert_eq!(Url::parse("www.clicke.app").unwrap().scheme(), None);
}

#[test]
fn query_items_decode() {
    assert_eq!(query_items("a=1&b&c=%C3%A9"), vec![
        QueryItem { name: "a".into(), value: Some("1".into()) },
        QueryItem { name: "b".into(), value: None },
        QueryItem { name: "c".into(), value: Some("é".into()) },
    ]);
    assert!(query_items("").is_empty());
    assert_eq!(Url::parse("https://x.com/").unwrap().query_items(), None);
}

#[test]
fn percent_decoding() {
    assert_eq!(removing_percent_encoding("jean%40exemple.fr").as_deref(), Some("jean@exemple.fr"));
    assert_eq!(removing_percent_encoding("100%"), None);
    assert_eq!(removing_percent_encoding("%FF"), None);
    // As the `URLComponents.queryItems` setter: `+`, `?` and `/` stay.
    assert_eq!(encode_query_item("Salut & co = 1+1 #x é?/"), "Salut%20%26%20co%20%3D%201+1%20%23x%20%C3%A9?/");
    assert_eq!(encode_path("a b@x.fr?y"), "a%20b@x.fr%3Fy");
    // A value that doesn't decode to text is missing.
    assert_eq!(query_items("a=%C3"), vec![QueryItem { name: "a".into(), value: None }]);
    // An invalid query is encoded first, so its broken escape stays as written (as Foundation).
    assert_eq!(Url::parse("sms:+336?body=a%zz").unwrap().query_items().unwrap()[0].value.as_deref(), Some("a%zz"));
}
