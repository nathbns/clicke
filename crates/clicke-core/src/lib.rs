//! Clické's model, free of any platform or UI code: what the app stores, computes and tests.
//!
//! Everything here serializes exactly like the Swift app did (same keys, same shapes), so the
//! preferences of Clické 3 are read as they are by the Rust app (same bundle identifier, same
//! `UserDefaults` domain).

#![forbid(unsafe_code)]

pub mod cancel;
pub mod annotate;
pub mod capture;
pub mod capture_settings;
pub mod codes;
pub mod color;
pub mod decode;
pub mod document;
pub mod hotkey;
pub mod image;
pub mod island;
pub mod library;
pub mod pin;
pub mod privacy;
pub mod raster;
pub mod redact;
pub mod reserved_shortcuts;
pub mod scrolling;
pub mod selection;
pub mod settings;
pub mod style;
pub mod text;
pub mod templates;
pub mod tool_settings;
pub mod tools;
pub mod update;
pub mod wallpaper;
