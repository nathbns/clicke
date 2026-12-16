//! A capture kept by the history (`LibraryItem`, `LibraryItemKind`) and the files that list them
//! (`LibraryIndexFile`, `LibraryTextIndexFile`), in the Swift app's JSON so a history written by
//! one reads in the other.

use std::collections::BTreeMap;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value, json};

/// Seconds between 1970 and 2001-01-01, the epoch Swift's `JSONEncoder` writes dates from.
pub const REFERENCE_DATE: f64 = 978_307_200.0;

// MARK: - Identifier

/// An item's UUID. Written uppercase ("E621E1F8-C36C-495A-93FC-0C247A3E6E5F"), as Swift's
/// `uuidString`; read in either case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub u128);

impl ItemId {
    /// A new random (version 4) identifier.
    pub fn random() -> ItemId {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        // `RandomState` is seeded from the system's random source once per process; the counter
        // and the clock make every call differ.
        let state = std::collections::hash_map::RandomState::new();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let half = |salt: u64| {
            let mut h = state.build_hasher();
            h.write_u64(salt);
            h.write_u64(count);
            h.write_u128(nanos);
            h.finish()
        };
        let mut bits = (u128::from(half(0x9E37_79B9_7F4A_7C15)) << 64) | u128::from(half(0xC2B2_AE3D_27D4_EB4F));
        // Version 4, variant 10.
        bits = (bits & !(0xF << 76)) | (0x4 << 76);
        bits = (bits & !(0x3 << 62)) | (0x2 << 62);
        ItemId(bits)
    }

    /// The identifier in `text` ("8-4-4-4-12" hexadecimal digits), as `UUID(uuidString:)`.
    pub fn parse(text: &str) -> Option<ItemId> {
        let bytes = text.as_bytes();
        if bytes.len() != 36 {
            return None;
        }
        let mut value: u128 = 0;
        for (i, &b) in bytes.iter().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                if b != b'-' {
                    return None;
                }
                continue;
            }
            let digit = (b as char).to_digit(16)?;
            value = (value << 4) | u128::from(digit);
        }
        Some(ItemId(value))
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = format!("{:032X}", self.0);
        write!(f, "{}-{}-{}-{}-{}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
    }
}

// MARK: - Kind

/// What an item holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Screenshot,
    Recording,
    Gif,
}

impl ItemKind {
    pub const ALL: [ItemKind; 3] = [ItemKind::Screenshot, ItemKind::Recording, ItemKind::Gif];

    /// The raw value stored in the index.
    pub fn raw(self) -> &'static str {
        match self {
            ItemKind::Screenshot => "screenshot",
            ItemKind::Recording => "recording",
            ItemKind::Gif => "gif",
        }
    }

    pub fn from_raw(raw: &str) -> Option<ItemKind> { ItemKind::ALL.into_iter().find(|k| k.raw() == raw) }

    /// The extension of a file without one.
    pub fn fallback_extension(self) -> &'static str {
        match self {
            ItemKind::Screenshot => "png",
            ItemKind::Recording => "mp4",
            ItemKind::Gif => "gif",
        }
    }

    /// The kind of item a file is, from its extension; `None` for files the history doesn't hold
    /// (`LibraryMedia.kind(ofFileAt:)`).
    pub fn of_extension(extension: &str) -> Option<ItemKind> {
        match extension.to_ascii_lowercase().as_str() {
            "gif" => Some(ItemKind::Gif),
            "mp4" | "mov" | "m4v" | "qt" | "avi" | "mpg" | "mpeg" | "3gp" | "mkv" | "webm" => Some(ItemKind::Recording),
            "png" | "jpg" | "jpeg" | "heic" | "heif" | "tif" | "tiff" | "bmp" | "webp" | "jp2" | "ico" | "icns" | "psd" | "tga"
            | "pdf" | "avif" => Some(ItemKind::Screenshot),
            _ => None,
        }
    }
}

// MARK: - Item

/// A size in pixels or points, stored as `[width, height]` (Swift's `CGSize`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const ZERO: Size = Size { width: 0.0, height: 0.0 };

    pub fn new(width: f64, height: f64) -> Size { Size { width, height } }

    pub fn is_zero(self) -> bool { self.width == 0.0 && self.height == 0.0 }

    fn to_json(self) -> Value { json!([self.width, self.height]) }

    fn from_json(value: &Value) -> Option<Size> {
        match value.as_array()?.as_slice() {
            [w, h] => Some(Size::new(w.as_f64()?, h.as_f64()?)),
            _ => None,
        }
    }
}

