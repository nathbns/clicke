//! The tools' HUD: a small floating bar (OpenCode's panel) at the bottom of the screen under the
//! pointer. It's the one place for tool feedback:
//! - a run's progress, with Cancel (Esc also cancels while the bar shows it);
//! - its result: "Copied 12 Words", a chip per format to copy another one, "Show All";
//! - a summary with action chips (a link and its "Open Link");
//! - short messages and errors ("No Text Found", "Take a Screenshot First").
//!
//! Results dismiss themselves (2 s for a message, 4 s for an error or a confirmation, 6 s with
//! controls), paused while hovered. The bar never activates Clické nor takes the keyboard, and
//! stays out of captures. It fades in and out (0.2 s).

use std::time::{Duration, Instant};

use clicke_core::tools::presentation::{MINIMUM_REMAINING, TextResult, display_duration};
use rune::{
    AppHandle, ContentSizing, Cx, DisplayTarget, El, KeyPolicy, LiveRegion, OverlayHandle, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec,
    ScreenEdge, Shortcut, ShortcutId, Tx, col, el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as oc;

use super::glyphs;
use super::results::{ChipKind, HudResult, Summary, copied_title, copy_failed_title};
use crate::app::Clicke;
use crate::i18n::tr;
use crate::ui::overlay as float;

const FADE: Duration = Duration::from_millis(200);
const BOTTOM_MARGIN: f32 = 24.0;
/// Width of the title and detail column.
const TEXT_COLUMN: f32 = 320.0;

/// What the bar shows, in the app's state.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Progress { job: u64, title: String, message: Option<String> },
    /// The tool already copied: confirms it.
    Copied(String),
    Text { result: TextResult, tool_title: String, tool_symbol: &'static str, copied: Option<usize>, failed: bool },
    Summary(Summary),
    Message { title: String, symbol: &'static str, is_error: bool },
}

/// The bar's controller, in `Clicke::tools`.
#[derive(Default)]
pub struct Hud {
    pub(super) overlay: Option<OverlayHandle<HudOverlay>>,
    pub content: Option<Content>,
    /// Display time left for the shown result; `None` while it stays until closed.
    remaining: Option<Duration>,
    timer_started: Option<Instant>,
    /// Incremented when a timer starts or stops, so a late one does nothing.
    timer_token: u64,
    hovered: bool,
    visible: bool,
    /// Runs whose progress was shown and that are still running, latest last.
    progress_jobs: Vec<u64>,
    escape: Option<ShortcutId>,
}

/// The overlay's own state: what to draw, and the app to send clicks to.
#[derive(Clone, Default)]
pub struct HudOverlay {
    pub view: Option<HudView>,
    pub app: Option<AppHandle<Clicke>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HudView {
    Progress { title: String, message: Option<String> },
    Result(HudResult),
}

impl HudOverlay {
    /// Runs `f` on the app's state (clicks, hover).
    fn send(&self, f: impl FnOnce(&mut Clicke, &mut Tx) + Send + 'static) {
        if let Some(app) = &self.app {
            app.update(f);
        }
    }
}

/// The bar's overlay spec, registered at launch.
pub fn spec() -> OverlaySpec<HudOverlay> {
    OverlaySpec::new("Tool HUD", (420.0, 92.0), view)
        .options(OverlayOptions {
            placement: Some(placement()),
            display: DisplayTarget::UnderPointer,
            keys: KeyPolicy::None,
            input: OverlayInput::Regions,
            exclude_from_capture: true,
            ..Default::default()
        })
        .sizing(ContentSizing::Fit)
        .max_size((1000.0, 200.0))
        .scenes(super::demo::HUD_SCENES)
}

/// Bottom of the screen, clear of the Dock.
fn placement() -> OverlayPlacement {
    let dock = rune::displays()
        .iter()
        .map(|d| {
            let ((_, y), (_, h)) = d.work_area();
            (d.position.1 + d.size.1 as i32 - (y + h as i32)).max(0) as f32
        })
        .fold(0.0, f32::max);
    OverlayPlacement::Edge { edge: ScreenEdge::Bottom, margin: BOTTOM_MARGIN + dock, align: rune::Align::Center, inset: 0.0 }
}

// MARK: - Showing

pub fn show_progress(s: &mut Clicke, job: u64, title: String, tx: &mut Tx) {
    let hud = &mut s.tools.hud;
    hud.progress_jobs.retain(|j| *j != job);
    hud.progress_jobs.push(job);
    display(s, Content::Progress { job, title, message: None }, tx);
}

/// The run ended: show another run still in progress, or hide.
pub fn hide_progress(s: &mut Clicke, job: u64, tx: &mut Tx) {
    s.tools.hud.progress_jobs.retain(|j| *j != job);
    if matches!(s.tools.hud.content, Some(Content::Progress { job: shown, .. }) if shown == job) {
        show_next_progress_or_hide(s, tx);
    }
}

/// A short message, no chips. Errors use the error appearance and stay longer.
pub fn show_message(s: &mut Clicke, title: String, symbol: &'static str, is_error: bool, tx: &mut Tx) {
    display(s, Content::Message { title, symbol, is_error }, tx);
}

pub fn show_copied(s: &mut Clicke, summary: String, tx: &mut Tx) { display(s, Content::Copied(summary), tx); }

pub fn show_summary(s: &mut Clicke, summary: Summary, tx: &mut Tx) { display(s, Content::Summary(summary), tx); }

pub fn show_text(s: &mut Clicke, result: TextResult, tool_title: String, tool_symbol: &'static str, copied: Option<usize>, failed: bool, tx: &mut Tx) {
    display(s, Content::Text { result, tool_title, tool_symbol, copied, failed }, tx);
}

/// What the overlay draws for `content`.
pub fn view_for(content: &Content) -> HudView {
    match content {
        Content::Progress { title, message, .. } => HudView::Progress { title: title.clone(), message: message.clone() },
        Content::Copied(summary) => HudView::Result(HudResult::new("checkmark.circle.fill", summary.clone())),
        Content::Text { result, tool_symbol, copied, failed, .. } => HudView::Result(HudResult::text(result, tool_symbol, *copied, *failed)),
        Content::Summary(summary) => HudView::Result(HudResult::summary(summary)),
        Content::Message { title, symbol, is_error } => HudView::Result(HudResult::message(title.clone(), symbol, *is_error)),
    }
}

fn announcement(content: &Content) -> Option<String> {
    match content {
        Content::Progress { .. } => None,
        Content::Copied(title) | Content::Message { title, .. } => Some(title.clone()),
        Content::Summary(summary) => Some(summary.title.clone()),
        Content::Text { result, copied, failed, .. } => Some(if *failed {
            copy_failed_title()
        } else if copied.is_some() {
            copied_title(result)
        } else {
            result.title.clone()
        }),
    }
}

fn display(s: &mut Clicke, content: Content, tx: &mut Tx) {
    let view = view_for(&content);
    let announce = announcement(&content);
    let is_progress = matches!(content, Content::Progress { .. });
    let is_message = matches!(content, Content::Message { .. });
    s.tools.hud.content = Some(content);
    stop_timer(&mut s.tools.hud);
    if let Some(overlay) = &s.tools.hud.overlay {
        overlay.update(move |h, tx| {
            h.view = Some(view);
            if let Some(text) = announce {
                tx.announce(text, LiveRegion::Polite);
            }
        });
        if !s.tools.hud.visible {
            overlay.set_placement(Some(placement()));
            overlay.fade_in(FADE);
        }
        s.tools.hud.visible = true;
    }
    if is_progress {
        s.tools.hud.remaining = None;
        // Esc cancels only a run whose progress the user can see.
        watch_escape(s, true);
    } else {
        watch_escape(s, false);
        let duration = match view_for_current(s) {
            Some(HudView::Result(result)) => {
                display_duration(result.has_controls(), is_message, result.is_error, tx.assistive_technology())
            }
            _ => None,
        };
        s.tools.hud.remaining = duration;
        start_timer(s);
    }
}

fn view_for_current(s: &Clicke) -> Option<HudView> { s.tools.hud.content.as_ref().map(view_for) }

fn show_next_progress_or_hide(s: &mut Clicke, tx: &mut Tx) {
    let running: Vec<u64> = s.tools.hud.progress_jobs.iter().copied().filter(|j| s.tools.jobs.contains_key(j)).collect();
    s.tools.hud.progress_jobs = running;
    match s.tools.hud.progress_jobs.last().copied() {
        Some(job) => {
            let title = s.tools.jobs.get(&job).map(|j| j.title.clone()).unwrap_or_default();
            display(s, Content::Progress { job, title, message: None }, tx);
        }
        None => hide(s),
    }
}

/// Closes a result (Close, a chip that runs an action, the timer).
pub fn dismiss_result(s: &mut Clicke, tx: &mut Tx) {
    if matches!(s.tools.hud.content, Some(Content::Progress { .. }) | None) {
        return;
    }
    show_next_progress_or_hide(s, tx);
}

fn hide(s: &mut Clicke) {
    watch_escape(s, false);
    let hud = &mut s.tools.hud;
    stop_timer(hud);
    hud.content = None;
    // No "exited" event comes once the bar is gone.
    hud.hovered = false;
    if hud.visible && let Some(overlay) = &hud.overlay {
        overlay.fade_out(FADE);
    }
    hud.visible = false;
}

// MARK: - Controls

/// Cancel, or Esc while a run's progress shows.
pub fn cancel_shown(s: &mut Clicke, _tx: &mut Tx) {
    if let Some(Content::Progress { job, .. }) = s.tools.hud.content
        && let Some(running) = s.tools.jobs.get(&job)
    {
        running.cancel.cancel();
    }
}

fn chip_pressed(s: &mut Clicke, kind: ChipKind, tx: &mut Tx) {
    match (kind, s.tools.hud.content.clone()) {
        (ChipKind::Copy(index), Some(Content::Text { result, tool_title, tool_symbol, .. })) => {
            let Some(copied) = result.representations().get(index).map(|r| super::engine::copy(r)) else { return };
            display(s, Content::Text { result, tool_title, tool_symbol, copied: copied.then_some(index), failed: !copied }, tx);
        }
        (ChipKind::Action(index), Some(Content::Summary(summary))) => {
            let Some(action) = summary.actions.get(index).cloned() else { return };
            dismiss_result(s, tx);
            super::engine::perform(s, action.action, tx);
        }
        _ => {}
    }
}

fn show_all(s: &mut Clicke, tx: &mut Tx) {
    let Some(Content::Text { result, tool_title, copied, .. }) = s.tools.hud.content.clone() else { return };
    dismiss_result(s, tx);
    super::panels::show_text(s, result, tool_title, copied.unwrap_or(0));
}

fn hover_changed(s: &mut Clicke, hovered: bool) {
    s.tools.hud.hovered = hovered;
    if hovered {
        let hud = &mut s.tools.hud;
        if let (Some(started), Some(remaining)) = (hud.timer_started, hud.remaining) {
            hud.remaining = Some(remaining.saturating_sub(started.elapsed()).max(MINIMUM_REMAINING));
        }
        stop_timer(hud);
    } else {
        start_timer(s);
    }
}

// MARK: - Auto-dismiss

fn start_timer(s: &mut Clicke) {
    let hud = &mut s.tools.hud;
    let Some(duration) = hud.remaining else { return };
    if hud.hovered || hud.timer_started.is_some() || matches!(hud.content, Some(Content::Progress { .. }) | None) {
        return;
    }
    hud.timer_token += 1;
    hud.timer_started = Some(Instant::now());
    let token = hud.timer_token;
    let Some(app) = s.handle.clone() else { return };
    let _ = rune::task::spawn_after("tool-hud-timer", duration, move || {
        app.update(move |s, tx| {
            if s.tools.hud.timer_token == token && s.tools.hud.timer_started.is_some() {
                s.tools.hud.timer_started = None;
                dismiss_result(s, tx);
            }
        });
    });
}

fn stop_timer(hud: &mut Hud) {
    hud.timer_token += 1;
    hud.timer_started = None;
}

/// Esc as a global shortcut, only while a run's progress shows (Clické doesn't have the
/// keyboard then: the user is in another app).
fn watch_escape(s: &mut Clicke, on: bool) {
    let Some(handle) = s.handle.clone() else { return };
    match (on, s.tools.hud.escape) {
        (true, None) => {
            if let Ok(shortcut) = "escape".parse::<Shortcut>() {
                s.tools.hud.escape = handle.register_shortcut(shortcut, cancel_shown).ok();
            }
        }
        (false, Some(id)) => {
            let _ = handle.unregister_shortcut(id);
            s.tools.hud.escape = None;
        }
        _ => {}
    }
}

// MARK: - View

fn view(h: &HudOverlay, cx: &mut Cx<HudOverlay>) -> El {
    let k = crate::ui::kit(cx);
    let Some(content) = &h.view else { return el().key("hud-empty").size(1.0, 1.0) };
    let children: Vec<El> = match content {
        HudView::Progress { title, message } => progress(title, message.as_deref(), &k),
        HudView::Result(result) => result_view(result, &k),
    };
    let bar = float::panel(&k, row().key("hud-bar").min_h(44.0).pl(12.0).pr(8.0).py(8.0).gap(10.0).center_y())
        .hit()
        .label(tr("Tool status"))
        .on_hover_change(|h: &mut HudOverlay, hovered: bool, _: &mut Tx| h.send(move |s, _| hover_changed(s, hovered)))
        .children(children);
    // Room for the shadow.
    el().key("hud").padding(12.0).child(bar)
}

fn progress(title: &str, message: Option<&str>, k: &Kit) -> Vec<El> {
    let spinner = rune_kit::Spinner::new().size(16.0).essential(true).color(k.c.icon_muted).build(k).label(tr("In Progress"));
    let texts = col()
        .gap(1.0)
        .max_w(280.0)
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).truncate())
        .children(message.filter(|m| !m.is_empty()).map(|m| text(m).font(k.ty.small).color(k.c.text_muted).truncate()));
    let cancel = chip(k, &tr("Cancel"), None, false)
        .on_press(|h: &mut HudOverlay, _: &mut Tx| h.send(cancel_shown))
        .build(k)
        .key("hud-cancel")
        .help(tr("Cancel (Esc)"));
    vec![spinner, texts, cancel]
}

fn result_view(result: &HudResult, k: &Kit) -> Vec<El> {
    let symbol_color = if result.is_error { k.c.danger.fg } else { k.c.icon_base };
    let mut items = vec![icon(glyphs::for_symbol(result.symbol), 16.0).color(symbol_color)];
    let mut title = row().gap(6.0).center_y().child(text(&result.title).font(k.ty.ui_medium).color(k.c.text_base).truncate());
    if result.is_ai_generated {
        title = title.child(
            text(tr("AI"))
                .font(float::mono_medium(10.0))
                .color(k.c.text_muted)
                .px(4.0)
                .py(1.0)
                .radius(k.radius.sm)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .help(tr("Generated by AI. It may contain errors.")),
        );
    }
    let detail = result.detail.as_ref().map(|d| {
        let t = text(d).font(k.ty.small).color(k.c.text_muted);
        t.wrap().max_lines(result.detail_line_limit.max(1))
    });
    // Long text gets the column's full width so it wraps instead of growing the bar.
    let long = result.title.chars().count() > 44 || result.detail.as_ref().is_some_and(|d| d.chars().count() > 52);
    let column = col().gap(2.0).max_w(TEXT_COLUMN).child(title).children(detail);
    items.push(if long { column.w(TEXT_COLUMN) } else { column });
    if !result.chips.is_empty() {
        items.push(row().gap(4.0).children(result.chips.iter().map(|c| {
            let kind = c.kind;
            let symbol = if c.is_copied { Some("checkmark") } else { c.symbol };
            let mut chip_el = chip(k, &c.label, symbol, c.is_copied)
                .on_press(move |h: &mut HudOverlay, _: &mut Tx| h.send(move |s, tx| chip_pressed(s, kind, tx)))
                .build(k)
                .key(format!("hud-chip-{}", c.label));
            if let Some(help) = &c.help {
                chip_el = chip_el.help(help.clone()).label(help.clone());
            }
            chip_el
        })));
    }
    if result.can_show_all {
        items.push(chip(k, &tr("Show All"), None, false).on_press(|h: &mut HudOverlay, _: &mut Tx| h.send(show_all)).build(k).key("hud-show-all"));
    }
    items.push(
        IconButton::new(&oc::CLOSE)
            .variant(IconButtonVariant::GhostMuted)
            .control_size(ControlSize::Regular)
            .on_press(|h: &mut HudOverlay, _: &mut Tx| h.send(dismiss_result))
            .build(k)
            .key("hud-close")
            .help(tr("Close"))
            .label(tr("Close")),
    );
    items
}

/// A small kit button: a label, with a symbol when given; the chosen one on the raised layer
/// with a strong hairline.
fn chip(k: &Kit, label: &str, symbol: Option<&'static str>, selected: bool) -> Button {
    let mut button = Button::new(label).variant(ButtonVariant::Neutral).control_size(ControlSize::Regular);
    if let Some(sym) = symbol {
        button = button.icon(glyphs::for_symbol(sym));
    }
    if selected {
        let (fill, edge) = (k.c.layer_02, k.c.border_strong);
        button = button.skin_with(move |s| s.fill(fill).ring(Some((1.0, edge))).shadows(Vec::new()));
    }
    button
}
