use super::*;
use crate::redact::kind::SensitiveTextKind::*;

fn found(text: &str) -> Vec<(SensitiveTextKind, &str)> {
    SensitiveTextPatterns::matches(text).into_iter().map(|m| (m.kind, &text[m.range])).collect()
}

fn kinds(text: &str) -> Vec<SensitiveTextKind> { found(text).into_iter().map(|(kind, _)| kind).collect() }

#[test]
fn emails_start_where_their_address_starts() {
    let text = "Mail jean.dupont@example.com, foo,bar@example.org and (x@y.io)";
    let emails: Vec<&str> = found(text).into_iter().filter(|(k, _)| *k == Email).map(|(_, t)| t).collect();
    assert_eq!(emails, ["jean.dupont@example.com", "bar@example.org", "x@y.io"]);
}

#[test]
fn long_tokens_are_matched_in_linear_time() {
    // About 25 ms on Apple silicon in Swift; the email pattern used to take over 20 s on it.
    let token = "abcdefghij".repeat(5_000);
    let best = (0..3)
        .map(|_| {
            let start = std::time::Instant::now();
            let _ = SensitiveTextPatterns::matches(&token);
            start.elapsed()
        })
        .min()
        .unwrap();
    // Debug builds are several times slower than Swift's optimized build.
    let limit = if cfg!(debug_assertions) { 1000 } else { 100 };
    assert!(best.as_millis() < limit, "{best:?}");
}

#[test]
fn values_after_keywords_hide_only_the_value() {
    assert_eq!(found("export OPENAI_API_KEY=sk-proj-Q7f2LmZ9xK4vB8nR3tY6wE1u"), [(AccessToken, "sk-proj-Q7f2LmZ9xK4vB8nR3tY6wE1u")]);
    assert_eq!(found("password: Tr0ub4dor&3xyz"), [(AccessToken, "Tr0ub4dor&3xyz")]);
    assert_eq!(found("DB_PASS=secret123"), [(AccessToken, "secret123")]);
    assert_eq!(found("x_pass: hunter2"), [(AccessToken, "hunter2")]);
    assert_eq!(found("A_PASS=TOKEN=xyzw"), [(AccessToken, "TOKEN=xyzw")]);
    // ICU's `(?<=_)pass`: a bare "pass" isn't a keyword.
    assert!(found("PASS: abcdef").is_empty());
    assert!(found("bypass = something").is_empty());
    assert_eq!(found("Authorization: Basic dXNlcjpwYXNzd29yZA=="), [(AccessToken, "dXNlcjpwYXNzd29yZA==")]);
}

#[test]
fn financial_numbers_are_validated() {
    assert_eq!(found("IBAN FR76 3000 6000 0112 3456 7890 189"), [(Iban, "FR76 3000 6000 0112 3456 7890 189")]);
    assert_eq!(found("Card: 4111 1111 1111 1111"), [(PaymentCard, "4111 1111 1111 1111")]);
    assert_eq!(kinds("4111 1111 1111 1112"), [PhoneNumber].repeat(0));
    assert_eq!(found("x 4111111111111111."), [(PaymentCard, "4111111111111111")]);
}

#[test]
fn addresses_and_numbers() {
    assert_eq!(found("Server 192.168.10.42 is down"), [(IpAddress, "192.168.10.42")]);
    assert_eq!(found("10.0.0.1. and 10.0.0.2.3 and 10.0.0.3"), [(IpAddress, "10.0.0.1"), (IpAddress, "10.0.0.3")]);
    assert_eq!(found("Call me at +33 6 12 34 56 78"), [(PhoneNumber, "+33 6 12 34 56 78")]);
    assert!(found("Version 26.1 (25B78)").is_empty());
    assert!(found("cd ./build/ios/1.2.3/").is_empty());
    assert!(found("at 10:42:00 and 12:30").is_empty());
}

#[test]
fn look_alikes_are_matched_and_ranges_refer_to_the_original() {
    let text = "jеan@ехample.com"; // Cyrillic е, х
    assert_eq!(found(text), [(Email, text)]);
    let wide = "ｊｅａｎ＠ｅｘａｍｐｌｅ．ｃｏｍ";
    assert_eq!(found(wide), [(Email, wide)]);
    assert_eq!(SensitiveTextPatterns::folding_confusables("Ø—"), Some("0-".into()));
    assert_eq!(SensitiveTextPatterns::folding_confusables("café"), None);
    assert_eq!(SensitiveTextPatterns::folding_confusables("abc"), None);
}

#[test]
fn private_key_lines() {
    assert!(SensitiveTextPatterns::is_private_key_header("-----BEGIN RSA PRIVATE KEY-----"));
    assert!(SensitiveTextPatterns::is_private_key_header("‐‐‐‐‐BEGIN EC PRIVATE KEY‐‐‐‐‐"));
    assert!(!SensitiveTextPatterns::is_private_key_header("-----BEGIN CERTIFICATE-----"));
    assert!(SensitiveTextPatterns::is_private_key_footer("-----END OPENSSH PRIVATE KEY-----"));
    assert!(SensitiveTextPatterns::is_private_key_body("MIIEpAIBAAKCAQEA3Tz2mr7SZiAMfQyuvBjM9Oi"));
    assert!(SensitiveTextPatterns::is_private_key_body("MIIEpAIBAAKCAQEA3Tz2mr7SZiAM*QyuvBjM9Oi"));
    assert!(SensitiveTextPatterns::is_private_key_body("Proc-Type: 4,ENCRYPTED"));
    assert!(!SensitiveTextPatterns::is_private_key_body("just some words, here."));
}

/// The Swift harness's output format: `kind[lower,upper]` in characters, then the key line flags.
fn describe(text: &str) -> String {
    let matches: Vec<String> = SensitiveTextPatterns::matches(text)
        .into_iter()
        .map(|m| {
            let range = crate::redact::chars::char_range(text, &m.range);
            format!("{}[{},{}]", m.kind.raw_value(), range.start, range.end)
        })
        .collect();
    format!(
        "{} | H={} F={} B={}",
        matches.join(" "),
        u8::from(SensitiveTextPatterns::is_private_key_header(text)),
        u8::from(SensitiveTextPatterns::is_private_key_footer(text)),
        u8::from(SensitiveTextPatterns::is_private_key_body(text))
    )
}

/// Expected results produced by running the Swift `SensitiveTextPatterns` on the same lines.
const PARITY: &[(&str, &str)] = &include!("patterns_parity.in");

#[test]
fn same_results_as_the_swift_patterns() {
    for (text, expected) in PARITY {
        assert_eq!(describe(text), *expected, "{text}");
    }
}

/// Prints the results for the lines of `$CLICKE_PATTERN_CORPUS` (to compare with Swift's).
#[test]
#[ignore]
fn dump_corpus() {
    let Ok(path) = std::env::var("CLICKE_PATTERN_CORPUS") else { return };
    for line in std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.is_empty()) {
        println!("{}", describe(&line.replace("\\t", "\t")));
    }
}
