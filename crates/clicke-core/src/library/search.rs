//! Finds captures by the text recognized in them, the app they came from, their kind and their
//! date ("invoice", "safari", "recording", "yesterday", "oct 12", "2026-10-26")
//! (`LibrarySearch`, `DateWords`).
//!
//! Every word of the query must match (in any field). Text and app names match anywhere inside;
//! dates and kinds match from the start of a word, so "26" finds the 26th, not all of 2026.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::item::{ItemId, ItemKind};
use super::time::{Day, Zone, day_of, weekday};
use crate::cancel::Cancel;
use crate::codes::civil_from_days;

// MARK: - Folding

/// Case, accents and width don't matter ("Café" finds "cafe", "ＡＢＣ" finds "abc").
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char(c, &mut out);
    }
    out
}

fn fold_char(c: char, out: &mut String) {
    for d in std::iter::once(c).nfd() {
        if is_combining_mark(d) {
            continue;
        }
        let d = narrow(d);
        out.extend(d.to_lowercase());
    }
}

/// Full-width forms as their ASCII letters, digits and signs; the ideographic space as a space.
fn narrow(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFF01 + 0x21).unwrap_or(c),
        '\u{3000}' => ' ',
        _ => c,
    }
}

fn is_newline(c: char) -> bool { matches!(c, '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}') }

// MARK: - Records and Queries

/// What a capture can be found by. Strings are folded (`fold`).
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: ItemId,
    /// Seconds since 1970.
    pub date: f64,
    pub kind: ItemKind,
    pub is_favorite: bool,
    pub app_name: String,
    pub text: String,
}

/// The words of a search, folded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub tokens: Vec<String>,
}

impl Query {
    pub fn new(text: &str) -> Query {
        Query { tokens: fold(text).split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).map(str::to_string).collect() }
    }

    pub fn is_empty(&self) -> bool { self.tokens.is_empty() }
}

/// Where a record matched, for the card: text matches show an excerpt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub matches_text: bool,
}

/// The words in the user's language that find a kind, favorites, today or yesterday, next to
/// the English ones (the app passes `tr("screenshot")`…).
#[derive(Clone, Debug, PartialEq)]
pub struct Keywords {
    screenshot: Vec<String>,
    recording: Vec<String>,
    gif: Vec<String>,
    favorite: Vec<String>,
    today: Vec<String>,
    yesterday: Vec<String>,
}

impl Keywords {
    /// `localized` translates an English source string ("screenshot", "recording", "video",
    /// "favorite", "today", "yesterday").
    pub fn new(localized: impl Fn(&str) -> String) -> Keywords {
        let words = |english: &[&str], keys: &[&str]| -> Vec<String> {
            let mut all: Vec<String> = english.iter().map(|w| fold(w)).chain(keys.iter().map(|k| fold(&localized(k)))).collect();
            all.sort();
            all.dedup();
            all
        };
        Keywords {
            screenshot: words(&["screenshot", "image", "capture"], &["screenshot"]),
            recording: words(&["recording", "video", "movie"], &["recording", "video"]),
            gif: words(&["gif", "animation"], &[]),
            favorite: words(&["favorite", "favourite", "starred"], &["favorite"]),
            today: words(&["today"], &["today"]),
            yesterday: words(&["yesterday"], &["yesterday"]),
        }
    }

    /// The English words only.
    pub fn english() -> Keywords { Keywords::new(str::to_string) }

    fn kind(&self, kind: ItemKind) -> &[String] {
        match kind {
            ItemKind::Screenshot => &self.screenshot,
            ItemKind::Recording => &self.recording,
            ItemKind::Gif => &self.gif,
        }
    }
}

// MARK: - Matching

