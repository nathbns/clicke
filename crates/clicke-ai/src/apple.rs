//! Apple Intelligence: the on-device model (FoundationModels), private and free. FoundationModels
//! has no Objective-C API: `swift/AppleIntelligence.swift`, compiled by `build.rs`, exposes it as
//! C functions. Without Xcode's SDK at build time, Apple Intelligence reports itself unavailable.
//!
//! It reads the capture's words, never the image. Its form is a `DynamicGenerationSchema`
//! described in JSON (`director::apple_schema`), so its decoding can't leave the choices.

use serde_json::Value;

use crate::{Ask, Engine, Failure, Model};

/// Why Apple Intelligence can't run (`AppleIntelligenceWriter.availability`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    DeviceNotEligible,
    NotEnabled,
    ModelNotReady,
    Other,
}

impl Unavailable {
    /// The reason, as Posts words it (an English source string of the Pro table).
    pub fn message(self) -> &'static str {
        match self {
            Unavailable::DeviceNotEligible => "This Mac doesn’t support Apple Intelligence.",
            Unavailable::NotEnabled => "Turn on Apple Intelligence in System Settings to write posts on this Mac.",
            Unavailable::ModelNotReady => "Apple Intelligence is getting ready. Try again in a few minutes.",
            Unavailable::Other => "Apple Intelligence isn’t available right now.",
        }
    }
}

#[cfg(apple_shim)]
mod shim {
    use std::ffi::{c_char, c_double, c_int};

    unsafe extern "C" {
        pub fn clicke_ai_apple_availability() -> c_int;
        pub fn clicke_ai_apple_check_schema(schema: *const c_char) -> c_int;
        pub fn clicke_ai_apple_respond(instructions: *const c_char, prompt: *const c_char, schema: *const c_char, temperature: c_double, out: *mut *mut c_char) -> c_int;
        pub fn clicke_ai_free(pointer: *mut c_char);
    }
}

/// Whether the on-device model can answer now.
pub fn availability() -> Result<(), Unavailable> {
    #[cfg(apple_shim)]
    {
        // SAFETY: a plain call without arguments; the shim only reads the model's availability.
        match unsafe { shim::clicke_ai_apple_availability() } {
            0 => Ok(()),
            1 => Err(Unavailable::DeviceNotEligible),
            2 => Err(Unavailable::NotEnabled),
            3 => Err(Unavailable::ModelNotReady),
            _ => Err(Unavailable::Other),
        }
    }
    #[cfg(not(apple_shim))]
    {
        Err(Unavailable::Other)
    }
}

/// Whether `schema` (Apple's form in JSON) makes a valid `GenerationSchema`. Nothing is
/// generated; `false` without the shim.
pub fn is_valid_schema(schema: &Value) -> bool {
    #[cfg(apple_shim)]
    {
        let Ok(json) = std::ffi::CString::new(schema.to_string()) else { return false };
        // SAFETY: a NUL-terminated string that outlives the call; the shim only reads it.
        unsafe { shim::clicke_ai_apple_check_schema(json.as_ptr()) == 0 }
    }
    #[cfg(not(apple_shim))]
    {
        let _ = schema;
        false
    }
}

/// The on-device model.
pub struct AppleIntelligence;

impl Model for AppleIntelligence {
    fn engine(&self) -> Engine { Engine::Apple }

    fn author(&self) -> String { "Apple Intelligence".to_owned() }

    fn sees_images(&self) -> bool { false }

    fn fill(&self, ask: &Ask) -> Result<Value, Failure> {
        availability().map_err(Failure::AppleUnavailable)?;
        respond(ask)
    }
}

#[cfg(apple_shim)]
fn respond(ask: &Ask) -> Result<Value, Failure> {
    use std::ffi::{CStr, CString, c_char};

    let text = |s: &str| CString::new(s.replace('\0', " ")).map_err(|_| Failure::AppleFailed);
    let (instructions, prompt, schema) = (text(&ask.instructions)?, text(&ask.prompt)?, text(&ask.schema.to_string())?);
    let mut out: *mut c_char = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings that outlive the call and a valid out pointer; the shim
    // blocks until the model answered and sets `out` only on success.
    let status = unsafe { shim::clicke_ai_apple_respond(instructions.as_ptr(), prompt.as_ptr(), schema.as_ptr(), ask.temperature.unwrap_or(0.4), &mut out) };
    let json = if out.is_null() {
        None
    } else {
        // SAFETY: the shim returned a NUL-terminated string it allocated; it's copied, then
        // freed by the shim's own `free`.
        let copied = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
        // SAFETY: `out` came from the shim's `strdup` and is freed once.
        unsafe { shim::clicke_ai_free(out) };
        Some(copied)
    };
    match status {
        0 => json.as_deref().and_then(clicke_core::templates::director::form_of).ok_or(Failure::AppleFailed),
        1 => Err(Failure::AppleTooMuchText),
        _ => Err(Failure::AppleFailed),
    }
}

#[cfg(not(apple_shim))]
fn respond(_: &Ask) -> Result<Value, Failure> {
    // Not ported yet: this build has no Swift shim (no Xcode SDK with FoundationModels).
    Err(Failure::AppleUnavailable(Unavailable::Other))
}
