//! Short messages ("Copied to Clipboard"): a floating panel at the top of the screen under the
//! pointer, gone after 1.6 s (4 s for an error), as the Swift `ToastManager` and `ToastView`.
//! A new toast replaces the one on screen. Click-through, on every Space, never in captures.
//!
//! The notch island will show them its own way: [`show`] asks it first (one hook point).

use std::time::Duration;

use rune::{
    App, ContentSizing, Cx, DisplayTarget, El, LiveRegion, OverlayHandle, OverlayOptions, OverlaySpec, ScreenEdge, Tx, WakeKey, col, el, icon,
    row, text,
};

use crate::app::Clicke;
use crate::settings::glyphs;
use crate::ui;

const SUCCESS_SECONDS: f64 = 1.6;
const ERROR_SECONDS: f64 = 4.0;
const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(250);
/// Below the menu bar.
const TOP_MARGIN: f32 = 12.0;
/// The overlay's key (`--window toast` in headless runs).
pub const OVERLAY: &str = "toast";
const HIDE: WakeKey = WakeKey::new(1);

#[derive(Default)]
pub struct Toasts {
    pub current: Option<Toast>,
    overlay: Option<OverlayHandle<ToastView>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub message: String,
    /// SF Symbol name in the Swift app; the overlay maps it to a glyph.
    pub icon: &'static str,
    pub success: bool,
}

impl Toast {
    pub fn success(message: String, icon: &'static str) -> Toast { Toast { message, icon, success: true } }
    pub fn error(message: String) -> Toast { Toast { message, icon: "exclamationmark.triangle.fill", success: false } }
}

/// The overlay's own state.
#[derive(Default)]
pub struct ToastView {
    toast: Option<Toast>,
    /// When the toast on screen fades out (overlay clock).
    hide_at: Option<f64>,
    /// Each toast's number, so a fade that ends after a newer one appeared doesn't hide it.
    generation: u64,
    handle: Option<OverlayHandle<ToastView>>,
}

/// Adds the toast overlay (before `App::run`); hand the result to [`attach`] once the state exists.
pub fn install(app: &mut App<Clicke>) -> OverlayHandle<ToastView> {
    let spec = OverlaySpec::new(OVERLAY, (420.0, 64.0), view)
        .edge(ScreenEdge::Top)
        .margin(TOP_MARGIN)
        .interactive(false)
        .sizing(ContentSizing::Fit)
        .max_size((420.0, 120.0))
        .options(OverlayOptions { display: DisplayTarget::UnderPointer, exclude_from_capture: true, ..OverlayOptions::default() })
        .poll(poll)
        .scenes(SCENES);
    app.overlay(spec, ToastView::default())
}

/// Keeps the overlay's handle in the app state (and in the overlay, for its fade out).
pub fn attach(s: &mut Clicke, overlay: OverlayHandle<ToastView>) {
    let inner = overlay.clone();
    overlay.update(move |t, _| t.handle = Some(inner));
    s.toasts.overlay = Some(overlay);
}

/// Shows a toast, replacing the one on screen.
pub fn show(s: &mut Clicke, tx: &mut Tx, toast: Toast) {
    // The notch island shows messages itself when it's on.
    if crate::island::present_toast(s, &toast, tx) {
        return;
    }
    tx.announce(toast.message.clone(), LiveRegion::Polite);
    s.toasts.current = Some(toast.clone());
    let Some(overlay) = s.toasts.overlay.clone() else {
        eprintln!("clické: {}", toast.message);
        return;
    };
    // Under the menu bar of the screen with the pointer.
    let margin = clicke_mac::system::top_inset_under_pointer().unwrap_or(24.0) as f32 + TOP_MARGIN;
    overlay.set_display(DisplayTarget::UnderPointer);
    overlay.place(ScreenEdge::Top, margin);
    overlay.update(move |t, tx| present(t, toast, tx));
    overlay.show();
    overlay.fade_in(FADE_IN);
}

fn present(t: &mut ToastView, toast: Toast, tx: &mut Tx) {
    let seconds = if toast.success { SUCCESS_SECONDS } else { ERROR_SECONDS };
    t.generation += 1;
    t.toast = Some(toast);
    t.hide_at = Some(tx.clock() + seconds);
    tx.wake_after_key(HIDE, Duration::from_secs_f64(seconds));
}

fn poll(t: &mut ToastView, clock: f64, _tx: &mut Tx) -> bool {
    let Some(due) = t.hide_at else { return false };
    if clock < due {
        return false;
    }
    t.hide_at = None;
    if let Some(handle) = &t.handle {
        let generation = t.generation;
        handle.fade_out(FADE_OUT);
        handle.after_hidden(move |t, _| {
            if t.generation == generation {
                t.toast = None;
            }
        });
    }
    true
}

fn view(t: &ToastView, cx: &mut Cx<ToastView>) -> El {
    let k = ui::kit(cx);
    let Some(toast) = &t.toast else { return el() };
    let ink = if toast.success { k.c.icon_base } else { k.c.danger.fg };
    let capsule = row()
        .key("toast")
        .role("status")
        .label(toast.message.clone())
        .gap(8.0)
        .center_y()
        .px(12.0)
        .py(8.0)
        .child(icon(toast_glyph(toast), 16.0).color(ink).a11y_hidden())
        .child(text(toast.message.clone()).font(k.ty.ui_medium).color(k.c.text_base).max_w(360.0).max_lines(2).wrap().a11y_hidden());
    // Room for the shadow inside the borderless panel.
    col().padding(12.0).child(ui::overlay::panel(&k, capsule))
}

/// OpenCode's glyph for the toast's SF Symbol, or the closest of Clické's own.
fn toast_glyph(toast: &Toast) -> &'static rune::Icon {
    use rune_theme_opencode::icons;
    if !toast.success {
        return &icons::WARNING;
    }
    match toast.icon {
        "doc.on.clipboard.fill" | "doc.on.clipboard" | "doc.on.doc" => &icons::COPY,
        "checkmark.circle.fill" | "checkmark.circle" => &icons::CIRCLE_CHECK,
        "arrow.down.to.line" | "square.and.arrow.down" => &icons::DOWNLOAD,
        "tray.and.arrow.down.fill" | "tray.and.arrow.down" => &icons::ARCHIVE,
        "lock.fill" | "lock" => &icons::LOCK,
        "link" => &icons::LINK,
        name => glyphs::sf(name).unwrap_or(&icons::CIRCLE_CHECK),
    }
}

/// Review states (`--window toast --scene NAME`).
pub const SCENES: &[(&str, fn(&mut ToastView))] = &[
    ("toast-copied", |t| {
        t.toast = Some(Toast::success(crate::i18n::tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
    }),
    ("toast-error", |t| {
        t.toast = Some(Toast::error(crate::i18n::tr("This Link Isn’t Supported")));
    }),
    ("toast-long", |t| {
        t.toast = Some(Toast::error(crate::i18n::tr("Clické couldn’t read your keychain. Make sure it’s unlocked, then try again.")));
    }),
];
