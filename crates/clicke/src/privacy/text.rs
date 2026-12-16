//! What the privacy check found, in the app's language (`PrivacyKindText.swift`): kinds' names
//! and counts ("2 email addresses", "2 adresses e-mail"). English comes from
//! [`PrivacyKindText`] (Foundation's inflection, measured); French from the Pro table, the words
//! of its `^[…](inflect: true)` markup agreeing with the count.
//!
//! For the privacy check's results (the post composer's privacy row, not ported yet).
#![allow(dead_code)]

use std::collections::BTreeMap;

use clicke_core::privacy::PrivacyKindText;
use clicke_core::redact::RedactionKind;

use crate::i18n::{format_specifiers, is_french, tr_pro};

/// What a kind is, for lists ("Email address").
pub fn name(kind: RedactionKind) -> String { tr_pro(PrivacyKindText::name(kind)) }

/// "2 email addresses".
pub fn count(count: usize, kind: RedactionKind) -> String {
    if is_french() { french(&PrivacyKindText::count_key(kind), count) } else { PrivacyKindText::count(count, kind) }
}

/// "2 email addresses, 1 key or token, & 1 face": most frequent first.
pub fn breakdown(counts: &BTreeMap<RedactionKind, usize>) -> String {
    if !is_french() {
        return PrivacyKindText::breakdown(counts);
    }
    let mut entries: Vec<(RedactionKind, usize)> = counts.iter().filter(|(_, n)| **n > 0).map(|(k, n)| (*k, *n)).collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.raw_value().cmp(b.0.raw_value())));
    let items: Vec<String> = entries.into_iter().map(|(kind, n)| self::count(n, kind)).collect();
    super::and_list(&items)
}

/// "3 items may be sensitive" (help, VoiceOver).
pub fn may_be_sensitive(count: usize) -> String {
    if is_french() { french("^[%lld item](inflect: true) may be sensitive", count) } else { PrivacyKindText::may_be_sensitive(count) }
}

/// "3 Items May Be Sensitive" (a title).
pub fn may_be_sensitive_title(count: usize) -> String {
    if is_french() { french("^[%lld Item](inflect: true) May Be Sensitive", count) } else { PrivacyKindText::may_be_sensitive_title(count) }
}

/// "3 items", where space is short.
pub fn item_count(count: usize) -> String {
    if is_french() { french("^[%lld item](inflect: true)", count) } else { PrivacyKindText::item_count(count) }
}

/// `key`'s French with `count`.
fn french(key: &str, count: usize) -> String { agreed_in_french(&format_specifiers(&tr_pro(key), &[&count]), count) }

/// Words of the Pro table's French markup that never agree ("élément potentiellement sensible").
const INVARIABLE: &[&str] = &["potentiellement"];

/// `text` without its `^[…](inflect: true)` markup, the words in it agreeing with `count` as
/// Foundation inflects French: plural from 2 on ("0 élément", "2 adresses e-mail").
fn agreed_in_french(text: &str, count: usize) -> String {
    const END: &str = "](inflect: true)";
    let (Some(start), Some(end)) = (text.find("^["), text.find(END)) else { return text.to_string() };
    if start > end {
        return text.to_string();
    }
    let inner = &text[start + 2..end];
    let agreed = if count >= 2 { inner.split(' ').map(plural).collect::<Vec<_>>().join(" ") } else { inner.to_string() };
    format!("{}{agreed}{}", &text[..start], &text[end + END.len()..])
}

fn plural(word: &str) -> String {
    let keeps = word.is_empty() || word.starts_with(|c: char| c.is_ascii_digit()) || word.ends_with(['s', 'x']) || INVARIABLE.contains(&word);
    if keeps { word.to_string() } else { format!("{word}s") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_words_agree_with_the_count() {
        // The Pro table's French, formatted.
        assert_eq!(agreed_in_french("^[2 adresse](inflect: true) e-mail", 2), "2 adresses e-mail");
        assert_eq!(agreed_in_french("^[1 adresse](inflect: true) e-mail", 1), "1 adresse e-mail");
        assert_eq!(agreed_in_french("^[0 adresse](inflect: true) e-mail", 0), "0 adresse e-mail");
        assert_eq!(agreed_in_french("^[3 adresse postale](inflect: true)", 3), "3 adresses postales");
        assert_eq!(agreed_in_french("^[2 élément potentiellement sensible](inflect: true)", 2), "2 éléments potentiellement sensibles");
        assert_eq!(agreed_in_french("^[2 mot](inflect: true) de passe", 2), "2 mots de passe");
        assert_eq!(agreed_in_french("^[4 autre élément](inflect: true)", 4), "4 autres éléments");
        assert_eq!(agreed_in_french("^[2 numéro](inflect: true) IBAN", 2), "2 numéros IBAN");
        assert_eq!(agreed_in_french("Pas de balise", 2), "Pas de balise");
    }

    #[test]
    fn english_comes_from_the_core() {
        if is_french() {
            return;
        }
        assert_eq!(count(2, RedactionKind::Email), "2 email addresses");
        assert_eq!(count(2, RedactionKind::AccessToken), "2 key or tokens");
        assert_eq!(name(RedactionKind::Identity), "Your identity");
        assert_eq!(may_be_sensitive(1), "1 item may be sensitive");
        assert_eq!(may_be_sensitive_title(2), "2 Items May Be Sensitive");
        assert_eq!(item_count(3), "3 items");
        let counts = BTreeMap::from([(RedactionKind::Email, 2), (RedactionKind::Face, 1)]);
        assert_eq!(breakdown(&counts), "2 email addresses & 1 face");
    }
}
