//! What a tool run produces, and what the result bar (the HUD) shows for it. Pure, so the
//! texts and chips are tested without showing anything.

use clicke_core::codes::ScannedCode;
use clicke_core::text::paragraphs::{LineBreakStyle, TextParagraphs};
use clicke_core::tools::presentation::{RESULT_BAR_LINE_LIMIT, Representation, TextFormat, TextResult, fits_result_bar};

use crate::i18n::{tr, trf};

/// Why a run produced nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolError {
    /// The user or the system cancelled: nothing is shown.
    Cancelled,
    /// Nothing to work on ("No Text Found"): a message, not an error.
    NothingFound(String),
    /// A failure the tool explains, shown as an error.
    #[allow(dead_code)] // For the tools ported next (Swift `ToolError.failed`).
    Failed(String),
    /// Anything else: "Couldn’t Complete “Capture Text”" (details are never shown nor logged).
    Unexpected,
}

impl From<clicke_core::text::recognition::RecognitionError> for ToolError {
    fn from(error: clicke_core::text::recognition::RecognitionError) -> Self {
        use clicke_core::text::recognition::RecognitionError;
        match error {
            RecognitionError::Cancelled => ToolError::Cancelled,
            RecognitionError::Failed(_) => ToolError::Unexpected,
        }
    }
}

/// A button of a summary ("Open Link").
#[derive(Clone, Debug, PartialEq)]
pub struct SummaryAction {
    pub title: String,
    pub symbol: Option<&'static str>,
    pub action: Action,
}

/// What a summary's button does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenUrl(String),
    /// Copies a link; `secret` keeps it out of clipboard managers.
    CopyLink { text: String, secret: bool },
}

/// A short report shown in the result bar: a title, an optional detail line and buttons.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub title: String,
    pub detail: Option<String>,
    pub symbol: &'static str,
    pub actions: Vec<SummaryAction>,
}

/// A tool's result.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Text with Copy actions (the bar, or the text panel when it's long).
    Text(TextResult),
    Summary(Summary),
    /// Several codes, or codes that aren't plain text: the codes panel.
    Codes(Vec<ScannedCode>),
}

/// Capture Text's result for `paragraphs`: the smart text, copied right away, with "Lines as
/// Shown" and "Single Line" when they differ. `None` when there's no text.
pub fn capture_text_result(paragraphs: &TextParagraphs) -> Option<TextResult> {
    let text = paragraphs.text(LineBreakStyle::Smart);
    if text.trim().is_empty() {
        return None;
    }
    let mut alternatives: Vec<Representation> = Vec::new();
    for (style, label) in [(LineBreakStyle::AsShown, "Lines as Shown"), (LineBreakStyle::SingleLine, "Single Line")] {
        let alternative = paragraphs.text(style);
        if alternative != text && !alternatives.iter().any(|a| a.text == alternative) {
            alternatives.push(Representation { label: tr(label), text: alternative, format: TextFormat::Plain });
        }
    }
    let (count, characters) = paragraphs.word_count();
    Some(TextResult {
        title: if characters { trf("%lld Characters", &[&count]) } else { trf("%lld Words", &[&count]) },
        primary: Representation { label: tr("Text"), text, format: TextFormat::Plain },
        alternatives,
        is_ai_generated: false,
        copies_immediately: true,
    })
}

// MARK: - Result bar

/// What a chip does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipKind {
    /// Copies the text representation at this index.
    Copy(usize),
    /// Runs the summary's action at this index.
    Action(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub kind: ChipKind,
    pub label: String,
    pub symbol: Option<&'static str>,
    /// Tooltip and VoiceOver label, when the label alone isn't enough ("Copy as Markdown").
    pub help: Option<String>,
    /// This representation is the one on the clipboard.
    pub is_copied: bool,
}

/// What the result bar shows.
#[derive(Clone, Debug, PartialEq)]
pub struct HudResult {
    pub symbol: &'static str,
    pub title: String,
    pub detail: Option<String>,
    pub detail_line_limit: usize,
    pub is_ai_generated: bool,
    /// Shown with the error appearance.
    pub is_error: bool,
    pub chips: Vec<Chip>,
    pub can_show_all: bool,
}

impl HudResult {
    pub fn new(symbol: &'static str, title: String) -> HudResult {
        HudResult { symbol, title, detail: None, detail_line_limit: 1, is_ai_generated: false, is_error: false, chips: Vec::new(), can_show_all: false }
    }

    /// Whether the bar has controls besides Close.
    pub fn has_controls(&self) -> bool { !self.chips.is_empty() || self.can_show_all }

    /// A short message, no chips ("No Text Found", errors).
    pub fn message(title: String, symbol: &'static str, is_error: bool) -> HudResult { HudResult { is_error, ..HudResult::new(symbol, title) } }

    /// A summary: a chip per action.
    pub fn summary(summary: &Summary) -> HudResult {
        HudResult {
            detail: summary.detail.clone(),
            detail_line_limit: RESULT_BAR_LINE_LIMIT,
            chips: summary
                .actions
                .iter()
                .enumerate()
                .map(|(i, a)| Chip { kind: ChipKind::Action(i), label: a.title.clone(), symbol: a.symbol, help: None, is_copied: false })
                .collect(),
            ..HudResult::new(summary.symbol, summary.title.clone())
        }
    }

    /// A text result: the text (or that it was copied) with a chip per format.
    /// - `copied`: the representation already on the clipboard, if any.
    /// - `copy_failed`: copying right away failed: the bar says so and offers to copy again.
    pub fn text(text: &TextResult, tool_symbol: &'static str, copied: Option<usize>, copy_failed: bool) -> HudResult {
        let representations = text.representations();
        let primary = text.primary.text.trim().to_string();
        let fits = fits_result_bar(&primary);
        let copied = if copy_failed { None } else { copied };
        let chips = if representations.len() > 1 {
            representations
                .iter()
                .enumerate()
                .map(|(i, r)| Chip {
                    kind: ChipKind::Copy(i),
                    label: r.label.clone(),
                    symbol: None,
                    help: Some(trf("Copy as %@", &[&r.label])),
                    is_copied: Some(i) == copied,
                })
                .collect()
        } else if copied.is_none() {
            vec![Chip { kind: ChipKind::Copy(0), label: tr("Copy"), symbol: None, help: None, is_copied: false }]
        } else {
            Vec::new()
        };
        let (symbol, title) = if copy_failed {
            ("exclamationmark.triangle.fill", copy_failed_title())
        } else if copied.is_some() {
            ("checkmark.circle.fill", copied_title(text))
        } else {
            (tool_symbol, text.title.clone())
        };
        HudResult {
            symbol,
            title,
            detail: (!primary.is_empty()).then_some(primary),
            detail_line_limit: if copied.is_some() || !fits { 1 } else { RESULT_BAR_LINE_LIMIT },
            is_ai_generated: text.is_ai_generated,
            is_error: copy_failed,
            chips,
            can_show_all: !fits || representations.len() > 1,
        }
    }
}

/// "Copied 12 Words".
pub fn copied_title(text: &TextResult) -> String { trf("Copied %@", &[&text.title]) }

pub fn copy_failed_title() -> String { tr("Couldn’t Copy the Text") }

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
