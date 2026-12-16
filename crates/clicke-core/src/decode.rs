//! Tolerant decoding, as the Swift app's `init(from:)`: a missing or unreadable key falls back
//! to its default, so adding or changing a setting never wipes the user's other preferences.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// The object's `key` decoded as `T`, or `default` when it's missing or doesn't decode.
pub fn field<T: DeserializeOwned>(object: &Map<String, Value>, key: &str, default: T) -> T {
    object.get(key).and_then(|v| T::deserialize(v).ok()).unwrap_or(default)
}

/// Like [`field`], for an optional value where an explicit `null` means `None` (e.g. a disabled
/// shortcut) and a missing key means `default`.
pub fn nullable<T: DeserializeOwned>(object: &Map<String, Value>, key: &str, default: Option<T>) -> Option<T> {
    match object.get(key) {
        None => default,
        Some(Value::Null) => None,
        Some(v) => T::deserialize(v).ok().or(default),
    }
}

/// The JSON object in `bytes`, or an empty one.
pub fn object(bytes: &[u8]) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(bytes) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}
