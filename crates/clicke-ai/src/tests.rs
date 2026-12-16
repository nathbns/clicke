//! The models' requests and answers, against fixtures: nothing here reaches the network, the
//! user's Ollama, the keychain or the on-device model.

use std::sync::{Arc, Mutex};

use clicke_core::image::Bitmap;
use clicke_core::templates::Template;
use clicke_core::templates::director::{Mood, apple_schema, pointable};
use clicke_core::templates::rect::Rect;
use clicke_core::templates::sheet::{CaptureElement, CaptureSheet, Kind, Role};
use serde_json::{Value, json};

use super::claude::Claude;
use super::ollama::{self, Ollama, OllamaModel};
use super::*;

/// Answers each request from a list of (URL suffix, status, body), and keeps what was sent.
struct Fixture {
    answers: Vec<(&'static str, Result<(i64, Value), ()>)>,
    sent: Mutex<Vec<Request>>,
}

impl Fixture {
    fn new(answers: Vec<(&'static str, Result<(i64, Value), ()>)>) -> Arc<Fixture> { Arc::new(Fixture { answers, sent: Mutex::new(Vec::new()) }) }

    fn sent(&self) -> Vec<Request> { self.sent.lock().unwrap().clone() }

    fn body(&self, index: usize) -> Value { serde_json::from_slice(self.sent()[index].body.as_deref().unwrap()).unwrap() }
}

impl Transport for Fixture {
    fn send(&self, request: &Request) -> Result<Response, TransportError> {
        self.sent.lock().unwrap().push(request.clone());
        let body = request.body.as_deref().and_then(|b| serde_json::from_slice::<Value>(b).ok());
        let model = body.as_ref().and_then(|b| b.get("model")).and_then(Value::as_str).unwrap_or("");
        let answer = self
            .answers
            .iter()
            .find(|(key, _)| match key.split_once('#') {
                Some((path, name)) => request.url.ends_with(path) && model == name,
                None => request.url.ends_with(key),
            })
            .map(|(_, a)| a.clone());
        match answer {
            Some(Ok((status, body))) => Ok(Response { status, body: serde_json::to_vec(&body).unwrap() }),
            _ => Err(TransportError("Could not connect to the server.".into())),
        }
    }
}

fn no_names(_: &str) -> bool { false }

fn sheet() -> CaptureSheet {
    let e = |role, text: Option<&str>, r: [f64; 4]| CaptureElement::new(role, text, Rect::from_array(r));
    CaptureSheet::new(
        Kind::Settings,
        vec![
            e(Role::Title, Some("Account"), [0.3, 0.1, 0.15, 0.05]),
            e(Role::FieldValue, Some("jane@acme.com"), [0.4, 0.4, 0.3, 0.03]),
            e(Role::PrimaryButton, Some("Upgrade Plan"), [0.8, 0.2, 0.12, 0.04]),
            e(Role::Visual, None, [0.3, 0.6, 0.6, 0.3]),
        ],
        vec![Rect::new(0.4, 0.4, 0.3, 0.03)],
    )
}

fn capture() -> Bitmap { Bitmap::new(2400, 1200, 2.0, vec![200u8; 2400 * 1200 * 4]).unwrap() }

fn form() -> Value {
    json!({
        "templates": ["hero", "focus", "nope"],
        "headline": "Upgrade in one click",
        "subtitle": "Plans change from the account page.",
        "steps": [{ "element": 2, "text": "Click Upgrade Plan" }],
        "notes": [{ "element": 3, "text": "Look here" }, { "element": 1, "text": "jane@acme.com" }],
        "featured": [2, 3],
        "mood": "dark",
    })
}

/// Ollama lists the models that write, the ones that did best first; none when it isn't running.
#[test]
fn ollamas_models_are_ranked() {
    let fixture = Fixture::new(vec![
        ("/api/tags", Ok((200, json!({ "models": [{ "name": "llama3:8b" }, { "name": "qwen2.5:7b" }, { "name": "embed:1" }, { "name": "gemma4:e4b" }] })))),
        ("/api/show#llama3:8b", Ok((200, json!({ "capabilities": ["completion"] })))),
        ("/api/show#qwen2.5:7b", Ok((200, json!({ "capabilities": ["completion", "tools"] })))),
        ("/api/show#embed:1", Ok((200, json!({ "capabilities": ["embedding"] })))),
        ("/api/show#gemma4:e4b", Ok((200, json!({ "capabilities": ["completion", "vision", "thinking"] })))),
    ]);
    let models = ollama::models(fixture.as_ref());
    assert_eq!(models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["gemma4:e4b", "qwen2.5:7b", "llama3:8b"]);
    assert!(models[0].sees_images && models[0].thinks && !models[1].sees_images);
    let sent = fixture.sent();
    assert_eq!(sent[0].method, "GET");
    assert_eq!(sent[0].url, "http://localhost:11434/api/tags");
    assert_eq!(sent[0].timeout.as_secs(), 2);
    assert_eq!(fixture.body(1), json!({ "model": "llama3:8b" }));

    assert!(ollama::models(Fixture::new(Vec::new()).as_ref()).is_empty());
}

/// Ollama sees the capture when its model can, gets the plan's schema, and doesn't think.
#[test]
fn ollama_fills_the_plan() {
    let content = serde_json::to_string(&form()).unwrap();
    let fixture = Fixture::new(vec![("/api/chat", Ok((200, json!({ "message": { "role": "assistant", "content": content } }))))]);
    let model = Ollama { model: OllamaModel { name: "gemma4:e4b".into(), sees_images: true, thinks: true }, transport: fixture.clone() };
    let plan = director::direct(&model, &sheet(), Some(&capture()), &[Template::Studio], None, "English", &no_names).unwrap();
    assert_eq!(plan.templates, [Template::Hero, Template::Focus]);
    assert_eq!(plan.headline.as_deref(), Some("Upgrade in one click"));
    assert_eq!(plan.mood, Some(Mood::Dark));
    assert_eq!(plan.notes.len(), 1, "the email is left out");
    assert_eq!(plan.avoided, [Template::Studio]);
    assert_eq!(plan.author, "Ollama (gemma4:e4b)");

    let body = fixture.body(0);
    assert_eq!(body["model"], "gemma4:e4b");
    assert_eq!(body["stream"], false);
    assert_eq!(body["think"], false);
    assert_eq!(body["options"]["temperature"], 0.9);
    assert_eq!(body["options"]["num_ctx"], 8192);
    assert_eq!(body["keep_alive"], "10m");
    assert_eq!(body["format"]["properties"]["featured"]["items"]["enum"], json!([0, 2, 3]));
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(body["messages"][0]["content"].as_str().unwrap().contains("You see it"));
    let prompt = body["messages"][1]["content"].as_str().unwrap();
    assert!(prompt.starts_with("Screenshot: settings, light."), "{prompt}");
    assert!(prompt.contains("don't start with studio"), "{prompt}");
    let image = body["messages"][1]["images"][0].as_str().unwrap();
    assert!(image.starts_with("/9j/"), "a base64 JPEG");
}

/// A model that doesn't see images gets none; an unreadable answer or no server fail plainly.
#[test]
fn ollamas_failures() {
    let fixture = Fixture::new(vec![("/api/chat", Ok((200, json!({ "message": { "content": "Sure! Here is a plan." } }))))]);
    let model = Ollama { model: OllamaModel { name: "qwen2.5:7b".into(), sees_images: false, thinks: false }, transport: fixture.clone() };
    assert_eq!(director::direct(&model, &sheet(), Some(&capture()), &[], None, "English", &no_names), Err(Failure::OllamaFailed));
    let body = fixture.body(0);
    assert!(body["messages"][1].get("images").is_none());
    assert!(body.get("think").is_none());
    assert_eq!(body["options"]["temperature"], 0.4);

    let down = Ollama { model: model.model.clone(), transport: Fixture::new(Vec::new()) };
    assert_eq!(director::direct(&down, &sheet(), None, &[], None, "English", &no_names), Err(Failure::OllamaNotRunning));
    let refused = Ollama { model: model.model.clone(), transport: Fixture::new(vec![("/api/chat", Ok((500, json!({ "error": "model not found" }))))]) };
    assert_eq!(director::direct(&refused, &sheet(), None, &[], None, "English", &no_names), Err(Failure::OllamaFailed));
}

/// Claude gets the capture and the plan as a tool it must call, with the user's key.
#[test]
fn claude_fills_the_plan() {
    let answer = json!({
        "content": [{ "type": "text", "text": "Here." }, { "type": "tool_use", "name": "present", "input": form() }],
        "usage": { "input_tokens": 1000, "output_tokens": 120 },
    });
    let fixture = Fixture::new(vec![("/v1/messages", Ok((200, answer)))]);
    let model = Claude { key: "sk-ant-test".into(), model: claude::MODEL.into(), transport: fixture.clone() };
    let plan = director::direct(&model, &sheet(), Some(&capture()), &[Template::Hero], None, "French", &no_names).unwrap();
    assert_eq!(plan.templates, [Template::Hero, Template::Focus]);
    assert!(plan.avoided.is_empty(), "Claude orders the templates itself");
    assert_eq!(plan.author, "Claude");

    let request = &fixture.sent()[0];
    assert_eq!(request.url, "https://api.anthropic.com/v1/messages");
    let header = |name: &str| request.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    assert_eq!(header("x-api-key"), Some("sk-ant-test"));
    assert_eq!(header("anthropic-version"), Some("2023-06-01"));
    assert_eq!(request.timeout.as_secs(), 60);
    let body = fixture.body(0);
    assert_eq!(body["model"], "claude-haiku-5-5");
    assert_eq!(body["max_tokens"], 1200);
    assert!(body.get("temperature").is_none());
    assert_eq!(body["tool_choice"], json!({ "type": "tool", "name": "present" }));
    assert_eq!(body["tools"][0]["input_schema"]["required"][0], "templates");
    assert!(body["system"].as_str().unwrap().contains("Write every text in French."));
    let content = &body["messages"][0]["content"];
    assert_eq!(content[0]["source"]["media_type"], "image/jpeg");
    assert!(content[1]["text"].as_str().unwrap().contains("Other ideas than last time"));
}

#[test]
fn claudes_failures() {
    let with = |answer: Result<(i64, Value), ()>| Claude { key: "k".into(), model: claude::MODEL.into(), transport: Fixture::new(vec![("/v1/messages", answer)]) };
    let run = |model: Claude| director::direct(&model, &sheet(), None, &[], None, "English", &no_names);
    assert_eq!(run(with(Ok((401, json!({}))))), Err(Failure::ClaudeRefusedKey));
    assert_eq!(run(with(Ok((403, json!({}))))), Err(Failure::ClaudeRefusedKey));
    assert_eq!(run(with(Ok((529, json!({ "type": "error" }))))), Err(Failure::ClaudeFailed));
    assert_eq!(run(with(Ok((200, json!({ "content": [{ "type": "text", "text": "No." }] }))))), Err(Failure::ClaudeFailed));
    assert_eq!(run(with(Err(()))), Err(Failure::ClaudeUnreachable));
    assert_eq!(claude::key_service("nat.clicke-"), "nat.clicke-.posts");
}

/// Apple Intelligence gets only the words, the elements as choices, and no templates to choose.
#[test]
fn apple_is_asked_for_words_only() {
    let ask = director::ask(Engine::Apple, false, &sheet(), Some(&capture()), &[Template::Hero], None, "English");
    assert!(ask.image.is_none());
    assert_eq!(ask.temperature, Some(0.9));
    assert!(!ask.instructions.contains("Templates:"));
    assert!(ask.prompt.contains("Other ideas than last time: write other words."), "{}", ask.prompt);
    assert!(!ask.prompt.contains("don't start with"));
    let labels: Vec<String> = pointable(&sheet()).into_iter().map(|p| p.label).collect();
    assert_eq!(ask.schema, apple_schema(&labels, "English"));
}

/// The shim (when this build has it) takes the form Rust describes. Nothing is generated.
#[test]
fn apples_form_is_a_valid_schema() {
    if !cfg!(apple_shim) {
        eprintln!("no Apple Intelligence shim in this build");
        return;
    }
    let labels: Vec<String> = pointable(&sheet()).into_iter().map(|p| p.label).collect();
    assert!(apple::is_valid_schema(&apple_schema(&labels, "English")));
    assert!(apple::is_valid_schema(&apple_schema(&[], "French")));
    assert!(!apple::is_valid_schema(&json!({ "root": { "name": "Plan" } })));
}

#[test]
fn engines_and_messages() {
    for engine in Engine::ALL {
        assert_eq!(Engine::from_raw(engine.raw()), Some(engine));
    }
    assert_eq!(Engine::from_raw("gpt"), None);
    assert_eq!(Failure::AppleUnavailable(apple::Unavailable::NotEnabled).message(), "Turn on Apple Intelligence in System Settings to write posts on this Mac.");
    assert_eq!(ollama::base64(b"Man"), "TWFu");
    assert_eq!(ollama::base64(b"Ma"), "TWE=");
    assert_eq!(ollama::base64(b"M"), "TQ==");
    assert_eq!(ollama::base64(b""), "");
}
