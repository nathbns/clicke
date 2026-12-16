//! The result bar's contents and Capture Text's result, without showing anything.

use clicke_core::text::paragraphs::TextParagraphAssembler;
use clicke_core::text::{Rect, TextLine};

use super::*;

fn representation(label: &str, text: &str, format: TextFormat) -> Representation { Representation { label: label.into(), text: text.into(), format } }

fn text(primary: &str, alternatives: Vec<Representation>, copies: bool) -> TextResult {
    TextResult {
        title: "Lines".into(),
        primary: representation("Text", primary, TextFormat::Plain),
        alternatives,
        is_ai_generated: false,
        copies_immediately: copies,
    }
}

fn long_text() -> String { "word ".repeat(80) }

#[test]
fn copied_text_shows_a_chip_per_format() {
    let result = text(
        "a\tb",
        vec![representation("Markdown", "| a | b |", TextFormat::Markdown), representation("CSV", "a,b", TextFormat::Csv)],
        true,
    );
    let bar = HudResult::text(&result, "star", Some(0), false);
    assert_eq!(bar.chips.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Text", "Markdown", "CSV"]);
    assert_eq!(bar.chips.iter().map(|c| c.kind).collect::<Vec<_>>(), [ChipKind::Copy(0), ChipKind::Copy(1), ChipKind::Copy(2)]);
    assert_eq!(bar.chips.iter().map(|c| c.is_copied).collect::<Vec<_>>(), [true, false, false]);
    assert!(bar.chips.iter().all(|c| c.help.is_some()));
    assert_eq!(bar.chips[1].help.as_deref(), Some("Copy as Markdown"));
    assert_eq!(bar.symbol, "checkmark.circle.fill");
    assert_eq!(bar.title, "Copied Lines");
    assert!(bar.can_show_all);
}

#[test]
fn short_uncopied_text_offers_copy() {
    let bar = HudResult::text(&text("https://example.com", Vec::new(), false), "star", None, false);
    assert_eq!(bar.chips.iter().map(|c| c.kind).collect::<Vec<_>>(), [ChipKind::Copy(0)]);
    assert!(!bar.chips[0].is_copied);
    // Not "Copy as Copy".
    assert_eq!(bar.chips[0].help, None);
    assert_eq!(bar.title, "Lines");
    assert_eq!(bar.symbol, "star");
    assert_eq!(bar.detail.as_deref(), Some("https://example.com"));
    assert_eq!(bar.detail_line_limit, 2);
    assert!(!bar.can_show_all);
}

#[test]
fn copied_single_format_needs_no_chip() {
    let bar = HudResult::text(&text(&long_text(), Vec::new(), true), "star", Some(0), false);
    assert!(bar.chips.is_empty());
    assert!(bar.can_show_all);
    assert_eq!(bar.detail_line_limit, 1);
}

#[test]
fn a_failed_copy_is_an_error_that_offers_to_copy_again() {
    let bar = HudResult::text(&text("https://example.com", Vec::new(), true), "star", Some(0), true);
    assert!(bar.is_error);
    assert_eq!(bar.symbol, "exclamationmark.triangle.fill");
    assert_eq!(bar.title, "Couldn’t Copy the Text");
    assert_eq!(bar.chips.iter().map(|c| c.kind).collect::<Vec<_>>(), [ChipKind::Copy(0)]);
    assert!(bar.chips.iter().all(|c| !c.is_copied));
    assert_eq!(bar.detail.as_deref(), Some("https://example.com"));
}

#[test]
fn summaries_show_a_chip_per_action() {
    let summary = Summary {
        title: "example.com".into(),
        detail: Some("A link".into()),
        symbol: "link",
        actions: vec![
            SummaryAction { title: "Open Link".into(), symbol: Some("link"), action: Action::OpenUrl("https://example.com".into()) },
            SummaryAction { title: "Copy".into(), symbol: None, action: Action::CopyLink { text: "https://example.com".into(), secret: false } },
        ],
    };
    let bar = HudResult::summary(&summary);
    assert_eq!(bar.title, "example.com");
    assert_eq!(bar.detail.as_deref(), Some("A link"));
    assert_eq!(bar.chips.iter().map(|c| c.kind).collect::<Vec<_>>(), [ChipKind::Action(0), ChipKind::Action(1)]);
    assert_eq!(bar.chips.iter().map(|c| c.symbol).collect::<Vec<_>>(), [Some("link"), None]);
    assert!(!bar.can_show_all);
    assert!(!bar.is_error);
}

#[test]
fn messages_have_no_controls() {
    let info = HudResult::message("No Text Found".into(), "magnifyingglass", false);
    assert!(!info.has_controls());
    assert!(!info.is_error);
    let error = HudResult::message("Couldn’t Complete “Tool”".into(), "exclamationmark.triangle.fill", true);
    assert!(error.is_error);
    assert!(!error.has_controls());
}

fn line(text: &str, y: f64, w: f64) -> TextLine { TextLine::new(text, 1.0, Rect::new(0.0, y, w, 20.0)) }

#[test]
fn capture_text_copies_paragraphs_and_offers_the_lines() {
    let lines = [
        line("Les ventes ont progressé de douze pour cent, grâce à une de-", 0.0, 600.0),
        line("mande forte en Europe et à l’arrivée de nouveaux clients", 26.0, 590.0),
        line("cette année.", 52.0, 120.0),
    ];
    let paragraphs = TextParagraphs::new(TextParagraphAssembler::paragraphs(&lines));
    let result = capture_text_result(&paragraphs).unwrap();
    assert!(result.copies_immediately);
    assert_eq!(result.primary.label, "Text");
    assert!(result.primary.text.contains("une demande forte"));
    let labels: Vec<&str> = result.alternatives.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, ["Lines as Shown"], "the single line is the smart text here");
    // "l’arrivée" is one word.
    assert_eq!(result.title, "23 Words");
}

#[test]
fn capture_text_finds_nothing_in_blank_text() {
    assert_eq!(capture_text_result(&TextParagraphs::default()), None);
}

#[test]
fn capture_text_counts_characters_in_japanese() {
    let paragraphs = TextParagraphs::new(TextParagraphAssembler::paragraphs(&[line("これは日本語のテキストです", 0.0, 260.0)]));
    assert_eq!(capture_text_result(&paragraphs).unwrap().title, "13 Characters");
}