/// The records matching `query`, by id. Checks `cancel` as it goes (a newer search replaces it):
/// empty when cancelled.
pub fn search(records: &[Record], query: &Query, words: &mut DateWords<'_>, keywords: &Keywords, cancel: &Cancel) -> HashMap<ItemId, Match> {
    let mut matches = HashMap::new();
    if query.is_empty() {
        return matches;
    }
    for (index, record) in records.iter().enumerate() {
        if index % 256 == 0 && cancel.is_cancelled() {
            return HashMap::new();
        }
        let date_words = words.words(record.date);
        if let Some(found) = matches_record(record, query, date_words, keywords) {
            matches.insert(record.id, found);
        }
    }
    matches
}

/// Whether every word of `query` is found in `record`.
pub fn matches_record(record: &Record, query: &Query, date_words: &[String], keywords: &Keywords) -> Option<Match> {
    let mut matches_text = false;
    let prefixes = |words: &[String], token: &str| words.iter().any(|w| w.starts_with(token));
    for token in &query.tokens {
        if record.text.contains(token.as_str()) {
            matches_text = true;
            continue;
        }
        if record.app_name.contains(token.as_str())
            || prefixes(keywords.kind(record.kind), token)
            || (record.is_favorite && prefixes(&keywords.favorite, token))
            || prefixes(date_words, token)
        {
            continue;
        }
        return None;
    }
    Some(Match { matches_text })
}

// MARK: - Excerpts

/// A line of recognized text shortened around a match, with the byte ranges of the words to
/// highlight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Excerpt {
    pub text: String,
    pub highlights: Vec<Range<usize>>,
}

/// `text` folded, with the index of the character of `text` every byte comes from.
struct Folded {
    text: String,
    origin: Vec<usize>,
}

impl Folded {
    fn new(chars: &[char]) -> Folded {
        let mut text = String::new();
        let mut origin = Vec::new();
        for (i, &c) in chars.iter().enumerate() {
            let before = text.len();
            fold_char(c, &mut text);
            origin.resize(origin.len() + text.len() - before, i);
        }
        Folded { text, origin }
    }

    /// Character ranges (in the source) of every occurrence of `token`.
    fn occurrences(&self, token: &str) -> Vec<Range<usize>> {
        if token.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        let mut from = 0;
        while let Some(offset) = self.text[from..].find(token) {
            let start = from + offset;
            let end = start + token.len();
            found.push(self.origin[start]..self.origin[end - 1] + 1);
            from = end;
        }
        found
    }
}

/// The line of `text` where the query's first matching word is, shortened around it (about a
/// third of `maximum_length` before it), with the words to highlight. `None` if no word is in
/// the text.
pub fn excerpt(text: &str, query: &Query, maximum_length: usize) -> Option<Excerpt> {
    let chars: Vec<char> = text.chars().collect();
    let folded = Folded::new(&chars);
    let first = query.tokens.iter().find_map(|t| folded.occurrences(t).into_iter().next())?;

    let line_start = chars[..first.start].iter().rposition(|&c| is_newline(c)).map_or(0, |i| i + 1);
    let line_end = chars[first.end..].iter().position(|&c| is_newline(c)).map_or(chars.len(), |i| first.end + i);
    let (mut start, mut end) = (line_start, line_end);
    let (mut prefix, mut suffix) = ("", "");
    if line_end - line_start > maximum_length {
        let before = maximum_length / 3;
        if first.start - line_start > before {
            start = first.start - before;
            prefix = "…";
        }
        if line_end - start > maximum_length {
            end = start + maximum_length;
            suffix = "…";
        }
    }
    let line: String = chars[start..end].iter().map(|&c| if c == '\t' { ' ' } else { c }).collect();
    let trimmed = line.trim_matches(|c: char| c.is_whitespace() && !is_newline(c));
    let excerpt = format!("{prefix}{trimmed}{suffix}");

    let excerpt_chars: Vec<char> = excerpt.chars().collect();
    let mut byte_of = Vec::with_capacity(excerpt_chars.len() + 1);
    let mut offset = 0;
    for c in &excerpt_chars {
        byte_of.push(offset);
        offset += c.len_utf8();
    }
    byte_of.push(offset);
    let excerpt_folded = Folded::new(&excerpt_chars);
    let highlights = query.tokens.iter().flat_map(|t| excerpt_folded.occurrences(t)).map(|r| byte_of[r.start]..byte_of[r.end]).collect();
    Some(Excerpt { text: excerpt, highlights })
}

