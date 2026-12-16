//! Clické's language models, for the templates' art director (`TemplateDirector.swift`): Apple
//! Intelligence on this Mac (FoundationModels, through the Swift shim `build.rs` compiles), a
//! model of Ollama on this Mac, or Claude with the user's own key. Each fills a form: the
//! director's prompt and schema are built in `clicke_core::templates::director`, the answer is
//! checked there too.
//!
//! Everything here blocks (a request can take minutes): call it from a worker thread. Requests
//! go through a [`Transport`], the system's in the app ([`SystemTransport`]) and a fixture in
//! tests, which never reach the network. Keys, prompts and answers are never logged.

pub mod apple;
pub mod claude;
pub mod director;
pub mod ollama;

#[cfg(test)]
mod tests;

use clicke_core::image::Bitmap;
use clicke_core::style::ExportFormat;
use serde_json::Value;

pub use clicke_mac::http::{Request, Response, TransportError};

/// Who comes up with ideas (the `TemplatesDirector` preference holds its raw value).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Engine {
    Apple,
    Ollama,
    Claude,
}

impl Engine {
    pub const ALL: [Engine; 3] = [Engine::Apple, Engine::Ollama, Engine::Claude];

    /// The Swift raw value.
    pub fn raw(self) -> &'static str {
        match self {
            Engine::Apple => "apple",
            Engine::Ollama => "ollama",
            Engine::Claude => "claude",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Engine> { Engine::ALL.into_iter().find(|e| e.raw() == raw) }
}

/// Why a model gave no plan. Its message is the English text the Swift app shows (a key of the
/// Pro table, `tr_pro`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Apple Intelligence can't run here; the reason, as `AppleIntelligenceWriter` words it.
    AppleUnavailable(apple::Unavailable),
    /// The capture's words don't fit in the on-device model's context.
    AppleTooMuchText,
    AppleFailed,
    OllamaNotRunning,
    OllamaFailed,
    /// No Claude key in the keychain.
    ClaudeNoKey,
    /// No connection to Anthropic.
    ClaudeUnreachable,
    /// Anthropic refused the key (401, 403).
    ClaudeRefusedKey,
    ClaudeFailed,
}

impl Failure {
    /// The message, an English source string of the Pro table.
    pub fn message(&self) -> &'static str {
        match self {
            Failure::AppleUnavailable(reason) => reason.message(),
            Failure::AppleTooMuchText => "There’s too much text on this image for Apple Intelligence.",
            Failure::AppleFailed => "Apple Intelligence couldn’t come up with ideas. Try again.",
            Failure::OllamaNotRunning => "Ollama isn’t running. Open Ollama, then try again.",
            Failure::OllamaFailed => "Ollama couldn’t come up with ideas. Try again.",
            Failure::ClaudeNoKey => "Add your Claude key in Settings to get its ideas.",
            Failure::ClaudeUnreachable => "Couldn’t reach Claude. Check your connection.",
            Failure::ClaudeRefusedKey => "Claude refused the API key. Check it in Settings.",
            Failure::ClaudeFailed => "Claude couldn’t come up with ideas. Try again.",
        }
    }
}

/// Sends an HTTP request and waits for its answer.
pub trait Transport: Send + Sync {
    fn send(&self, request: &Request) -> Result<Response, TransportError>;
}

/// The system's HTTP (`URLSession`, ephemeral: no cookies, no cache).
pub struct SystemTransport;

impl Transport for SystemTransport {
    fn send(&self, request: &Request) -> Result<Response, TransportError> { clicke_mac::http::send(request) }
}

/// What a model is asked: instructions, a prompt, the form to fill (in the shape its engine
/// reads: a JSON schema, or Apple's form, see `director::apple_schema`), maybe the capture.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub instructions: String,
    pub prompt: String,
    pub schema: Value,
    /// The capture as JPEG, for a model that sees images.
    pub image: Option<Vec<u8>>,
    /// `None`: the service's own.
    pub temperature: Option<f64>,
}

/// A model that fills forms.
pub trait Model: Send + Sync {
    fn engine(&self) -> Engine;
    /// Who wrote the plan: "Apple Intelligence", "Ollama (gemma4:e4b)", "Claude".
    fn author(&self) -> String;
    fn sees_images(&self) -> bool;
    /// The form, filled: a JSON object (checked by the caller).
    fn fill(&self, ask: &Ask) -> Result<Value, Failure>;
}

/// `image` as a JPEG at most `max_pixel_size` pixels on its longer side (quality 0.8), for a
/// model that sees it.
pub fn jpeg(image: &Bitmap, max_pixel_size: u32) -> Option<Vec<u8>> {
    let small;
    let source = if image.width.max(image.height) > max_pixel_size {
        small = clicke_core::raster::downsample(image, max_pixel_size)?;
        &small
    } else {
        image
    };
    clicke_mac::imageio::encode(source, ExportFormat::Jpeg, 0.8).ok()
}

/// The JSON object a request answered, or `None`.
fn object(response: &Response) -> Option<Value> { serde_json::from_slice::<Value>(&response.body).ok().filter(Value::is_object) }

/// A JSON POST request.
fn post(url: &str, headers: Vec<(String, String)>, body: &Value, timeout: std::time::Duration) -> Request {
    Request { method: "POST".to_owned(), url: url.to_owned(), headers, body: Some(serde_json::to_vec(body).unwrap_or_default()), timeout }
}
