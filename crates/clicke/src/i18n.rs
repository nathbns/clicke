//! Localized strings: the Swift app's catalogs (English source + French), built into the binary.
//!
//! `tr("Capture Area")` gives the French text when the system prefers French, else the English.
//! Formatted strings keep the Swift specifiers: `trf("“%@” Isn’t an Image", &[name])` fills
//! `%@`, `%lld`, `%d` and positional `%1$@` in order.
//!
//! The main catalog (`Localizable`) wins; code ported from Swift's `Pro/` uses `tr_pro` where Pro's
//! catalog translates the same English otherwise (23 keys: "Remove", "Width", "Capture"…).

use std::sync::OnceLock;

mod table {
    include!(concat!(env!("OUT_DIR"), "/strings.rs"));
}

fn french() -> bool {
    static FRENCH: OnceLock<bool> = OnceLock::new();
    *FRENCH.get_or_init(|| {
        if let Ok(lang) = std::env::var("CLICKE_LANG") {
            return lang.starts_with("fr");
        }
        prefers_french(&rune::system_languages())
    })
}

/// Like `Bundle.preferredLocalizations`: the first preferred language the app has (English or
/// French) wins, so a Mac set to German then French gets French.
fn prefers_french(languages: &[String]) -> bool {
    languages.iter().find(|l| l.starts_with("fr") || l.starts_with("en")).is_some_and(|l| l.starts_with("fr"))
}

/// Whether strings are shown in French (numbers are then written the French way: "75 %").
pub fn is_french() -> bool {
    french()
}

/// Whether the app speaks French (numbers and units follow it: "50 %" with a narrow space).
pub fn uses_french() -> bool { french() }

fn lookup(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.binary_search_by(|(k, _)| (*k).cmp(key)).ok().map(|i| table[i].1)
}

/// The localized text for a source string or key.
pub fn tr(key: &str) -> String {
    if french() && let Some(v) = lookup(table::FR, key) {
        return v.to_string();
    }
    lookup(table::EN, key).map_or_else(|| key.to_string(), str::to_string)
}

/// [`tr`]: the main catalog's French. Kept for the editor, which names it so.
pub fn tr_app(key: &str) -> String { tr(key) }

/// [`tr_app`], then the arguments in place of the format specifiers.
pub fn trf_app(key: &str, args: &[&dyn std::fmt::Display]) -> String { trf(key, args) }

/// For screens ported from Swift's `Pro/` (strings in `table: "Pro"`): Pro's French where the two
/// catalogs translate the same English differently ("Remove": "Supprimer", not "Retirer").
pub fn tr_pro(key: &str) -> String {
    if french() && let Some(v) = lookup(table::FR_PRO, key) {
        return v.to_string();
    }
    tr(key)
}

/// [`tr`], then the arguments in place of the format specifiers.
pub fn trf(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    format_specifiers(&tr(key), args)
}

/// Replaces `%@`, `%lld`, `%ld`, `%d`, `%f`-style and positional `%n$@` specifiers; `%%` is `%`.
pub fn format_specifiers(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let bytes = template.as_bytes();
    let mut next = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = template[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if bytes.get(i + 1) == Some(&b'%') {
            out.push('%');
            i += 2;
            continue;
        }
        let mut j = i + 1;
        let mut position = None;
        let digits_start = j;
        while j < bytes.len() && bytes[j].is_ascii_digit() { j += 1; }
        if j > digits_start && bytes.get(j) == Some(&b'$') {
            position = template[digits_start..j].parse::<usize>().ok().map(|p| p.saturating_sub(1));
            j += 1;
        } else {
            j = digits_start;
        }
        while j < bytes.len() && matches!(bytes[j], b'l' | b'h' | b'q' | b'.' | b'0'..=b'9') { j += 1; }
        if j < bytes.len() && matches!(bytes[j], b'@' | b'd' | b'i' | b'u' | b'f' | b'g' | b's') {
            let index = position.unwrap_or_else(|| { let n = next; next += 1; n });
            if let Some(a) = args.get(index) { out.push_str(&a.to_string()); }
            i = j + 1;
        } else {
            out.push('%');
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specifiers() {
        assert_eq!(format_specifiers("“%@” Isn’t an Image", &[&"a.txt"]), "“a.txt” Isn’t an Image");
        assert_eq!(format_specifiers("%@ is already used for “%@”.", &[&"⌥⇧4", &"Capture Area"]), "⌥⇧4 is already used for “Capture Area”.");
        assert_eq!(format_specifiers("%2$@ %1$lld", &[&3, &"x"]), "x 3");
        assert_eq!(format_specifiers("100%%", &[]), "100%");
    }

    #[test]
    fn tables_are_sorted_for_binary_search() {
        assert!(table::FR.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(table::FR_PRO.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(table::FR.len() > 500, "the French catalogs are built in");
    }

    #[test]
    fn main_catalog_wins_and_pro_keeps_its_own() {
        assert_eq!(lookup(table::FR, "Recording"), Some("Saisie en cours"));
        assert_eq!(lookup(table::FR_PRO, "Remove"), Some("Supprimer"));
        assert_eq!(lookup(table::FR_PRO, "Capture Area"), None);
    }

    #[test]
    fn the_first_language_the_app_has_wins() {
        let langs = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(prefers_french(&langs(&["fr-FR", "en-US"])));
        assert!(prefers_french(&langs(&["de-DE", "fr-CA", "en"])));
        assert!(!prefers_french(&langs(&["de-DE", "en-GB", "fr"])));
        assert!(!prefers_french(&langs(&["ja-JP"])));
        assert!(!prefers_french(&[]));
    }
}