/// A capture or recording kept by the history.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: ItemId,
    pub kind: ItemKind,
    /// Seconds since 1970.
    pub date: f64,
    /// The name used when the item is dragged or saved ("Clické 2026-10-26 at 10.12.03.png").
    pub file_name: String,
    /// Size of the image or video, in pixels.
    pub pixel_size: Size,
    /// Size in points (a Retina capture has 2 pixels per point).
    pub point_size: Size,
    /// Length of a recording or GIF, in seconds; `None` for screenshots.
    pub duration: Option<f64>,
    /// The app that was frontmost when it was captured, if known.
    pub source_app: Option<String>,
    /// Favorites are never removed by the automatic cleanup.
    pub is_favorite: bool,
    /// Size of the file, in bytes, when known.
    pub file_size: Option<i64>,
}

impl Item {
    /// A screenshot with only what every item has.
    pub fn new(id: ItemId, kind: ItemKind, date: f64, file_name: impl Into<String>) -> Item {
        Item {
            id,
            kind,
            date,
            file_name: file_name.into(),
            pixel_size: Size::ZERO,
            point_size: Size::ZERO,
            duration: None,
            source_app: None,
            is_favorite: false,
            file_size: None,
        }
    }

    /// The item as stored in the index (absent optionals are left out, as Swift does).
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("id".into(), Value::String(self.id.to_string()));
        object.insert("kind".into(), Value::String(self.kind.raw().into()));
        object.insert("date".into(), json!(self.date - REFERENCE_DATE));
        object.insert("fileName".into(), Value::String(self.file_name.clone()));
        object.insert("pixelSize".into(), self.pixel_size.to_json());
        object.insert("pointSize".into(), self.point_size.to_json());
        if let Some(duration) = self.duration {
            object.insert("duration".into(), json!(duration));
        }
        if let Some(app) = &self.source_app {
            object.insert("sourceApplicationBundleID".into(), Value::String(app.clone()));
        }
        object.insert("isFavorite".into(), Value::Bool(self.is_favorite));
        if let Some(size) = self.file_size {
            object.insert("fileSize".into(), json!(size));
        }
        Value::Object(object)
    }

    /// Tolerant: only the identity, kind, date and name are required; anything else that can't
    /// be read falls back to its default.
    pub fn from_json(value: &Value) -> Option<Item> {
        let object = value.as_object()?;
        let id = ItemId::parse(object.get("id")?.as_str()?)?;
        let kind = ItemKind::from_raw(object.get("kind")?.as_str()?)?;
        let date = object.get("date")?.as_f64()? + REFERENCE_DATE;
        let file_name = object.get("fileName")?.as_str()?.to_string();
        let size = |key: &str| object.get(key).and_then(Size::from_json).unwrap_or_default();
        Some(Item {
            id,
            kind,
            date,
            file_name,
            pixel_size: size("pixelSize"),
            point_size: size("pointSize"),
            duration: object.get("duration").and_then(Value::as_f64),
            source_app: object.get("sourceApplicationBundleID").and_then(Value::as_str).map(str::to_string),
            is_favorite: object.get("isFavorite").and_then(Value::as_bool).unwrap_or(false),
            file_size: object.get("fileSize").and_then(Value::as_i64),
        })
    }
}

/// A single path component made from an item's name: a name containing "/" or ".." can't write
/// outside its folder (`LibraryDiskStore.safeFileName`).
pub fn safe_file_name(file_name: &str, kind: ItemKind) -> String {
    let mut name = file_name.replace(['/', ':'], "-").trim().to_string();
    if name.starts_with('.') {
        name = format!("Capture{name}");
    }
    if name.is_empty() || path_extension(&name).is_empty() {
        let base = if name.is_empty() { "Capture".to_string() } else { name };
        name = format!("{base}.{}", kind.fallback_extension());
    }
    // File systems limit names to 255 bytes.
    if name.len() > 200 {
        let extension = path_extension(&name).to_string();
        name = format!("{}.{extension}", name.chars().take(150).collect::<String>());
    }
    name
}

/// What follows the last "." of a file name (`NSString.pathExtension`): "" without one, or for a
/// name that only starts with a dot.
pub fn path_extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(0) | None => "",
        Some(i) if i + 1 == name.len() => "",
        Some(i) => &name[i + 1..],
    }
}

// MARK: - Index File

