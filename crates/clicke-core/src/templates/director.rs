//! The art director (`TemplateDirector.swift`): what a model is asked about a capture and how
//! its answer is checked. A model decides which templates suit the capture, in order, and the
//! few words they need on the elements it chose; Clické draws it, the model never places
//! anything itself. The requests are sent by `clicke-ai`.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::guide::glyphs;
use super::reader::fold;
use super::rect::Rect;
use super::sheet::{CaptureSheet, Kind, Role};
use super::template::Template;

/// The background the director wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Calm,
    Vivid,
    Dark,
    Light,
}

impl Mood {
    pub const ALL: [Mood; 4] = [Mood::Calm, Mood::Vivid, Mood::Dark, Mood::Light];

    pub fn raw(self) -> &'static str {
        match self {
            Mood::Calm => "calm",
            Mood::Vivid => "vivid",
            Mood::Dark => "dark",
            Mood::Light => "light",
        }
    }

    pub fn from_raw(raw: &str) -> Option<Mood> { Mood::ALL.into_iter().find(|m| m.raw() == raw) }
}

/// A few words on an element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanMark {
    /// Index in the capture sheet's elements.
    pub element: usize,
    pub text: String,
}

/// What the art director decided for a capture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TemplatePlan {
    pub templates: Vec<Template>,
    pub headline: Option<String>,
    pub subtitle: Option<String>,
    pub steps: Vec<PlanMark>,
    pub notes: Vec<PlanMark>,
    /// The elements that matter most, most important first.
    pub featured: Vec<usize>,
    pub mood: Option<Mood>,
    /// Templates shown first last time ("Other Ideas"), put at the end when the director didn't
    /// order them itself.
    pub avoided: Vec<Template>,
    /// Who wrote it (for the gallery and the logs).
    pub author: String,
}

/// Whether a text names a person (`NLTagger`'s personal names, read on the Mac).
pub type NameCheck<'a> = &'a dyn Fn(&str) -> bool;

impl TemplatePlan {
    /// `form` (the director's answer) checked against `sheet`: unknown elements, personal data,
    /// long texts and unknown templates left out.
    pub fn checked(form: &Value, sheet: &CaptureSheet, author: &str, names: NameCheck) -> TemplatePlan {
        let pointable: Vec<usize> = pointable(sheet).into_iter().map(|p| p.index).collect();
        let index = |value: Option<&Value>| -> Option<usize> {
            let number = match value? {
                Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
                Value::String(s) => s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<i64>().ok(),
                _ => None,
            }?;
            usize::try_from(number).ok().filter(|i| pointable.contains(i))
        };
        let marks = |value: Option<&Value>, words: usize, limit: usize, roles: Option<&[Role]>| -> Vec<PlanMark> {
            let mut seen = Vec::new();
            let mut result = Vec::new();
            for item in value.and_then(Value::as_array).into_iter().flatten() {
                let Some(element) = index(item.get("element")) else { continue };
                let Some(text) = brief(item.get("text").and_then(Value::as_str), words, names) else { continue };
                if seen.contains(&element) {
                    continue;
                }
                seen.push(element);
                if roles.is_some_and(|roles| !roles.contains(&sheet.elements[element].role)) {
                    continue;
                }
                result.push(PlanMark { element, text });
            }
            result.truncate(limit);
            result
        };
        let mut plan = TemplatePlan { author: author.to_owned(), ..TemplatePlan::default() };
        for name in form.get("templates").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if let Some(template) = Template::from_raw(&name.to_lowercase())
                && !plan.templates.contains(&template)
            {
                plan.templates.push(template);
            }
        }
        plan.headline = brief(form.get("headline").and_then(Value::as_str), 8, names).filter(|h| !copies_the_controls(h, sheet));
        plan.subtitle = brief(form.get("subtitle").and_then(Value::as_str), 14, names);
        // On what a person acts on — in a terminal or code, its lines (the commands typed).
        let mut actionable = vec![Role::PrimaryButton, Role::Button, Role::Navigation, Role::FieldLabel, Role::Instruction, Role::Visual];
        if sheet.kind == Kind::Code {
            actionable.push(Role::Text);
        }
        plan.steps = marks(form.get("steps"), 8, 4, Some(&actionable));
        plan.notes = marks(form.get("notes"), 6, 3, None);
        for value in form.get("featured").and_then(Value::as_array).into_iter().flatten() {
            if let Some(element) = index(Some(value))
                && !plan.featured.contains(&element)
            {
                plan.featured.push(element);
            }
        }
        plan.featured.truncate(3);
        plan.mood = form.get("mood").and_then(Value::as_str).and_then(|m| Mood::from_raw(&m.to_lowercase()));
        plan
    }
}

