//! Redaction: what the Redact mode and the privacy check hide.
//!
//! - [`patterns`]: the free patterns (emails, cards, keys…), `SensitiveTextPatterns.swift`;
//! - [`geometry`]: where characters of recognized text sit, `RecognizedTextGeometry.swift`;
//! - [`detector`]: matches in recognized text, private key blocks, merging and padding,
//!   `SensitiveTextDetector.swift`;
//! - [`scan`]: several detectors on one image with one recognition, `SensitiveContent.swift`;
//! - [`kind`]: kinds and proposals, with their names (`RedactionKind+Presentation.swift`);
//! - [`region`]: the areas Redact hides and their style, `RedactionRegion.swift`;
//! - [`effects`]: pixelate, blur and solid fills baked into pixels, `ImageRedactor.swift`;
//! - [`model`]: Redact's state and editing, `RedactionEditorModel.swift`;
//! - [`viewport`]: the canvas's zoom and scroll, `RedactionViewport.swift`.
//!
//! Offsets into recognized text count `char`s where Swift counted `Character`s (see [`chars`]);
//! ranges are byte ranges of the string they index. Recognized text is never logged.

pub mod chars;
pub mod detector;
pub mod effects;
pub mod geometry;
pub mod kind;
pub(crate) mod lookaround;
pub mod model;
pub mod patterns;
pub mod region;
pub mod scan;
mod validators;
pub mod viewport;

#[cfg(test)]
pub(crate) mod test_support;

pub use detector::{KeyLine, Recognition, SensitiveTextDetector, SensitiveTextMatch, Tiling};
pub use geometry::{Alignment, RecognizedTextGeometry, WordSpan};
pub use kind::{RedactionKind, RedactionProposal, SensitiveTextKind};
pub use patterns::{PatternMatch, SensitiveTextPatterns};
pub use region::{RedactionFill, RedactionRegion, RedactionStyle, RedactionToolSettings};
pub use scan::{
    CoreSensitiveTextDetector, DetectionError, SensitiveContentDetecting, SensitiveContentScan, SensitiveContentScanOptions,
    SensitiveContentScanner,
};
