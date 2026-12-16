//! The capture history's model (`Pro/Library`, `Pro/Studio/CaptureLibrary.swift`): items and the
//! index files that list them, settings and retention, search, the History window's layout and
//! the library in memory. Pure: the files are read and written by
//! `clicke_mac::library_store`, the window is drawn by the app.
//!
//! The JSON is the Swift app's (`Index.json`, `TextIndex.json`, the `"Pro.Library"`
//! preference), so a history written by one is read by the other.

pub mod cache;
pub mod item;
pub mod layout;
pub mod model;
pub mod search;
pub mod settings;
pub mod time;

pub use item::{IndexFile, Item, ItemId, ItemKind, Size, TextIndexFile, safe_file_name};
pub use model::Library;
pub use settings::{Retention, Settings};
