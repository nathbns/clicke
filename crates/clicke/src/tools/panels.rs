//! The tools' result panels: long text ("Show All", text that doesn't fit the bar) and scanned
//! codes. One floating panel (OpenCode's), near the top of the screen under the pointer. It takes the
//! keyboard when it opens (Esc or ⌘W closes, Return copies), stays out of captures (it can show a
//! Wi-Fi password), and releases its content as soon as it closes.

use std::time::Duration;

use clicke_core::codes::ScannedCode;
use clicke_core::tools::presentation::TextResult;
use rune::{
    AppHandle, Cx, DisplayTarget, El, Key, KeyEvent, KeyPolicy, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, ScreenEdge, ScrollSpec, Tx,
    col, el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as oc;

use super::codes::{self, CodesPanel};
use super::glyphs;
use crate::app::Clicke;
use crate::i18n::tr;
use crate::ui::overlay as float;

const FADE: Duration = Duration::from_millis(150);
/// Room around the panel for its shadow.
const MARGIN: f32 = 24.0;
pub const TEXT_SIZE: (f32, f32) = (560.0, 420.0);

/// What the panel shows.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelContent {
    Text(TextPanel),
    Codes(CodesPanel),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextPanel {
    pub result: TextResult,
    /// The tool's title, without its ellipsis.
    pub title: String,
    pub selection: usize,
}

impl TextPanel {
    pub fn new(result: TextResult, title: String, selection: usize) -> TextPanel {
        let selection = if selection < result.representations().len() { selection } else { 0 };
        TextPanel { result, title, selection }
    }

    /// The representation shown and copied.
    pub fn current(&self) -> &clicke_core::tools::presentation::Representation {
        self.result.representations().get(self.selection).copied().unwrap_or(&self.result.primary)
    }
}

/// The overlay's state.
#[derive(Clone, Default)]
pub struct PanelOverlay {
    pub content: Option<PanelContent>,
    /// "Copied" shows on the Copy button (or a code's button) for 2 s.
    pub copied: Option<String>,
    copied_token: u64,
    pub app: Option<AppHandle<Clicke>>,
}

impl PanelOverlay {
    pub fn new(app: AppHandle<Clicke>) -> PanelOverlay { PanelOverlay { app: Some(app), ..PanelOverlay::default() } }

    pub(super) fn send(&self, f: impl FnOnce(&mut Clicke, &mut Tx) + Send + 'static) {
        if let Some(app) = &self.app {
            app.update(f);
        }
    }

    /// Shows "Copied" on the control `key` for 2 s.
    pub(super) fn confirm_copy(&mut self, key: &str) {
        self.copied = Some(key.to_string());
        self.copied_token += 1;
        let token = self.copied_token;
        self.send(move |s, _| {
            let Some(overlay) = s.tools.panel.clone() else { return };
            let _ = rune::task::spawn_after("tool-panel-copied", Duration::from_secs(2), move || {
                overlay.update(move |p, _| {
                    if p.copied_token == token {
                        p.copied = None;
                    }
                });
            });
        });
    }
}

pub fn spec() -> OverlaySpec<PanelOverlay> {
    OverlaySpec::new("Tool Panel", (TEXT_SIZE.0 + 2.0 * MARGIN, TEXT_SIZE.1 + 2.0 * MARGIN), view)
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: 96.0, align: rune::Align::Center, inset: 0.0 }),
            display: DisplayTarget::UnderPointer,
            keys: KeyPolicy::OnDemand,
            input: OverlayInput::Regions,
            exclude_from_capture: true,
            ..Default::default()
        })
        .on_key(on_key)
        .scenes(super::demo::PANEL_SCENES)
}

/// Opens the text panel on `result`, with the representation `selection` shown.
pub fn show_text(s: &mut Clicke, result: TextResult, title: String, selection: usize) {
    show(s, PanelContent::Text(TextPanel::new(result, title, selection)), TEXT_SIZE);
}

/// Opens the codes panel (480 wide, taller with more codes).
pub fn show_codes(s: &mut Clicke, codes: Vec<ScannedCode>, copied: Option<usize>) {
    let height = (140.0 + 92.0 * codes.len() as f32).min(560.0);
    show(s, PanelContent::Codes(CodesPanel::new(codes, copied)), (480.0, height));
}

fn show(s: &mut Clicke, content: PanelContent, size: (f32, f32)) {
    let Some(overlay) = s.tools.panel.clone() else { return };
    overlay.update(move |p, _| {
        let copied = match &content {
            PanelContent::Codes(panel) => panel.initially_copied_key(),
            PanelContent::Text(_) => None,
        };
        p.content = Some(content);
        p.copied = None;
        if let Some(key) = copied {
            p.confirm_copy(&key);
        }
    });
    overlay.resize((size.0 + 2.0 * MARGIN, size.1 + 2.0 * MARGIN));
    overlay.fade_in(FADE);
    overlay.request_keys();
}

/// Closes the panel and forgets its content (recognized text, secrets).
pub fn close(s: &mut Clicke, _tx: &mut Tx) {
    let Some(overlay) = s.tools.panel.clone() else { return };
    overlay.release_keys();
    overlay.fade_out(FADE);
    overlay.after_hidden(|p, _| {
        p.content = None;
        p.copied = None;
    });
}

fn on_key(p: &mut PanelOverlay, key: &KeyEvent, tx: &mut Tx) -> bool {
    match &key.key {
        Key::Escape => {
            p.send(close);
            true
        }
        _ if key.is_command('w') => {
            p.send(close);
            true
        }
        Key::Enter if matches!(p.content, Some(PanelContent::Text(_))) => {
            copy_text(p, tx);
            true
        }
        _ => false,
    }
}

