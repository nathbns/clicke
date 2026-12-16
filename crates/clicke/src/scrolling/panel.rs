//! The panel beside a scrolling capture (port of `ScrollingPanel` and `ScrollingPanelView`): an
//! OpenCode floating panel with the title and the height so far, the image growing (following
//! its bottom), what to do next, Auto-Scroll, Cancel and Done. It never takes the keyboard.

use std::sync::Arc;

use clicke_core::scrolling::{PanelState, ScrollPreview, grouped_number, panel_origin};
use clicke_core::selection::{Rect, Size};
use clicke_mac::displays::Display;
use rune::{
    AppHandle, Cx, DisplayTarget, El, Icon, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Pixels,
    ScrollSpec, Tx, col, el, icon, row, text,
};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as oc;

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::pin::glyphs;
use crate::ui;
use crate::ui::overlay as float;

/// `ScrollingPanel.width`.
pub(super) const WIDTH: f64 = 268.0;
const PADDING: f64 = 16.0;
/// The preview's width, in points.
pub(super) const PREVIEW_WIDTH: f64 = WIDTH - 2.0 * PADDING;
const PREVIEW_HEIGHT: f32 = 320.0;
/// Room for the longest message (four lines in French).
const MESSAGE_HEIGHT: f32 = 62.0;
pub(super) const HEIGHT: f64 = 16.0 + 18.0 + 12.0 + PREVIEW_HEIGHT as f64 + 12.0 + MESSAGE_HEIGHT as f64 + 12.0 + 28.0 + 12.0 + 28.0 + 16.0;
/// `NSWindow.Level.statusBar + 1`: over the area's frame.
const LEVEL: isize = 26;

/// A piece of the preview and its bitmap on screen (kept while the piece doesn't change).
pub(crate) struct Piece {
    id: i64,
    rgba: Arc<[u8]>,
    pixels: Pixels,
    /// Its height at the preview's width, in points.
    height: f32,
}

/// The panel's state.
pub(crate) struct PanelOverlay {
    pub state: PanelState,
    pub height: usize,
    pub auto_scrolling: bool,
    pieces: Vec<Piece>,
    /// `None` in headless scenes.
    app: Option<AppHandle<Clicke>>,
}

impl PanelOverlay {
    pub fn new(app: Option<AppHandle<Clicke>>) -> PanelOverlay {
        PanelOverlay { state: PanelState::Waiting, height: 0, auto_scrolling: false, pieces: Vec::new(), app }
    }

    /// Shows `preview`: pieces that are the same bitmaps as before keep theirs on screen.
    pub fn set_preview(&mut self, preview: &ScrollPreview) {
        let mut old = std::mem::take(&mut self.pieces);
        self.pieces = preview
            .pieces
            .iter()
            .filter(|p| p.image.width > 0)
            .map(|p| {
                let height = (p.image.height as f64 * PREVIEW_WIDTH / p.image.width as f64) as f32;
                match old.iter().position(|o| o.id == p.id && Arc::ptr_eq(&o.rgba, &p.image.rgba)) {
                    Some(i) => Piece { height, ..old.swap_remove(i) },
                    None => Piece { id: p.id, rgba: p.image.rgba.clone(), pixels: Pixels::from_shared(p.image.width, p.image.height, p.image.rgba.clone()), height },
                }
            })
            .collect();
    }

    pub fn set_status(&mut self, state: PanelState, height: usize, auto_scrolling: bool) {
        self.state = state;
        self.height = height;
        self.auto_scrolling = auto_scrolling;
    }

    fn send(&self, action: fn(&mut Clicke, &mut Tx)) {
        if let Some(app) = &self.app {
            app.update(action);
        }
    }
}

/// "12,480 px".
pub(super) fn height_text(height: usize) -> String {
    trf("%@ px", &[&grouped_number(height, crate::i18n::is_french())])
}

/// Shows the panel beside `area` (right, else left, else over the screen's right edge).
pub(super) fn show(s: &mut Clicke, area: &Rect, display: &Display, app: AppHandle<Clicke>) -> OverlayHandle<PanelOverlay> {
    let origin = panel_origin(area, Size::new(WIDTH, HEIGHT), &display.visible_frame);
    let top = clicke_mac::displays::primary_height() - origin.y - HEIGHT;
    let placement = OverlayPlacement::Rect { x: origin.x as f32, y: top as f32, width: WIDTH as f32, height: HEIGHT as f32 };
    let overlay = s.handle().overlay(move || (spec(Some(placement)), PanelOverlay::new(Some(app))));
    overlay.fade_in(std::time::Duration::from_millis(if clicke_mac::workspace::reduce_motion() { 0 } else { 150 }));
    overlay
}

