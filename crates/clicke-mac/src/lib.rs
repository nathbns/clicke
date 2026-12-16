//! macOS services for Clické, through `objc2`. Every function here is blocking and safe to call
//! from any thread unless its doc says "main thread"; the app runs slow ones off the UI thread.

pub mod annotation_text;
pub mod capture;
pub mod data_detector;
pub mod dates;
pub mod displays;
pub mod events;
pub mod handoff;
pub mod http;
pub mod imageio;
pub mod import;
pub mod keychain;
pub mod library_store;
pub mod natural_language;
pub mod notch;
pub mod pasteboard;
pub mod permission;
pub mod prefs;
pub mod privacy_scan;
pub mod scroll;
pub mod share;
pub mod sound;
pub mod spaces;
pub mod system;
pub mod text_image;
pub mod text_metrics;
pub mod text_pasteboard;
pub mod vision;
pub mod wallpaper;
pub mod windows;
pub mod workspace;
