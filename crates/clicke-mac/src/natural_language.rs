//! Natural Language, on device: people's names (NLTagger), the main language of a text
//! (NLLanguageRecognizer) and word counts (NLTokenizer). Each call makes its own tagger,
//! recognizer or tokenizer, so every function is thread-safe; all are blocking. Texts are never
//! logged.

use std::cell::RefCell;
use std::ops::Range;
use std::ptr::NonNull;

use block2::StackBlock;
use clicke_core::redact::chars::{clusters, is_punctuation};
use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSRange, NSString};
use objc2_natural_language::{NLLanguageRecognizer, NLTag, NLTagPersonalName, NLTagSchemeNameType, NLTagger, NLTaggerOptions, NLTokenUnit, NLTokenizer};

/// Languages whose words aren't separated by spaces: counted in characters.
const CHARACTER_COUNTED_LANGUAGES: [&str; 4] = ["zh-Hans", "zh-Hant", "ja", "ko"];

/// Byte ranges of the personal names the tagger finds in `text` (words, punctuation and
/// whitespace omitted, names joined: "Jean de La Fontaine" is one range), like
/// `enumerateTags(in:unit: .word, scheme: .nameType, options: [.omitPunctuation, .omitWhitespace, .joinNames])`.
pub fn personal_names(text: &str) -> Vec<Range<usize>> {
    if text.is_empty() {
        return Vec::new();
    }
    // SAFETY: framework constants, set once when NaturalLanguage loads and never written after.
    let (Some(scheme), Some(personal_name)) = (unsafe { NLTagSchemeNameType }, unsafe { NLTagPersonalName }) else {
        return Vec::new();
    };
    let map = Utf16Map::new(text);
    autoreleasepool(|_| {
        let string = NSString::from_str(text);
        let schemes = NSArray::from_slice(&[scheme]);
        // SAFETY: `schemes` holds tag scheme constants; the tagger is created and used on this
        // thread only.
        let tagger = unsafe { NLTagger::initWithTagSchemes(NLTagger::alloc(), &schemes) };
        // SAFETY: `string` is a valid NSString the tagger retains.
        unsafe { tagger.setString(Some(&string)) };
        let found: RefCell<Vec<NSRange>> = RefCell::new(Vec::new());
        let block = StackBlock::new(|tag: *mut NLTag, range: NSRange, _stop: NonNull<Bool>| {
            // SAFETY: the tagger passes a valid tag or null, alive for the call.
            if unsafe { tag.as_ref() }.is_some_and(|tag| tag.isEqualToString(personal_name)) {
                found.borrow_mut().push(range);
            }
        });
        let options = NLTaggerOptions::OmitPunctuation | NLTaggerOptions::OmitWhitespace | NLTaggerOptions::JoinNames;
        // SAFETY: the range covers the tagger's string (UTF-16 length); `scheme` is one of the
        // tagger's schemes; the block runs synchronously, before `found` is read.
        unsafe { tagger.enumerateTagsInRange_unit_scheme_options_usingBlock(NSRange::new(0, string.length()), NLTokenUnit::Word, scheme, options, &block) };
        found.into_inner().into_iter().filter_map(|range| map.byte_range(range)).collect()
    })
}

/// The main language of `text` (BCP 47 raw value: "en", "fr", "zh-Hans"; "und" when it can't
/// tell), `None` when the recognizer gives none (an empty text).
pub fn dominant_language(text: &str) -> Option<String> {
    autoreleasepool(|_| {
        let string = NSString::from_str(text);
        // SAFETY: a fresh recognizer, used on this thread only.
        let recognizer = unsafe { NLLanguageRecognizer::new() };
        // SAFETY: `string` is a valid NSString.
        unsafe { recognizer.processString(&string) };
        // SAFETY: a plain property read.
        unsafe { recognizer.dominantLanguage() }.map(|language| language.to_string())
    })
}

