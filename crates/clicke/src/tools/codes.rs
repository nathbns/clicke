//! Scan QR Code (Swift `ScanCodesTool`, `ScannedCodesView`, `CopyButton`): reads the QR codes
//! and barcodes of an image. A single code with plain text is copied right away; a single link
//! shows in the result bar with "Open Link" and "Copy"; Wi-Fi networks, contacts, secrets and
//! several codes open the codes panel. Nothing opens without a click, and secrets are never
//! copied without one. Payloads are never logged.

use std::collections::BTreeSet;

use clicke_core::cancel::Cancel;
use clicke_core::codes::panel::{CodeAction, DetailRow, DetailValue};
use clicke_core::codes::{CodePayload, LOCALIZED_SYMBOLOGY_NAMES, ScannedCode, Url, copy_all_text, display_name};
use clicke_core::image::Bitmap;
use clicke_core::tools::presentation::{Representation, TextFormat, TextResult};
use clicke_mac::vision::{self, VisionImage};
use rune::{El, LiveRegion, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use super::glyphs;
use super::panels::{PanelOverlay, button, footer};
use crate::ui::overlay as float;
use super::results::{Action, Outcome, Summary, SummaryAction, ToolError};
use crate::i18n::{tr, trf};

/// Runs Scan QR Code on `image` (off the UI thread).
pub fn scan(image: &Bitmap, cancel: &Cancel) -> Result<Outcome, ToolError> {
    let image = VisionImage::new(image).ok_or(ToolError::Unexpected)?;
    let codes = vision::codes(&image, cancel)?;
    if codes.is_empty() {
        return Err(ToolError::NothingFound(tr("No Code Found")));
    }
    if let [code] = codes.as_slice() {
        let content = code.content();
        if let CodePayload::Text(text) = &content {
            return Ok(Outcome::Text(TextResult {
                title: symbology(code),
                primary: Representation { label: tr("Text"), text: text.clone(), format: TextFormat::Plain },
                alternatives: Vec::new(),
                is_ai_generated: false,
                copies_immediately: true,
            }));
        }
        if let (CodePayload::Link(_), Some(url)) = (&content, content.openable_url()) {
            return Ok(Outcome::Summary(link_summary(&url, content.is_secret())));
        }
    }
    Ok(Outcome::Codes(codes))
}

/// A single link in the result bar: where it goes, with "Open Link" and "Copy". A link that
/// carries credentials is copied concealed.
pub fn link_summary(url: &Url, is_secret: bool) -> Summary {
    Summary {
        title: display_name(url),
        detail: None,
        symbol: "link",
        actions: vec![
            SummaryAction { title: tr("Open Link"), symbol: None, action: Action::OpenUrl(url.as_str().to_string()) },
            SummaryAction { title: tr("Copy"), symbol: None, action: Action::CopyLink { text: url.as_str().to_string(), secret: is_secret } },
        ],
    }
}

/// The symbology's name, localized when it's one of Clické's own names ("QR Code").
pub fn symbology(code: &ScannedCode) -> String {
    if LOCALIZED_SYMBOLOGY_NAMES.contains(&code.symbology.as_str()) { tr(&code.symbology) } else { code.symbology.clone() }
}

/// Copies a lone code's value as the panel opens (never a secret). The index of the copied code.
pub fn copy_single(codes: &[ScannedCode]) -> Option<usize> {
    let [code] = codes else { return None };
    let content = code.content();
    let value = content.primary_value().filter(|_| !content.is_secret())?;
    write_text(&value, false).then_some(0)
}

/// Puts text on the clipboard; secrets are copied concealed.
pub fn write_text(text: &str, concealed: bool) -> bool { clicke_mac::text_pasteboard::write_text(text, concealed) }

/// "^[%lld Code](inflect: true)": "1 Code", "3 Codes" ("3 codes" in French).
pub fn inflected(key: &str, count: usize) -> String {
    let template = tr(key);
    let inner = template.strip_prefix("^[").and_then(|t| t.strip_suffix("](inflect: true)")).unwrap_or(&template);
    let mut out = trf(inner, &[&count]);
    if count != 1 && !out.ends_with('s') {
        out.push('s');
    }
    out
}

// MARK: - Panel

/// The codes panel's content.
#[derive(Clone, Debug, PartialEq)]
pub struct CodesPanel {
    pub codes: Vec<ScannedCode>,
    /// The code copied as the panel opened: its Copy button starts as "Copied".
    pub copied_initially: Option<usize>,
    /// Secrets shown: (code, detail row).
    pub revealed: BTreeSet<(usize, usize)>,
}

impl CodesPanel {
    pub fn new(codes: Vec<ScannedCode>, copied_initially: Option<usize>) -> CodesPanel {
        CodesPanel { codes, copied_initially, revealed: BTreeSet::new() }
    }

    /// The symbology of a lone code, or "3 Codes".
    pub fn subtitle(&self) -> String {
        match self.codes.as_slice() {
            [code] => symbology(code),
            codes => inflected("^[%lld Code](inflect: true)", codes.len()),
        }
    }

    /// The key of the Copy button that starts as "Copied".
    pub fn initially_copied_key(&self) -> Option<String> {
        let index = self.copied_initially?;
        let code = self.codes.get(index)?;
        let content = code.content();
        let position = content.actions(&code.payload).iter().position(|a| matches!(a, CodeAction::Copy { is_primary: true, .. }))?;
        Some(action_key(index, position))
    }
}

fn action_key(code: usize, action: usize) -> String { format!("code-{code}-action-{action}") }

pub fn body(p: &PanelOverlay, panel: &CodesPanel, k: &Kit) -> El {
    let mut list = col().key("codes-list").w_full().px(16.0).py(14.0).gap(12.0);
    for (index, code) in panel.codes.iter().enumerate() {
        list = list.child(code_row(p, panel, index, code, k));
    }
    col().key("codes-scroll").w_full().grow(1.0).shrink().scroll(ScrollSpec::default()).child(list)
}

/// "[symbol] Wi-Fi Network        QR Code", its details, a note and its buttons.
fn code_row(p: &PanelOverlay, panel: &CodesPanel, index: usize, code: &ScannedCode, k: &Kit) -> El {
    let content = code.content();
    let details = content.details(&code.payload);
    let header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(glyphs::for_symbol(content.symbol()), 16.0).color(k.c.icon_base))
        .child(text(tr(content.title())).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().truncate())
        .child(text(symbology(code)).font(float::mono(11.0)).color(k.c.text_faint));
    let mut card = col()
        .key(format!("code-{index}"))
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(k.radius.md)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .child(header);
    for (row_index, detail) in details.rows.iter().enumerate() {
        card = card.child(detail_row(panel, index, row_index, detail, k));
    }
    if let Some(note) = details.note {
        card = card.child(text(tr(note)).font(k.ty.text_xsmall).color(k.c.text_muted).wrap());
    }
    let actions = content.actions(&code.payload);
    let mut buttons = row().w_full().gap(8.0).child(el().grow(1.0));
    for (position, action) in actions.into_iter().enumerate() {
        buttons = buttons.child(action_button(p, index, position, action, k));
    }
    card.child(buttons)
}