// MARK: - Date Words

/// Names of weekdays and months in one language, as `DateFormatter` writes them with the formats
/// "EEEE", "EEE", "MMMM" and "MMM". Sunday first, January first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateNames {
    pub weekdays: [String; 7],
    pub short_weekdays: [String; 7],
    pub months: [String; 12],
    pub short_months: [String; 12],
}

impl DateNames {
    /// `en_US_POSIX`'s names (always searched, next to the user's language).
    pub fn english() -> DateNames {
        let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        DateNames {
            weekdays: strings(&["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]).try_into().unwrap_or_default(),
            short_weekdays: strings(&["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]).try_into().unwrap_or_default(),
            months: strings(&[
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ])
            .try_into()
            .unwrap_or_default(),
            short_months: strings(&["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]).try_into().unwrap_or_default(),
        }
    }
}

/// The words a date can be found by, in the user's language and in English: "today",
/// "yesterday", the weekday, the month (full and short), the day, the year and "2026-10-26".
/// Cached per day.
pub struct DateWords<'a> {
    zone: &'a dyn Zone,
    today: Day,
    names: Vec<DateNames>,
    keywords: &'a Keywords,
    cache: HashMap<Day, Vec<String>>,
}

impl<'a> DateWords<'a> {
    /// `names`: the user's language first; English is added.
    pub fn new(now: f64, zone: &'a dyn Zone, mut names: Vec<DateNames>, keywords: &'a Keywords) -> DateWords<'a> {
        names.push(DateNames::english());
        DateWords { zone, today: day_of(now, zone), names, keywords, cache: HashMap::new() }
    }

    pub fn words(&mut self, date: f64) -> &[String] {
        let day = day_of(date, self.zone);
        if !self.cache.contains_key(&day) {
            let words = self.make(day);
            self.cache.insert(day, words);
        }
        self.cache.get(&day).map_or(&[], Vec::as_slice)
    }

    fn make(&self, day: Day) -> Vec<String> {
        let (year, month, number) = civil_from_days(day);
        let w = weekday(day) as usize;
        let m = month as usize - 1;
        let mut words: Vec<String> = Vec::new();
        for names in &self.names {
            for name in [&names.weekdays[w], &names.short_weekdays[w], &names.months[m], &names.short_months[m]] {
                words.push(fold(name).trim_matches(|c: char| c.is_ascii_punctuation() || is_punctuation(c)).to_string());
            }
        }
        words.push(number.to_string());
        words.push(year.to_string());
        words.push(format!("{year:04}-{month:02}-{number:02}"));
        if day == self.today {
            words.extend(self.keywords.today.iter().cloned());
        } else if day == self.today - 1 {
            words.extend(self.keywords.yesterday.iter().cloned());
        }
        let mut seen = HashSet::new();
        words.retain(|w| !w.is_empty() && seen.insert(w.clone()));
        words
    }
}

/// Punctuation outside ASCII that trims off a month's abbreviation ("janv.", "‹…›").
fn is_punctuation(c: char) -> bool {
    matches!(c, '\u{00A1}' | '\u{00A7}' | '\u{00AB}' | '\u{00B6}' | '\u{00B7}' | '\u{00BB}' | '\u{00BF}' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}')
}

#[cfg(test)]
mod tests {
    use super::super::time::{CentralEuropeanZone, instant_of};
    use super::*;

    const ZONE: CentralEuropeanZone = CentralEuropeanZone;

    /// Monday 26 October 2026, 15:00 in Paris.
    fn now() -> f64 { instant_of(2026, 10, 26, 15, 0, &ZONE) }

    fn date(day: u32, month: u32, year: i32, hour: u32) -> f64 { instant_of(year, month, day, hour, 0, &ZONE) }

    fn october(day: u32) -> f64 { date(day, 10, 2026, 10) }

    fn record(date: f64, kind: ItemKind, text: &str, app: &str, is_favorite: bool) -> Record {
        Record { id: ItemId::random(), date, kind, is_favorite, app_name: fold(app), text: fold(text) }
    }

    fn shot(date: f64) -> Record { record(date, ItemKind::Screenshot, "", "", false) }

    fn find(query: &str, records: &[Record]) -> HashSet<ItemId> {
        let keywords = Keywords::english();
        let mut words = DateWords::new(now(), &ZONE, Vec::new(), &keywords);
        search(records, &Query::new(query), &mut words, &keywords, &Cancel::never()).into_keys().collect()
    }

    fn ids(records: &[&Record]) -> HashSet<ItemId> { records.iter().map(|r| r.id).collect() }

    #[test]
    fn folding_ignores_case_accents_and_width() {
        assert_eq!(fold("Café ÉLAN"), "cafe elan");
        assert_eq!(fold("ＡＢＣ１"), "abc1");
        assert_eq!(fold("Facture n° 2026"), "facture n° 2026");
    }

    #[test]
    fn finds_text_ignoring_case_and_accents() {
        let invoice = record(october(20), ItemKind::Screenshot, "Facture n° 2026-104\nTotal à payer : 42 €", "", false);
        let other = record(october(20), ItemKind::Screenshot, "Weekly report", "", false);
        assert_eq!(find("FACTURE a payer", &[invoice.clone(), other]), ids(&[&invoice]));
    }

    #[test]
    fn every_word_must_match_somewhere() {
        let safari = record(october(26), ItemKind::Screenshot, "Pull request #42", "Safari", false);
        let xcode = record(october(26), ItemKind::Screenshot, "Pull request #42", "Xcode", false);
        let records = [safari.clone(), xcode.clone()];
        assert_eq!(find("pull safari", &records), ids(&[&safari]));
        assert_eq!(find("pull", &records), ids(&[&safari, &xcode]));
        assert!(find("pull figma", &records).is_empty());
    }

    #[test]
    fn reports_whether_the_text_matched() {
        let record = record(october(26), ItemKind::Screenshot, "Quarterly revenue", "Numbers", false);
        let keywords = Keywords::english();
        let mut words = DateWords::new(now(), &ZONE, Vec::new(), &keywords);
        let by_app = search(std::slice::from_ref(&record), &Query::new("numbers"), &mut words, &keywords, &Cancel::never());
        let by_text = search(std::slice::from_ref(&record), &Query::new("revenue"), &mut words, &keywords, &Cancel::never());
        assert_eq!(by_app[&record.id], Match { matches_text: false });
        assert_eq!(by_text[&record.id], Match { matches_text: true });
    }

    #[test]
    fn empty_query_finds_nothing() {
        assert!(Query::new("  ,  ").is_empty());
        assert!(find("", &[shot(october(26))]).is_empty());
    }

    #[test]
    fn a_cancelled_search_finds_nothing() {
        let keywords = Keywords::english();
        let mut words = DateWords::new(now(), &ZONE, Vec::new(), &keywords);
        let cancel = Cancel::new();
        cancel.cancel();
        assert!(search(&[shot(october(26))], &Query::new("today"), &mut words, &keywords, &cancel).is_empty());
    }

    #[test]
    fn finds_kinds_and_favorites() {
        let shot = shot(october(26));
        let video = record(october(26), ItemKind::Recording, "", "", false);
        let gif = record(october(26), ItemKind::Gif, "", "", true);
        let records = [shot.clone(), video.clone(), gif.clone()];
        assert_eq!(find("recording", &records), ids(&[&video]));
        assert_eq!(find("video", &records), ids(&[&video]));
        assert_eq!(find("gif", &records), ids(&[&gif]));
        assert_eq!(find("screensh", &records), ids(&[&shot]));
        assert_eq!(find("favorite", &records), ids(&[&gif]));
    }

    #[test]
    fn localized_keywords_find_too() {
        let keywords = Keywords::new(|key| match key {
            "screenshot" => "capture d’écran".into(),
            "today" => "aujourd’hui".into(),
            other => other.into(),
        });
        let mut words = DateWords::new(now(), &ZONE, Vec::new(), &keywords);
        let shot = shot(october(26));
        assert_eq!(search(std::slice::from_ref(&shot), &Query::new("aujourd"), &mut words, &keywords, &Cancel::never()).len(), 1);
    }

    #[test]
    fn finds_relative_days() {
        let today = shot(date(26, 10, 2026, 9));
        let yesterday = shot(date(25, 10, 2026, 23));
        let older = shot(october(12));
        let records = [today.clone(), yesterday.clone(), older];
        assert_eq!(find("today", &records), ids(&[&today]));
        assert_eq!(find("yesterday", &records), ids(&[&yesterday]));
    }

    #[test]
    fn finds_weekdays_months_days_and_years() {
        let monday = shot(october(26));
        let october12 = shot(october(12));
        // A Tuesday.
        let last_year = shot(date(4, 3, 2025, 10));
        let records = [monday.clone(), october12.clone(), last_year.clone()];
        assert_eq!(find("monday", &records), ids(&[&monday, &october12]));
        assert_eq!(find("oct 12", &records), ids(&[&october12]));
        assert_eq!(find("october", &records), ids(&[&monday, &october12]));
        assert_eq!(find("mar", &records), ids(&[&last_year]));
        assert_eq!(find("2025", &records), ids(&[&last_year]));
        assert_eq!(find("2026-10-12", &records), ids(&[&october12]));
    }

    #[test]
    fn french_month_abbreviations_lose_their_period() {
        let keywords = Keywords::english();
        let mut french = DateNames::english();
        french.short_months[0] = "janv.".into();
        let mut words = DateWords::new(now(), &ZONE, vec![french], &keywords);
        assert!(words.words(date(5, 1, 2026, 10)).contains(&"janv".to_string()));
    }

    #[test]
    fn day_numbers_match_whole_words_only() {
        // "26" is the 26th, not every capture of 2026.
        let the26th = shot(october(26));
        let the12th = shot(october(12));
        assert_eq!(find("26", &[the26th.clone(), the12th]), ids(&[&the26th]));
    }

    #[test]
    fn excerpt_shows_the_matching_line() {
        let text = "Header\nThe invoice total is 42 €\nFooter";
        let excerpt = excerpt(text, &Query::new("TOTAL"), 80).unwrap();
        assert_eq!(excerpt.text, "The invoice total is 42 €");
        let highlighted: Vec<&str> = excerpt.highlights.iter().map(|r| &excerpt.text[r.clone()]).collect();
        assert_eq!(highlighted, ["total"]);
    }

    #[test]
    fn excerpts_highlight_accented_words() {
        let excerpt = excerpt("Total à payer : 42 €", &Query::new("a payer"), 80).unwrap();
        let highlighted: Vec<&str> = excerpt.highlights.iter().map(|r| &excerpt.text[r.clone()]).collect();
        assert_eq!(highlighted, ["a", "à", "a", "payer"]);
    }

    #[test]
    fn long_lines_are_shortened_around_the_match() {
        let line = format!("{}needle{}", "lorem ipsum ".repeat(20), " dolor sit".repeat(20));
        let excerpt = excerpt(&line, &Query::new("needle"), 60).unwrap();
        assert!(excerpt.text.starts_with('…'));
        assert!(excerpt.text.ends_with('…'));
        assert!(excerpt.text.contains("needle"));
        assert!(excerpt.text.chars().count() <= 62);
        assert_eq!(super::excerpt(&line, &Query::new("absent"), 80), None);
    }
}