/// The history's index as stored: `{"version": 1, "items": […]}`, newest first.
///
/// Reading is tolerant: an entry that can't be read (damaged, or written by a newer version) is
/// skipped without losing the others, and a file that isn't an index at all reads as `None` so
/// the caller can rebuild it from the files on disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IndexFile {
    pub items: Vec<Item>,
    /// Entries that couldn't be read (the index is written again without them).
    pub skipped: usize,
}

impl IndexFile {
    pub const VERSION: i64 = 1;

    pub fn new(items: Vec<Item>) -> IndexFile { IndexFile { items, skipped: 0 } }

    pub fn encode(items: &[Item]) -> Vec<u8> {
        let value = json!({ "version": IndexFile::VERSION, "items": items.iter().map(Item::to_json).collect::<Vec<_>>() });
        serde_json::to_vec(&value).unwrap_or_default()
    }

    /// The index in `bytes`, or `None` if it isn't one.
    pub fn decode(bytes: &[u8]) -> Option<IndexFile> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        // A missing list means the file isn't an index.
        let entries = value.as_object()?.get("items")?.as_array()?;
        let items: Vec<Item> = entries.iter().filter_map(Item::from_json).collect();
        Some(IndexFile { skipped: entries.len() - items.len(), items })
    }
}

// MARK: - Text Index File

/// The text recognized in screenshots, for search only: `{"version": 1, "recognizer": 1,
/// "texts": {"<item id>": "…"}}`. Never logged, never leaves the Mac.
///
/// An item with an entry was read (its text may be empty). Texts read by an older recognizer
/// version are dropped, so the screenshots are read again.
pub struct TextIndexFile;

impl TextIndexFile {
    pub const VERSION: i64 = 1;
    /// Bump when recognition improves enough to read every screenshot again.
    pub const RECOGNIZER: i64 = 1;

    pub fn encode(texts: &BTreeMap<ItemId, String>) -> Vec<u8> {
        let stored: Map<String, Value> = texts.iter().map(|(id, text)| (id.to_string(), Value::String(text.clone()))).collect();
        let value = json!({ "version": TextIndexFile::VERSION, "recognizer": TextIndexFile::RECOGNIZER, "texts": stored });
        serde_json::to_vec(&value).unwrap_or_default()
    }