fn detail_row(panel: &CodesPanel, code: usize, row_index: usize, detail: &DetailRow, k: &Kit) -> El {
    let body = k.ty.text_small;
    let ink = k.c.text_base;
    let value = match &detail.value {
        DetailValue::Text(s) => text(s).font(body).color(ink).selectable(true).wrap().max_lines(4),
        DetailValue::Localized(key) => text(tr(key)).font(body).color(ink),
        DetailValue::Monospaced(s) => text(s).font(k.ty.mono).color(ink).selectable(true).wrap(),
        DetailValue::Notes(s) => text(s).font(body).color(ink).wrap().max_lines(3),
        DetailValue::Date { date, all_day } => text(clicke_mac::dates::format_event_date(date, *all_day)).font(body).color(ink),
        DetailValue::Hidden(secret) => hidden_value(panel, code, row_index, secret, k),
    };
    match detail.label {
        None => value.w_full(),
        Some(label) => row()
            .w_full()
            .gap(8.0)
            .child(text(tr(label)).font(body).color(k.c.text_muted).w(110.0))
            .child(el().grow(1.0).shrink().child(value)),
    }
}

/// "••••••••  Show", or the secret in monospace with "Hide".
fn hidden_value(panel: &CodesPanel, code: usize, row_index: usize, secret: &str, k: &Kit) -> El {
    let revealed = panel.revealed.contains(&(code, row_index));
    let shown = if revealed { text(secret).selectable(true).label(secret) } else { text("••••••••").label(tr("Hidden")) };
    let toggle = text(if revealed { tr("Hide") } else { tr("Show") })
        .key(format!("code-{code}-reveal-{row_index}"))
        .font(k.ty.text_small_medium)
        .color(k.c.text_accent)
        .hit()
        .on_press(move |p: &mut PanelOverlay, _: &mut Tx| {
            if let Some(super::panels::PanelContent::Codes(panel)) = &mut p.content {
                let key = (code, row_index);
                if !panel.revealed.remove(&key) {
                    panel.revealed.insert(key);
                }
            }
        });
    row().w_full().gap(8.0).child(shown.font(k.ty.mono).color(k.c.text_base).grow(1.0).shrink().wrap()).child(toggle)
}

