//! Claude, with the user's own key (`TemplateDirector.claude` in Swift): the Anthropic Messages
//! API, the form as a tool Claude must call. It sees the capture (sent to Anthropic).
//!
//! The key is the one Posts' settings keep in the login keychain (`PostStore`): service
//! "<preferences domain>.posts", account "anthropic". Never logged.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::ollama::base64;
use crate::{Ask, Engine, Failure, Model, Transport, object, post};

pub const BASE_URL: &str = "https://api.anthropic.com";
/// `ClaudeWriter.apiVersion`.
pub const API_VERSION: &str = "2023-06-01";
/// The model the director asks (`ClaudeModel.haiku`).
pub const MODEL: &str = "claude-haiku-5-5";
/// The keychain account of the Anthropic key (`PostStore.Key.anthropic`).
pub const KEY_ACCOUNT: &str = "anthropic";

/// The keychain service of the Posts keys for preferences `domain` (`nat.clicke-.posts` in the
/// app, as the Swift app).
pub fn key_service(domain: &str) -> String { format!("{domain}.posts") }

/// The user's Anthropic key, trimmed, if there's one (never shows the keychain's prompt).
pub fn stored_key(domain: &str) -> Option<String> {
    let data = clicke_mac::keychain::read(&key_service(domain), KEY_ACCOUNT).ok()??;
    let key = String::from_utf8(data).ok()?.trim().to_owned();
    (!key.is_empty()).then_some(key)
}

/// Claude, asked with `key` through `transport`.
pub struct Claude {
    pub key: String,
    pub model: String,
    pub transport: Arc<dyn Transport>,
}

impl Model for Claude {
    fn engine(&self) -> Engine { Engine::Claude }

    fn author(&self) -> String { "Claude".to_owned() }

    fn sees_images(&self) -> bool { true }

    fn fill(&self, ask: &Ask) -> Result<Value, Failure> {
        let mut content = Vec::new();
        if let Some(jpeg) = &ask.image {
            content.push(json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": base64(jpeg) } }));
        }
        content.push(json!({ "type": "text", "text": ask.prompt }));
        let mut body = json!({
            "model": self.model,
            "max_tokens": 1200,
            "system": ask.instructions,
            "tools": [{ "name": "present", "description": "Presents the screenshot: the templates and their words.", "input_schema": ask.schema }],
            "tool_choice": { "type": "tool", "name": "present" },
            "messages": [{ "role": "user", "content": content }],
        });
        if let Some(temperature) = ask.temperature {
            body["temperature"] = json!(temperature);
        }
        let headers = vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("x-api-key".to_owned(), self.key.clone()),
            ("anthropic-version".to_owned(), API_VERSION.to_owned()),
        ];
        let request = post(&format!("{BASE_URL}/v1/messages"), headers, &body, Duration::from_secs(60));
        let response = self.transport.send(&request).map_err(|_| Failure::ClaudeUnreachable)?;
        if !(200..300).contains(&response.status) {
            return Err(if matches!(response.status, 401 | 403) { Failure::ClaudeRefusedKey } else { Failure::ClaudeFailed });
        }
        object(&response).as_ref().and_then(clicke_core::templates::director::claude_form).ok_or(Failure::ClaudeFailed)
    }
}
