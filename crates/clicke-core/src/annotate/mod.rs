//! Annotate (`clické/Pro/Annotate`): drawing on an image with arrows, lines, shapes, text,
//! highlights, numbered steps, spotlights, hidden areas, freehand strokes and magnifiers.
//!
//! The model is pure: the document and its editing, the geometry (hit testing, handles,
//! resizing, the Shift and Option constraints), styles and typography, the undo history, the
//! remembered settings (`"Pro.Annotate"`), the pixelation and blur of hidden areas, the editor's
//! gestures as a state machine fed with image points, and the viewport. Text is laid out by an
//! engine the app installs ([`text::install`]: Core Text on the Mac), so the editor model can
//! size text boxes without knowing about fonts.
//!
//! Everything serializes exactly like the Swift app did (same keys, same shapes).

pub mod censor;
pub mod color;
pub mod geometry;
pub mod highlighter;
pub mod history;
pub mod model;
mod model_pointer;
mod model_text;
pub mod object;
pub mod paths;
pub mod session_cache;
pub mod settings;
pub mod style;
pub mod text;
pub mod tool;
pub mod typography;
pub mod viewport;

#[cfg(test)]
mod document_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod typography_tests;

pub use color::AnnotationColor;
pub use geometry::{AnnotationHandle, Point, Rect};
pub use object::{AnnotationDocument, AnnotationId, AnnotationKind, AnnotationObject, AnnotationShape};
pub use style::AnnotationStyle;
pub use tool::AnnotationTool;
pub use typography::{AnnotationTypography, TextPreset};

/// A random number in `1...u64::MAX` (seeds of hidden areas).
pub fn random_seed() -> u64 {
    loop {
        let value = random_u64();
        if value != 0 {
            return value;
        }
    }
}

/// 64 random bits (not for cryptography): the standard library's per-process random keys,
/// mixed with a counter and the time.
pub(crate) fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    if let Ok(elapsed) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        hasher.write_u128(elapsed.as_nanos());
    }
    hasher.finish()
}

/// Reads a JSON number as Swift's `Double` decoding does (integers too).
pub(crate) fn json_f64(value: Option<&serde_json::Value>) -> Option<f64> { value?.as_f64() }

/// Reads a JSON string.
pub(crate) fn json_str(value: Option<&serde_json::Value>) -> Option<&str> { value?.as_str() }
