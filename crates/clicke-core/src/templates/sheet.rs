//! What a capture is and what's on it (`CaptureSheet` in `CaptureReader.swift`): the sheet the
//! templates' rules work from, read on this Mac (text, shapes, colors; no model).

use super::rect::Rect;

/// What kind of screen the capture shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Tutorial,
    Settings,
    Form,
    Dashboard,
    Code,
    Chat,
    WebPage,
    Document,
    Dialog,
    Mobile,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 11] =
        [Kind::Tutorial, Kind::Settings, Kind::Form, Kind::Dashboard, Kind::Code, Kind::Chat, Kind::WebPage, Kind::Document, Kind::Dialog, Kind::Mobile, Kind::Other];

    /// The Swift raw value (what the director is told).
    pub fn raw(self) -> &'static str {
        match self {
            Kind::Tutorial => "tutorial",
            Kind::Settings => "settings",
            Kind::Form => "form",
            Kind::Dashboard => "dashboard",
            Kind::Code => "code",
            Kind::Chat => "chat",
            Kind::WebPage => "webPage",
            Kind::Document => "document",
            Kind::Dialog => "dialog",
            Kind::Mobile => "mobile",
            Kind::Other => "other",
        }
    }
}

/// What a line or a part of the capture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Title,
    Heading,
    Instruction,
    PrimaryButton,
    Button,
    Navigation,
    FieldLabel,
    FieldValue,
    Figure,
    Delta,
    Code,
    Message,
    Paragraph,
    Text,
    Visual,
    Sensitive,
}

impl Role {
    /// The Swift raw value (what the director is told).
    pub fn raw(self) -> &'static str {
        match self {
            Role::Title => "title",
            Role::Heading => "heading",
            Role::Instruction => "instruction",
            Role::PrimaryButton => "primaryButton",
            Role::Button => "button",
            Role::Navigation => "navigation",
            Role::FieldLabel => "fieldLabel",
            Role::FieldValue => "fieldValue",
            Role::Figure => "figure",
            Role::Delta => "delta",
            Role::Code => "code",
            Role::Message => "message",
            Role::Paragraph => "paragraph",
            Role::Text => "text",
            Role::Visual => "visual",
            Role::Sensitive => "sensitive",
        }
    }
}

/// A line of text or a part of the capture.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureElement {
    pub role: Role,
    pub text: Option<String>,
    /// 0…1 from the visible image's top left.
    pub rect: Rect,
}

impl CaptureElement {
    pub fn new(role: Role, text: Option<&str>, rect: Rect) -> CaptureElement { CaptureElement { role, text: text.map(str::to_owned), rect } }
}

/// What a capture is and what's on it.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptureSheet {
    pub kind: Kind,
    /// Each kind's score, for checking what was read.
    pub scores: Vec<(Kind, f64)>,
    /// Top to bottom, left to right (the navigation first).
    pub elements: Vec<CaptureElement>,
    pub is_dark: bool,
    pub is_mobile: bool,
    /// 0…1 from the visible image's top left.
    pub sensitive: Vec<Rect>,
    /// For each of `sensitive`: a key or a card number (a blur could be read back: a solid bar).
    pub solid: Vec<bool>,
    /// The capture's words are French (the steps the guide writes itself are then French).
    pub is_french: bool,
}

impl CaptureSheet {
    /// A sheet of `kind` with these elements (tests, scenes).
    pub fn new(kind: Kind, elements: Vec<CaptureElement>, sensitive: Vec<Rect>) -> CaptureSheet {
        let solid = vec![false; sensitive.len()];
        CaptureSheet { kind, scores: Vec::new(), elements, is_dark: false, is_mobile: false, sensitive, solid, is_french: false }
    }

    pub fn first(&self, role: Role) -> Option<&CaptureElement> { self.elements.iter().find(|e| e.role == role) }

    pub fn all(&self, role: Role) -> Vec<&CaptureElement> { self.elements.iter().filter(|e| e.role == role).collect() }

    /// The element at `index`, if there's one.
    pub fn element(&self, index: usize) -> Option<&CaptureElement> { self.elements.get(index) }

    /// The text of every element, joined (for language detection).
    pub fn all_text(&self) -> String { self.elements.iter().filter_map(|e| e.text.as_deref()).collect::<Vec<_>>().join(" ") }

    /// The rects of the elements with text (the lines a crop shouldn't cut).
    pub fn text_rects(&self) -> Vec<Rect> { self.elements.iter().filter(|e| e.text.is_some()).map(|e| e.rect).collect() }
}