/// Above the area's frame, never in captures, never key.
pub(super) fn spec(placement: Option<OverlayPlacement>) -> OverlaySpec<PanelOverlay> {
    let options = OverlayOptions {
        placement,
        display: DisplayTarget::Primary,
        level: OverlayLevel::AboveStatus,
        input: OverlayInput::Regions,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new("scrolling-panel", (WIDTH as f32, HEIGHT as f32), view).options(options).macos_level(LEVEL).max_native_materials(2)
}

pub(super) fn view(p: &PanelOverlay, cx: &mut Cx<PanelOverlay>) -> El {
    let k = ui::kit(cx);
    let header = row()
        .h(18.0)
        .gap(8.0)
        .items_center()
        .child(icon(&crate::settings::glyphs::RECT_EXPAND, 15.0).color(k.c.icon_base))
        .child(text(tr("Scrolling Capture")).font(k.ty.ui_medium).color(k.c.text_base))
        .child(el().grow(1.0))
        .child(text(height_text(p.height)).font(float::mono(12.0)).color(k.c.text_muted));
    let auto_scroll = Button::new(tr(if p.auto_scrolling { "Stop Auto-Scroll" } else { "Auto-Scroll" }))
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Large)
        .icon(if p.auto_scrolling { &oc::STOP } else { &glyphs::ARROW_DOWN_CIRCLE })
        .on_press(|p: &mut PanelOverlay, _: &mut Tx| p.send(super::toggle_auto_scroll))
        .build(&k)
        .w_full()
        .help(tr("Scrolls for you to the end (needs the Accessibility permission)"));
    let cancel = Button::new(tr("Cancel"))
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Large)
        .on_press(|p: &mut PanelOverlay, _: &mut Tx| p.send(super::cancel))
        .build(&k)
        .grow(1.0)
        .help(tr("Cancel (Esc)"));
    let done = Button::new(tr("Done"))
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .on_press(|p: &mut PanelOverlay, _: &mut Tx| p.send(super::finish))
        .build(&k)
        .grow(1.0);
    float::panel(&k, col().w_full().h_full().padding(PADDING as f32).gap(12.0))
        .hit()
        .child(header)
        .child(preview(p, &k))
        .child(message(p.state, &k))
        .child(auto_scroll)
        .child(row().w_full().gap(8.0).child(cancel).child(done))
}

/// The image so far, its bottom in view as it grows; a spinner until the first frame.
fn preview(p: &PanelOverlay, k: &Kit) -> El {
    let frame = el()
        .w_full()
        .h(PREVIEW_HEIGHT)
        .clip_rounded(k.radius.md)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_base)
        .label(tr("Preview of the scrolling capture"))
        .help(height_text(p.height));
    if p.pieces.is_empty() {
        let spinner = rune_kit::Spinner::new().size(16.0).essential(true).color(k.c.icon_muted).build(k);
        return frame.center().child(spinner);
    }
    let width = PREVIEW_WIDTH as f32;
    let pieces = col().w(width).children(p.pieces.iter().map(|piece| el().key(format!("piece-{}", piece.id)).size(width, piece.height).pixels(&piece.pixels)));
    frame.child(col().w_full().h_full().scroll(ScrollSpec::stick_bottom()).child(pieces))
}

/// What to do next; a warning in the kit's warning color.
fn message(state: PanelState, k: &Kit) -> El {
    let glyph: &'static Icon = match state.symbol() {
        "arrow.down.circle" => &glyphs::ARROW_DOWN_CIRCLE,
        "exclamationmark.triangle.fill" => &oc::WARNING,
        "arrow.down.to.line" => &oc::ARROW_DOWN_TO_LINE,
        _ => &glyphs::MOUSE,
    };
    let (glyph_color, text_color) = if state.is_warning() { (k.c.warning.icon, k.c.text_base) } else { (k.c.icon_muted, k.c.text_muted) };
    row()
        .w_full()
        .h(MESSAGE_HEIGHT)
        .gap(8.0)
        .items_start()
        .child(icon(glyph, 16.0).color(glyph_color))
        .child(text(tr(state.message())).font(k.ty.text_xsmall).color(text_color).wrap().shrink())
        .label(tr(state.message()))
}
