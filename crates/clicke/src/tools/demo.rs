//! Demo content for the HUD and the result panels: headless scenes (`--snap OUT.png --window
//! "Tool HUD" --scene copied`) and `--tool-demo`, which runs Capture Text on a generated image
//! (no screen capture needed).

use clicke_core::codes::ScannedCode;
use clicke_core::text::Rect;
use clicke_core::text::paragraphs::{TextParagraphAssembler, TextParagraphs};
use clicke_core::text::TextLine;
use clicke_core::tools::presentation::{Representation, TextFormat, TextResult};
use rune::Tx;

use super::codes::{CodesPanel, link_summary};
use super::hud::{HudOverlay, HudView};
use super::panels::{PanelContent, PanelOverlay, TextPanel};
use super::results::{HudResult, capture_text_result};
use crate::app::Clicke;
use crate::i18n::tr;

/// A named scene: what it puts in the overlay's state.
type Scene<T> = (&'static str, fn(&mut T));

pub const HUD_SCENES: &[Scene<HudOverlay>] = &[
    ("progress", |h| h.view = Some(HudView::Progress { title: tr("Capture Text"), message: None })),
    ("copied", |h| h.view = Some(HudView::Result(HudResult::text(&short_text(), "text.viewfinder", Some(0), false)))),
    ("choices", |h| h.view = Some(HudView::Result(HudResult::text(&short_text_with_choices(), "text.viewfinder", Some(0), false)))),
    ("copy-failed", |h| h.view = Some(HudView::Result(HudResult::text(&short_text(), "text.viewfinder", None, true)))),
    ("link", |h| h.view = Some(HudView::Result(HudResult::summary(&demo_link())))),
    ("nothing-found", |h| h.view = Some(HudView::Result(HudResult::message(tr("No Text Found"), "magnifyingglass", false)))),
    ("error", |h| {
        h.view = Some(HudView::Result(HudResult::message(crate::i18n::trf("Couldn’t Complete “%@”", &[&tr("Capture Text")]), "exclamationmark.triangle.fill", true)))
    }),
    ("long", |h| h.view = Some(HudView::Result(HudResult::text(&long_text(), "text.viewfinder", Some(0), false)))),
];

pub const PANEL_SCENES: &[Scene<PanelOverlay>] = &[
    ("text", |p| p.content = Some(PanelContent::Text(TextPanel::new(long_text(), tr("Capture Text"), 0)))),
    ("text-lines", |p| p.content = Some(PanelContent::Text(TextPanel::new(long_text(), tr("Capture Text"), 1)))),
    ("text-copied", |p| {
        p.content = Some(PanelContent::Text(TextPanel::new(long_text(), tr("Capture Text"), 0)));
        p.copied = Some("panel-copy".into());
    }),
    ("codes", |p| p.content = Some(PanelContent::Codes(CodesPanel::new(demo_codes(), None)))),
    ("codes-revealed", |p| {
        let mut panel = CodesPanel::new(demo_codes(), None);
        // The Wi-Fi password (second code, third row).
        panel.revealed.insert((1, 2));
        p.content = Some(PanelContent::Codes(panel));
        p.copied = Some("code-0-action-1".into());
    }),
    ("code-single", |p| p.content = Some(PanelContent::Codes(CodesPanel::new(vec![code("MECARD:N:Martin,Claire;TEL:+33612345678;EMAIL:claire@example.com;;")], None)))),
];

fn short_text() -> TextResult {
    TextResult {
        title: tr("Text"),
        primary: Representation { label: tr("Text"), text: "Réunion d’équipe jeudi à 14 h, salle Lumière.".into(), format: TextFormat::Plain },
        alternatives: Vec::new(),
        is_ai_generated: false,
        copies_immediately: true,
    }
}

fn short_text_with_choices() -> TextResult {
    let lines = ["Livraison prévue", "le 12 mars"];
    capture_text_result(&paragraphs(&lines)).unwrap_or_else(short_text)
}

fn long_text() -> TextResult {
    // Text, gap above (px), height (px): headings are taller and set apart.
    let lines = [
        ("Rapport trimestriel", 0.0, 22.0),
        ("Les ventes du premier trimestre ont progressé de 12 % par rapport à l’an der-", 18.0, 14.0),
        ("nier, portées par la nouvelle gamme et par une demande soutenue en Europe.", 6.0, 14.0),
        ("Les marges restent stables.", 6.0, 14.0),
        ("Points clés", 18.0, 18.0),
        ("• Chiffre d’affaires : 4,2 M€", 10.0, 14.0),
        ("• Nouveaux clients : 318", 6.0, 14.0),
        ("• Satisfaction : 94 %", 6.0, 14.0),
        ("Prochaine revue le 12 avril. Merci à toutes les équipes pour leur travail.", 18.0, 14.0),
    ];
    capture_text_result(&laid_out(&lines)).unwrap_or_else(short_text)
}

/// Lines 20 px apart, read back as paragraphs.
fn paragraphs(lines: &[&str]) -> TextParagraphs {
    let lines: Vec<(&str, f64, f64)> = lines.iter().map(|s| (*s, 6.0, 14.0)).collect();
    laid_out(&lines)
}

/// Lines laid out as a page shows them (text, gap above, height), read back as paragraphs.
fn laid_out(lines: &[(&str, f64, f64)]) -> TextParagraphs {
    let mut y = 40.0;
    let lines: Vec<TextLine> = lines
        .iter()
        .map(|(s, gap, height)| {
            y += gap;
            let width = s.chars().count() as f64 * height * 0.5;
            let line = TextLine::new(*s, 1.0, Rect::new(40.0, y, width, *height));
            y += height;
            line
        })
        .collect();
    TextParagraphs { paragraphs: TextParagraphAssembler::paragraphs(&lines) }
}

fn demo_link() -> super::results::Summary {
    let url = clicke_core::codes::Url::parse("https://www.example.com/menu").expect("a valid demo link");
    link_summary(&url, false)
}

fn code(payload: &str) -> ScannedCode {
    ScannedCode { symbology: "QR Code".into(), payload: payload.into(), rect: Rect::new(0.0, 0.0, 80.0, 80.0), confidence: 1.0 }
}

fn demo_codes() -> Vec<ScannedCode> {
    vec![
        code("https://www.example.com/menu"),
        code("WIFI:S:Maison;T:WPA;P:correct-horse-battery;;"),
        ScannedCode { symbology: "EAN-13".into(), ..code("3017620422003") },
    ]
}

/// `--tool-demo`: Capture Text on a generated page, as if it were a capture.
pub fn run(s: &mut Clicke, tx: &mut Tx) {
    let runs = [
        ("Rapport trimestriel", 40.0, 40.0, 30.0),
        ("Les ventes ont progressé de 12 % ce trimestre,", 40.0, 100.0, 22.0),
        ("portées par la nouvelle gamme.", 40.0, 132.0, 22.0),
    ];
    match clicke_mac::text_image::render((900, 200), &runs) {
        Some(image) => super::engine::invoke(s, "text.capture", super::Input::Image(image), tx),
        None => super::hud::show_message(s, tr("Couldn’t Open the Screenshot"), "exclamationmark.triangle.fill", true, tx),
    }
}