/// Whether `headline` is mostly words of the capture's menus and buttons ("Acme Product
/// Pricing Docs Blog Sign in"): a small model sometimes strings them together.
pub fn copies_the_controls(headline: &str, sheet: &CaptureSheet) -> bool {
    let controls: Vec<String> = sheet
        .elements
        .iter()
        .filter(|e| matches!(e.role, Role::Navigation | Role::Button | Role::PrimaryButton | Role::FieldLabel | Role::Text))
        .filter_map(|e| e.text.as_deref())
        .flat_map(|t| fold(t).split(' ').map(str::to_owned).collect::<Vec<_>>())
        .collect();
    let folded = fold(headline);
    let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() < 4 {
        return false;
    }
    words.iter().filter(|w| controls.iter().any(|c| c == *w)).count() as f64 / words.len() as f64 >= 0.75
}

/// `text` in at most `words` words, without personal data (a small model may copy some).
pub fn brief(text: Option<&str>, words: usize, names: NameCheck) -> Option<String> {
    let text = glyphs(text?);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // Too long is left out: cut, it would stop mid-sentence.
    if super::reader::word_count(text) > words {
        return None;
    }
    let mut text = text.trim_matches(|c| " ,;:".contains(c)).to_owned();
    // No full stop at the end of a short text ("Press ⌃⌘H.").
    if text.ends_with('.') && !text.ends_with("..") {
        text.pop();
    }
    (!text.is_empty() && !looks_personal(&text, names)).then_some(text)
}

static PERSONAL: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"\S+@\S+\.\w+", r"(\d[\s.-]?){7,}", r"\b(sk|pk|rk)_[A-Za-z0-9_]{6,}", r"\b[A-Za-z0-9]{24,}\b"].iter().map(|p| Regex::new(p).expect("a valid pattern")).collect()
});

/// An email, a long number (phone, card), a key, a person's name.
pub fn looks_personal(text: &str, names: NameCheck) -> bool { PERSONAL.iter().any(|r| r.is_match(text)) || names(text) }

// MARK: - What the Director Sees

/// An element the director can choose: its index, and how it's described to the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointable {
    pub index: usize,
    pub label: String,
}

/// The elements worth choosing (never a personal value), at most 30.
pub fn pointable(sheet: &CaptureSheet) -> Vec<Pointable> {
    let mut result = Vec::new();
    for (index, element) in sheet.elements.iter().enumerate() {
        if matches!(element.role, Role::Sensitive | Role::FieldValue | Role::Code | Role::Delta) {
            continue;
        }
        if sheet.sensitive.iter().any(|s| s.intersects(&element.rect)) {
            continue;
        }
        let place = position(&element.rect);
        let role = element.role.raw();
        let label = match &element.text {
            Some(read) => {
                let text = glyphs(read);
                let short = if text.chars().count() > 60 { format!("{}…", text.chars().take(57).collect::<String>()) } else { text };
                format!("{index}: {role} “{short}” ({place})")
            }
            None => format!("{index}: {role}, a picture ({place})"),
        };
        result.push(Pointable { index, label });
        if result.len() == 30 {
            break;
        }
    }
    result
}

fn position(rect: &Rect) -> String {
    let vertical = if rect.mid_y() < 0.33 { "top" } else if rect.mid_y() > 0.66 { "bottom" } else { "middle" };
    let horizontal = if rect.mid_x() < 0.33 { "left" } else if rect.mid_x() > 0.66 { "right" } else { "center" };
    if vertical == "middle" && horizontal == "center" { "center".to_owned() } else { format!("{vertical} {horizontal}") }
}