    /// The texts in `bytes`; empty if they can't be read or come from another recognizer.
    pub fn decode(bytes: &[u8]) -> BTreeMap<ItemId, String> {
        let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(bytes) else { return BTreeMap::new() };
        if object.get("recognizer").and_then(Value::as_i64) != Some(TextIndexFile::RECOGNIZER) {
            return BTreeMap::new();
        }
        let Some(Value::Object(texts)) = object.get("texts") else { return BTreeMap::new() };
        texts.iter().filter_map(|(key, value)| Some((ItemId::parse(key)?, value.as_str()?.to_string()))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 800 000 000 s after 2001-01-01.
    const DATE: f64 = REFERENCE_DATE + 800_000_000.0;

    pub(crate) fn item(kind: ItemKind, date: f64) -> Item {
        let mut item = Item::new(ItemId::random(), kind, date, format!("Capture.{}", kind.fallback_extension()));
        item.pixel_size = Size::new(2880.0, 1800.0);
        item.point_size = Size::new(1440.0, 900.0);
        if kind != ItemKind::Screenshot {
            item.duration = Some(12.5);
        }
        item
    }

    #[test]
    fn identifiers_round_trip_uppercase() {
        let id = ItemId::parse("e621e1f8-c36c-495a-93fc-0c247a3e6e5f").unwrap();
        assert_eq!(id.to_string(), "E621E1F8-C36C-495A-93FC-0C247A3E6E5F");
        assert_eq!(ItemId::parse(&id.to_string()), Some(id));
        assert_eq!(ItemId::parse("not a uuid"), None);
        assert_eq!(ItemId::parse("E621E1F8C36C-495A-93FC-0C247A3E6E5F0"), None);
        let a = ItemId::random();
        assert_ne!(a, ItemId::random());
        assert_eq!(&a.to_string()[14..15], "4");
    }

    #[test]
    fn index_round_trip_keeps_every_field() {
        let mut screenshot = item(ItemKind::Screenshot, DATE);
        screenshot.is_favorite = true;
        screenshot.source_app = Some("com.apple.Safari".into());
        screenshot.file_size = Some(12_345);
        let recording = item(ItemKind::Recording, DATE - 60.0);
        let gif = item(ItemKind::Gif, DATE - 120.0);
        let items = vec![screenshot, recording, gif];
        let decoded = IndexFile::decode(&IndexFile::encode(&items)).unwrap();
        assert_eq!(decoded.items, items);
        assert_eq!(decoded.skipped, 0);
    }

    #[test]
    fn dates_are_written_from_2001_like_swift() {
        let value = item(ItemKind::Screenshot, DATE).to_json();
        assert_eq!(value["date"].as_f64(), Some(800_000_000.0));
        assert_eq!(value["pixelSize"], json!([2880.0, 1800.0]));
        assert!(value.get("duration").is_none());
        assert!(value.get("sourceApplicationBundleID").is_none());
    }

    #[test]
    fn unreadable_entries_are_skipped_not_fatal() {
        let good = item(ItemKind::Screenshot, DATE);
        let json = format!(
            r#"{{"version": 1, "items": [
                {},
                {{"id": "not a uuid", "kind": "screenshot"}},
                {{"id": "{}", "kind": "hologram", "date": 0, "fileName": "x.png"}},
                42
            ]}}"#,
            good.to_json(),
            ItemId::random()
        );
        let decoded = IndexFile::decode(json.as_bytes()).unwrap();
        assert_eq!(decoded.items, vec![good]);
        assert_eq!(decoded.skipped, 3);
    }

    #[test]
    fn optional_fields_fall_back_to_defaults() {
        let id = ItemId::random();
        let json = format!(
            r#"{{"version": 7, "future": true, "items": [
                {{"id": "{id}", "kind": "gif", "date": 10, "fileName": "a.gif",
                 "pixelSize": "wrong", "isFavorite": "yes", "somethingNew": [1, 2]}}
            ]}}"#
        );
        let decoded = IndexFile::decode(json.as_bytes()).unwrap();
        let item = &decoded.items[0];
        assert_eq!(item.id, id);
        assert_eq!(item.kind, ItemKind::Gif);
        assert_eq!(item.date, REFERENCE_DATE + 10.0);
        assert_eq!(item.pixel_size, Size::ZERO);
        assert!(!item.is_favorite);
        assert_eq!(item.source_app, None);
    }

    #[test]
    fn something_else_is_not_an_index() {
        assert_eq!(IndexFile::decode(b"garbage{"), None);
        assert_eq!(IndexFile::decode(br#"{"version": 1}"#), None);
        assert_eq!(IndexFile::decode(b""), None);
    }

    #[test]
    fn text_index_round_trip() {
        let texts = BTreeMap::from([(ItemId::random(), "Invoice 2026-104\nTotal: 42 €".to_string()), (ItemId::random(), String::new())]);
        assert_eq!(TextIndexFile::decode(&TextIndexFile::encode(&texts)), texts);
    }

    #[test]
    fn texts_of_another_recognizer_are_read_again() {
        let json = format!(r#"{{"version": 1, "recognizer": {}, "texts": {{"{}": "old"}}}}"#, TextIndexFile::RECOGNIZER + 1, ItemId::random());
        assert!(TextIndexFile::decode(json.as_bytes()).is_empty());
        assert!(TextIndexFile::decode(b"[]").is_empty());
        assert!(TextIndexFile::decode(br#"{"texts": {}}"#).is_empty());
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        let escaping = safe_file_name("../../etc/passwd", ItemKind::Screenshot);
        assert!(!escaping.contains('/'));
        assert!(!escaping.starts_with('.'));
        assert_eq!(safe_file_name(".hidden.png", ItemKind::Screenshot), "Capture.hidden.png");
        assert_eq!(safe_file_name("Notes", ItemKind::Screenshot), "Notes.png");
        assert_eq!(safe_file_name("", ItemKind::Recording), "Capture.mp4");
        assert_eq!(safe_file_name("Clické 2026-10-26 at 10.12.03.png", ItemKind::Screenshot), "Clické 2026-10-26 at 10.12.03.png");
        assert!(safe_file_name(&format!("{}.gif", "a".repeat(300)), ItemKind::Gif).len() < 255);
        assert_eq!(safe_file_name("12:30 shot.png", ItemKind::Screenshot), "12-30 shot.png");
    }

    #[test]
    fn kinds_of_files() {
        assert_eq!(ItemKind::of_extension("PNG"), Some(ItemKind::Screenshot));
        assert_eq!(ItemKind::of_extension("gif"), Some(ItemKind::Gif));
        assert_eq!(ItemKind::of_extension("mov"), Some(ItemKind::Recording));
        assert_eq!(ItemKind::of_extension("txt"), None);
    }
}