fn copy_text(p: &mut PanelOverlay, _tx: &mut Tx) {
    let Some(PanelContent::Text(panel)) = &p.content else { return };
    if super::engine::copy(panel.current()) {
        p.confirm_copy("panel-copy");
    } else {
        p.send(|s, tx| super::hud::show_message(s, tr("Couldn’t Copy the Text"), "exclamationmark.triangle.fill", true, tx));
    }
}

// MARK: - View

fn view(p: &PanelOverlay, cx: &mut Cx<PanelOverlay>) -> El {
    let k = crate::ui::kit(cx);
    let Some(content) = &p.content else { return el().key("panel-empty").size(1.0, 1.0) };
    let (title, subtitle, body, footer) = match content {
        PanelContent::Text(panel) => (panel.title.clone(), panel.result.title.clone(), text_body(panel, &k), text_footer(p, &k)),
        PanelContent::Codes(panel) => (tr("Scan QR Code"), panel.subtitle(), codes::body(p, panel, &k), codes::footer_for(p, panel, &k)),
    };
    let header = row()
        .key("panel-header")
        .w_full()
        .pl(16.0)
        .pr(12.0)
        .pt(12.0)
        .pb(10.0)
        .gap(10.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .gap(2.0)
                .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).truncate())
                .children((!subtitle.is_empty()).then(|| text(subtitle).font(k.ty.small).color(k.c.text_muted).truncate())),
        )
        .child(
            IconButton::new(&oc::CLOSE)
                .variant(IconButtonVariant::GhostMuted)
                .control_size(ControlSize::Regular)
                .on_press(|p: &mut PanelOverlay, _: &mut Tx| p.send(close))
                .build(&k)
                .key("panel-close")
                .help(tr("Close"))
                .label(tr("Close")),
        );
    let card = float::panel(&k, col().key("panel-card").w_full().h_full().clip_rounded(float::RADIUS))
        .hit()
        .child(header)
        .child(divider(&k))
        .child(body)
        .child(divider(&k))
        .child(footer);
    el().key("panel").w_full().h_full().padding(MARGIN).child(card)
}

pub(super) fn divider(k: &Kit) -> El { float::hrule(k) }

fn text_body(panel: &TextPanel, k: &Kit) -> El {
    let current = panel.current();
    let mono = current.format.uses_monospaced_font();
    let labels: Vec<String> = panel.result.representations().iter().map(|r| r.label.clone()).collect();
    let picker = (labels.len() > 1).then(|| {
        row().key("panel-formats").w_full().px(16.0).pt(12.0).child(
            rune_kit::SegmentedControl::new(&labels, Some(panel.selection))
                .label(tr("Format"))
                .fit()
                .on_pick(|p: &mut PanelOverlay, index: usize, _: &mut Tx| {
                    if let Some(PanelContent::Text(panel)) = &mut p.content {
                        panel.selection = index;
                        p.copied = None;
                    }
                })
                .build(k),
        )
    });
    let style = if mono { k.ty.mono } else { k.ty.text_small };
    let ai = panel.result.is_ai_generated.then(|| {
        text(tr("Generated by AI")).font(k.ty.small_medium).color(k.c.text_muted).help(tr("Generated by AI. It may contain errors.")).px(16.0).pt(8.0)
    });
    col()
        .key("panel-body")
        .w_full()
        .grow(1.0)
        .shrink()
        .children(picker)
        .children(ai)
        .child(
            col()
                .key("panel-text-scroll")
                .w_full()
                .grow(1.0)
                .shrink()
                .scroll(ScrollSpec::default())
                .child(
                    text(&current.text)
                        .key("panel-text")
                        .font(style)
                        .color(k.c.text_base)
                        .wrap()
                        .selectable(true)
                        .selection_color(k.selection())
                        .w_full()
                        .px(16.0)
                        .py(12.0),
                ),
        )
}

fn text_footer(p: &PanelOverlay, k: &Kit) -> El {
    let copied = p.copied.as_deref() == Some("panel-copy");
    footer(k, vec![
        button(k, &tr("Close"), None, false).on_press(|p: &mut PanelOverlay, _: &mut Tx| p.send(close)).build(k).key("panel-footer-close"),
        button(k, &if copied { tr("Copied") } else { tr("Copy") }, copied.then_some("checkmark"), true)
            .on_press(|p: &mut PanelOverlay, tx: &mut Tx| copy_text(p, tx))
            .build(k)
            .key("panel-copy"),
    ])
}

/// "Processed on this Mac" on the left, the buttons on the right.
pub(super) fn footer(k: &Kit, buttons: Vec<El>) -> El {
    row()
        .key("panel-footer")
        .w_full()
        .min_h(48.0)
        .px(16.0)
        .py(10.0)
        .gap(8.0)
        .center_y()
        .child(icon(&oc::LOCK, 12.0).color(k.c.icon_muted))
        .child(text(tr("Processed on this Mac")).font(k.ty.small).color(k.c.text_muted))
        .child(el().grow(1.0))
        .children(buttons)
}

/// A kit button of the panel; `primary` is the default action (OpenCode's submit fill).
pub(super) fn button(_k: &Kit, label: &str, symbol: Option<&'static str>, primary: bool) -> Button {
    let mut b = Button::new(label).variant(if primary { ButtonVariant::Submit } else { ButtonVariant::Neutral }).control_size(ControlSize::Large);
    if let Some(sym) = symbol {
        b = b.icon(glyphs::for_symbol(sym));
    }
    b
}