/// The language the texts are written in (the app's), as English names it.
pub fn language_name(code: &str) -> &'static str {
    match code.get(..2).unwrap_or(code) {
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        "it" => "Italian",
        "ja" => "Japanese",
        "pt" => "Portuguese",
        "zh" => "Chinese",
        "ko" => "Korean",
        "nl" => "Dutch",
        _ => "English",
    }
}

pub const TEMPLATE_NOTES: [(Template, &str); 10] = [
    (Template::Guide, "numbered steps on the elements, explained in a column beside the screenshot (tutorials, how-tos)"),
    (Template::Sketch, "circled and pointed at by hand, with short handwritten notes in the margin (casual, lively)"),
    (Template::Bento, "a grid of cards: the whole screenshot and its 2-3 key parts zoomed in (feature showcases)"),
    (Template::Relief, "the key parts lift off the screenshot, larger, with a deep shadow"),
    (Template::Focus, "one element in the light, the rest dimmed"),
    (Template::Zoom, "one element enlarged in front of the whole screenshot"),
    (Template::Hero, "a big headline on the left, the screenshot tilted, leaving by the right edge (launches, landing pages)"),
    (Template::Perspective, "tilted in 3D like a product shot"),
    (Template::Duo, "two parts of the screenshot as overlapping cards"),
    (Template::Studio, "centered, plain and quiet"),
];

/// The system instructions.
pub fn instructions(language: &str, sees_image: bool, chooses_templates: bool) -> String {
    let templates = TEMPLATE_NOTES.iter().map(|(t, note)| format!("- {}: {note}", t.raw())).collect::<Vec<_>>().join("\n");
    let choice = if chooses_templates {
        format!("\nTemplates:\n{templates}\n\n- templates: the 6 that suit this screenshot best, the best first. Vary them.")
    } else {
        String::new()
    };
    let sees = if sees_image { "You see it, and the elements read on it." } else { "You get the elements read on it." };
    let task = if chooses_templates { "Decide how to present it, and write the few words it needs." } else { "Write the few words that present it." };
    format!(
        "You are the art director of Clické, a screenshot app. A person wants to share a screenshot (a post on X, a tutorial, a launch). {sees} {task}\n\
         {choice}\n\
         - headline: 2 to 6 words that make someone want to look, like a post's title. Not the screenshot's own title copied. Sentence case.\n\
         - subtitle: one short sentence that says what it shows.\n\
         - steps: only when it shows how to do something: what a person does, in order, each on the element they act on, 2 to 6 words, starting with a verb.\n\
         - notes: 2 or 3 handwritten remarks on the elements that matter, 2 to 4 words each, casual and lively, never the element's own words.\n\
         - featured: the 2 or 3 elements that matter most, the most important first.\n\
         - mood: the background, calm, vivid, dark or light: the one this screenshot stands out on (a light screenshot on dark or vivid, a dark one on light or vivid), and that suits its tone.\n\
         Write every text in {language}. Never write personal data (emails, phone numbers, card numbers, keys, names of people)."
    )
}

/// The capture, as the director is told it.
pub fn describe(sheet: &CaptureSheet) -> String {
    let elements = pointable(sheet).into_iter().map(|p| p.label).collect::<Vec<_>>().join("\n");
    format!(
        "Screenshot: {}{}{}.\nElements (number: role “words” (place)):\n{elements}",
        sheet.kind.raw(),
        if sheet.is_mobile { ", a phone screen" } else { "" },
        if sheet.is_dark { ", dark" } else { ", light" }
    )
}

/// What "Other Ideas" asks: other templates first, other words, another mood (a model told
/// only the templates gave the same headline back).
pub fn other_ideas(avoiding: &[Template], previous: Option<&TemplatePlan>) -> String {
    let mut asks = Vec::new();
    if !avoiding.is_empty() {
        asks.push(format!("don't start with {}", avoiding.iter().take(3).map(|t| t.raw()).collect::<Vec<_>>().join(", ")));
    }
    match previous.and_then(|p| p.headline.as_deref()) {
        Some(headline) => asks.push(format!("write another headline than “{headline}”, in another tone, and other notes")),
        None => asks.push("write other words".to_owned()),
    }
    if let Some(mood) = previous.and_then(|p| p.mood) {
        asks.push(format!("choose another mood than {}", mood.raw()));
    }
    format!("\n\nOther ideas than last time: {}.", asks.join("; "))
}

