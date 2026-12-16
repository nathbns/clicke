//! Ollama on this Mac (local, free): its models that write text, and a form filled by one
//! (`TemplateDirector.ollama…` in Swift). Its answer follows the form's JSON schema (`format`).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::{Ask, Engine, Failure, Model, Request, Transport, object, post};

/// Where Ollama listens.
pub const URL: &str = "http://localhost:11434";

/// The families that did best, best first: gemma4 sees the image and judges well; qwen2.5 is
/// the fastest; qwen3.5 right but slow.
const RANKING: [&str; 6] = ["gemma4", "gemma3", "qwen2.5", "qwen3.6", "qwen3.5", "qwen3"];

/// A model installed in Ollama.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OllamaModel {
    pub name: String,
    pub sees_images: bool,
    pub thinks: bool,
}

/// The models Ollama has that write text, the ones that did best first; none when it isn't
/// running (it answers at once when it runs, 2 s at most when it doesn't).
pub fn models(transport: &dyn Transport) -> Vec<OllamaModel> {
    let tags = Request { method: "GET".to_owned(), url: format!("{URL}/api/tags"), headers: Vec::new(), body: None, timeout: Duration::from_secs(2) };
    let Ok(list) = send(transport, &tags) else { return Vec::new() };
    let names: Vec<String> = list.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.get("name")?.as_str().map(str::to_owned)).collect();
    let mut models = Vec::new();
    for name in names {
        let show = post(&format!("{URL}/api/show"), json_headers(), &json!({ "model": name }), Duration::from_secs(5));
        let details = send(transport, &show).ok();
        let capabilities: Vec<&str> = details.as_ref().and_then(|d| d.get("capabilities")?.as_array()).into_iter().flatten().filter_map(Value::as_str).collect();
        if !capabilities.contains(&"completion") {
            continue;
        }
        models.push(OllamaModel { sees_images: capabilities.contains(&"vision"), thinks: capabilities.contains(&"thinking"), name });
    }
    let rank = |model: &OllamaModel| {
        let family = model.name.split(':').next().unwrap_or(&model.name);
        RANKING.iter().position(|r| *r == family).unwrap_or(RANKING.len())
    };
    models.sort_by(|a, b| (rank(a), &a.name).cmp(&(rank(b), &b.name)));
    models
}

/// A model of Ollama, asked through `transport`.
pub struct Ollama {
    pub model: OllamaModel,
    pub transport: Arc<dyn Transport>,
}

impl Model for Ollama {
    fn engine(&self) -> Engine { Engine::Ollama }

    fn author(&self) -> String { format!("Ollama ({})", self.model.name) }

    fn sees_images(&self) -> bool { self.model.sees_images }

    fn fill(&self, ask: &Ask) -> Result<Value, Failure> {
        let mut user = json!({ "role": "user", "content": ask.prompt });
        if self.model.sees_images
            && let Some(jpeg) = &ask.image
        {
            user["images"] = json!([base64(jpeg)]);
        }
        let mut body = json!({
            "model": self.model.name,
            "stream": false,
            "format": ask.schema,
            "options": { "temperature": ask.temperature.unwrap_or(0.4), "num_ctx": 8192 },
            "keep_alive": "10m",
            "messages": [{ "role": "system", "content": ask.instructions }, user],
        });
        if self.model.thinks {
            // Much slower when it thinks, for no better plan.
            body["think"] = json!(false);
        }
        let answer = send(self.transport.as_ref(), &post(&format!("{URL}/api/chat"), json_headers(), &body, Duration::from_secs(180)))?;
        let content = answer.get("message").and_then(|m| m.get("content")).and_then(Value::as_str).unwrap_or("");
        clicke_core::templates::director::form_of(content).ok_or(Failure::OllamaFailed)
    }
}

fn json_headers() -> Vec<(String, String)> { vec![("Content-Type".to_owned(), "application/json".to_owned())] }

/// Sends to Ollama: no answer means it isn't running; anything but a 2xx, that it failed.
fn send(transport: &dyn Transport, request: &Request) -> Result<Value, Failure> {
    let response = transport.send(request).map_err(|_| Failure::OllamaNotRunning)?;
    if !(200..300).contains(&response.status) {
        return Err(Failure::OllamaFailed);
    }
    Ok(object(&response).unwrap_or_else(|| json!({})))
}

/// Standard base64 with padding (what Ollama's `images` and Claude's image source take).
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