fn action_button(p: &PanelOverlay, code: usize, position: usize, action: CodeAction, k: &Kit) -> El {
    let key = action_key(code, position);
    match action {
        CodeAction::Copy { title, text, concealed, .. } => copy_button(p, key, &tr(title), text, concealed, k),
        CodeAction::Open { title, url, help } => button(k, &tr(title), None, false)
            .on_press(move |_: &mut PanelOverlay, _: &mut Tx| {
                clicke_mac::handoff::open(&url);
            })
            .build(k)
            .key(key)
            .help(help.unwrap_or_default()),
        CodeAction::ShowInMaps { title, query } => button(k, &tr(title), None, false)
            .on_press(move |_: &mut PanelOverlay, _: &mut Tx| {
                clicke_mac::handoff::show_in_maps(&query);
            })
            .build(k)
            .key(key),
        CodeAction::AddToContacts { title, vcf } => button(k, &tr(title), None, false)
            .on_press(move |_: &mut PanelOverlay, _: &mut Tx| {
                let vcf = vcf.clone();
                let _ = rune::task::spawn("tool-contacts", move || {
                    let _ = clicke_mac::handoff::add_to_contacts(&vcf);
                });
            })
            .build(k)
            .key(key),
        CodeAction::AddToCalendar { title, event } => button(k, &tr(title), None, false)
            .on_press(move |_: &mut PanelOverlay, _: &mut Tx| {
                let event = event.clone();
                let untitled = tr("Event");
                let _ = rune::task::spawn("tool-calendar", move || {
                    let _ = clicke_mac::handoff::add_to_calendar(&event, &untitled);
                });
            })
            .build(k)
            .key(key),
    }
}

/// A button that copies `text` and reads "Copied" with a checkmark for 2 s. Secrets are copied
/// concealed.
fn copy_button(p: &PanelOverlay, key: String, title: &str, text: String, concealed: bool, k: &Kit) -> El {
    let copied = p.copied.as_deref() == Some(key.as_str());
    let label = if copied { tr("Copied") } else { title.to_string() };
    let pressed_key = key.clone();
    button(k, &label, copied.then_some("checkmark"), false)
        .on_press(move |p: &mut PanelOverlay, tx: &mut Tx| {
            copy_and_confirm(p, &pressed_key, &text, concealed, tx);
        })
        .build(k)
        .key(key)
        .label(label)
}

fn copy_and_confirm(p: &mut PanelOverlay, key: &str, text: &str, concealed: bool, tx: &mut Tx) {
    if write_text(text, concealed) {
        p.confirm_copy(key);
        tx.announce(tr("Copied"), LiveRegion::Polite);
    } else {
        p.send(|s, tx| super::hud::show_message(s, tr("Couldn’t Copy the Text"), "exclamationmark.triangle.fill", true, tx));
    }
}

pub fn footer_for(p: &PanelOverlay, panel: &CodesPanel, k: &Kit) -> El {
    let mut buttons = Vec::new();
    if panel.codes.len() > 1 {
        let all = copy_all_text(&panel.codes);
        let key = "codes-copy-all".to_string();
        let copied = p.copied.as_deref() == Some(key.as_str());
        let label = if copied { tr("Copied") } else { tr("Copy All") };
        let mut b = button(k, &label, copied.then_some("checkmark"), false);
        match all {
            Some(all) => {
                let pressed_key = key.clone();
                b = b.on_press(move |p: &mut PanelOverlay, tx: &mut Tx| copy_and_confirm(p, &pressed_key, &all, false, tx));
            }
            None => b = b.disabled(true),
        }
        buttons.push(b.build(k).key(key).help(tr("Copies every code except passwords and other secrets")));
    }
    footer(k, buttons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clicke_core::text::Rect;

    fn code(payload: &str) -> ScannedCode {
        ScannedCode { symbology: "QR Code".into(), payload: payload.into(), rect: Rect::new(0.0, 0.0, 10.0, 10.0), confidence: 1.0 }
    }

    #[test]
    fn codes_are_counted_with_their_plural() {
        assert_eq!(inflected("^[%lld Code](inflect: true)", 1), "1 Code");
        assert_eq!(inflected("^[%lld Code](inflect: true)", 3), "3 Codes");
        assert_eq!(CodesPanel::new(vec![code("a"), code("b")], None).subtitle(), "2 Codes");
        assert_eq!(CodesPanel::new(vec![code("a")], None).subtitle(), "QR Code");
    }

    #[test]
    fn a_lone_links_summary_names_where_it_goes() {
        let url = Url::parse("https://www.apple.com/fr/iphone/").expect("url");
        let summary = link_summary(&url, false);
        assert_eq!(summary.title, "www.apple.com");
        assert_eq!(summary.symbol, "link");
        assert_eq!(summary.actions.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Open Link", "Copy"]);
        assert_eq!(summary.actions[1].action, Action::CopyLink { text: "https://www.apple.com/fr/iphone/".into(), secret: false });
    }

    #[test]
    fn the_primary_copy_button_starts_copied() {
        let panel = CodesPanel::new(vec![code("tel:+33612345678")], Some(0));
        // "Call", then "Copy" (the number), which starts copied.
        assert_eq!(panel.initially_copied_key().as_deref(), Some("code-0-action-1"));
        assert_eq!(CodesPanel::new(vec![code("hello")], None).initially_copied_key(), None);
    }
}