/// The prompt: the capture, and what "Other Ideas" asks.
pub fn prompt(sheet: &CaptureSheet, avoiding: &[Template], previous: Option<&TemplatePlan>, other_ideas_avoid: bool) -> String {
    let mut prompt = describe(sheet);
    if !avoiding.is_empty() {
        prompt += &other_ideas(if other_ideas_avoid { avoiding } else { &[] }, previous);
    }
    prompt
}

/// The plan as a JSON schema (Claude's tool, Ollama's format): the elements and templates are
/// choices.
pub fn plan_schema(ids: &[usize]) -> Value {
    let mark = json!({
        "type": "object",
        "properties": { "element": { "type": "integer", "enum": ids }, "text": { "type": "string" } },
        "required": ["element", "text"],
    });
    json!({
        "type": "object",
        "properties": {
            "templates": { "type": "array", "items": { "type": "string", "enum": Template::ALL.map(Template::raw) }, "maxItems": 6 },
            "headline": { "type": "string" },
            "subtitle": { "type": "string" },
            "steps": { "type": "array", "items": mark, "maxItems": 4 },
            "notes": { "type": "array", "items": mark, "maxItems": 3 },
            "featured": { "type": "array", "items": { "type": "integer", "enum": ids }, "maxItems": 3 },
            "mood": { "type": "string", "enum": Mood::ALL.map(Mood::raw) },
        },
        "required": ["templates", "headline", "subtitle", "steps", "notes", "featured", "mood"],
    })
}

/// The plan as a form Apple Intelligence fills (`DynamicGenerationSchema`, described for the
/// Swift shim): only the words — the small model always picks the templates in the order it's
/// given them, so they come from what the capture is. The elements are choices, so its
/// decoding can't go outside them.
pub fn apple_schema(labels: &[String], language: &str) -> Value {
    let text = json!({ "type": "string" });
    let mut dependencies = vec![json!({ "name": "Mood", "anyOf": Mood::ALL.map(Mood::raw) })];
    let property = |name: &str, description: String, schema: Value| json!({ "name": name, "description": description, "schema": schema });
    let mut properties = vec![
        property("headline", format!("2 to 6 words in {language} that make someone want to look."), text.clone()),
        property("subtitle", format!("One short sentence in {language}: what it shows."), text.clone()),
    ];
    if !labels.is_empty() {
        dependencies.push(json!({ "name": "Element", "description": "An element of the screenshot.", "anyOf": labels }));
        dependencies.push(json!({
            "name": "Mark",
            "properties": [
                { "name": "element", "description": "Where it is.", "schema": { "ref": "Element" } },
                { "name": "text", "description": format!("A few words in {language}."), "schema": text },
            ],
        }));
        let array = |item: &str, min: usize, max: usize| json!({ "array": { "ref": item }, "min": min, "max": max });
        properties.push(property(
            "steps",
            "What a person does, in order, only when it shows how to do something. Each starts with a verb.".to_owned(),
            array("Mark", 0, 4),
        ));
        properties.push(property("notes", "2 or 3 handwritten remarks, casual, 2 to 4 words each, not the element's own words.".to_owned(), array("Mark", 1, 3)));
        properties.push(property("featured", "The 2 or 3 elements that matter most, the most important first.".to_owned(), array("Element", 1, 3)));
    }
    properties.push(property("mood", "The background.".to_owned(), json!({ "ref": "Mood" })));
    json!({ "root": { "name": "Plan", "properties": properties }, "dependencies": dependencies })
}

/// The JSON object in a model's text answer (Ollama's message, Apple's content).
pub fn form_of(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text.trim()).ok().filter(Value::is_object)
}

/// The form in a Claude answer: the input of its first `tool_use` block.
pub fn claude_form(answer: &Value) -> Option<Value> {
    answer.get("content")?.as_array()?.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("tool_use"))?.get("input").filter(|v| v.is_object()).cloned()
}

/// An empty form (nothing checked passes).
pub fn empty_form() -> Value { Value::Object(Map::new()) }

#[cfg(test)]
#[path = "director_tests.rs"]
mod tests;