/// Words of `text`, or characters when its main language doesn't separate words with spaces
/// (Chinese, Japanese, Korean): `(count, is_characters)`, like Swift's `TextStatistics.wordCount(of:)`.
/// Characters are counted as approximate grapheme clusters, without whitespace and punctuation.
pub fn word_count(text: &str) -> (usize, bool) {
    if let Some(language) = dominant_language(text)
        && CHARACTER_COUNTED_LANGUAGES.contains(&language.as_str())
    {
        let count = clusters(text).filter(|(_, cluster)| cluster.chars().next().is_some_and(|c| !c.is_whitespace() && !is_punctuation(c))).count();
        return (count, true);
    }
    autoreleasepool(|_| {
        let string = NSString::from_str(text);
        // SAFETY: a fresh tokenizer, used on this thread only.
        let tokenizer = unsafe { NLTokenizer::initWithUnit(NLTokenizer::alloc(), NLTokenUnit::Word) };
        // SAFETY: `string` is a valid NSString the tokenizer retains.
        unsafe { tokenizer.setString(Some(&string)) };
        // SAFETY: the range covers the tokenizer's string.
        let tokens = unsafe { tokenizer.tokensForRange(NSRange::new(0, string.length())) };
        (tokens.count(), false)
    })
}

/// UTF-16 offsets (`NSRange`) of a Rust string, as byte offsets.
pub(crate) struct Utf16Map {
    /// Byte offset of each UTF-16 offset; `None` inside a surrogate pair.
    bytes: Vec<Option<usize>>,
}

impl Utf16Map {
    pub(crate) fn new(text: &str) -> Utf16Map {
        let mut bytes = Vec::with_capacity(text.len() + 1);
        for (offset, c) in text.char_indices() {
            bytes.push(Some(offset));
            if c.len_utf16() == 2 {
                bytes.push(None);
            }
        }
        bytes.push(Some(text.len()));
        Utf16Map { bytes }
    }

    /// The bytes of `range`, unless it's out of the text or splits a character.
    pub(crate) fn byte_range(&self, range: NSRange) -> Option<Range<usize>> {
        let start = (*self.bytes.get(range.location)?)?;
        let end = (*self.bytes.get(range.location.checked_add(range.length)?)?)?;
        (start <= end).then_some(start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&str> { personal_names(text).into_iter().map(|r| &text[r]).collect() }

    #[test]
    fn finds_people_names() {
        let found = names("Sarah Martin replied to Paul Durand yesterday");
        assert!(found.contains(&"Sarah Martin"), "{} names", found.len());
        assert!(found.contains(&"Paul Durand"), "{} names", found.len());
        assert!(names("").is_empty());
        assert!(names("the quick brown fox jumps over the lazy dog").is_empty());
    }

    #[test]
    fn name_ranges_survive_wide_characters() {
        let text = "🙂 Café — Sarah Martin replied to Paul Durand yesterday";
        let found = names(text);
        assert!(found.contains(&"Sarah Martin"), "{} names", found.len());
    }

    #[test]
    fn recognizes_the_main_language() {
        assert_eq!(dominant_language("Bonjour à tous, comment allez-vous aujourd'hui ? Il fait beau.").as_deref(), Some("fr"));
        assert_eq!(dominant_language("The weather is lovely today, let's go for a walk.").as_deref(), Some("en"));
        assert_eq!(dominant_language("今日はとても良い天気ですね。散歩に行きましょう。").as_deref(), Some("ja"));
    }

    #[test]
    fn counts_words_or_characters() {
        assert_eq!(word_count("The weather is lovely today, isn't it?"), (7, false));
        assert_eq!(word_count(""), (0, false));
        // 22 characters without the two "。".
        assert_eq!(word_count("今日はとても良い天気ですね。散歩に行きましょう。"), (22, true));
    }

    #[test]
    fn utf16_offsets_map_to_bytes() {
        let map = Utf16Map::new("a🙂é b");
        assert_eq!(map.byte_range(NSRange::new(0, 1)), Some(0..1));
        assert_eq!(map.byte_range(NSRange::new(1, 2)), Some(1..5));
        assert_eq!(map.byte_range(NSRange::new(3, 1)), Some(5..7));
        assert_eq!(map.byte_range(NSRange::new(2, 1)), None);
        assert_eq!(map.byte_range(NSRange::new(5, 1)), Some(8..9));
        assert_eq!(map.byte_range(NSRange::new(6, 1)), None);
    }
}
