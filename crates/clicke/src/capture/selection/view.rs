//! What a selection overlay draws (port of `SelectionOverlayView`, `SelectionBadgeView`, the
//! hint and `SelectionControlBar`): the screen dimmed around a hole, the hole's edge (white on a
//! soft dark ring), square handles, a label with the size or the target, the tip, and the bar of
//! an adjustable selection. Labels and the bar are OpenCode's floating surfaces in its dark
//! appearance whatever the system's (`ui::overlay::capture_kit`): they sit on the dimmed screen.

use clicke_core::selection::overlay::{self as look, BADGE_HEIGHT, Badge, HANDLE_DIAMETER, Highlight};
use clicke_core::selection::{Handle, Rect, Size};
use rune::{Color, Curve, Cx, Drag, Easing, El, KeyEvent, Phase, PointerButton, PointerEvent, Shape, TextEdit, Transition, Tx, el, row, text, text_input};
use rune_kit::{Button, ButtonVariant, Checkbox, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as oc;

use super::{BarState, Overlay, ViewState, cursor};
use crate::capture::icons;
use crate::i18n::{tr, trf};
use crate::ui::overlay::{self as float, capture_kit};

/// The hole gliding from a window to another.
const GLIDE_SECONDS: f32 = 0.14;
const BAR_HEIGHT: f64 = 44.0;
/// A width or height field.
const FIELD_WIDTH: f32 = 52.0;
/// The two fields, the "×" between them and the ratio lock (24-point icon button).
const SIZE_FIELDS_WIDTH: f64 = 52.0 + 4.0 + 8.0 + 4.0 + 52.0 + 4.0 + 24.0;
/// The bar's padding and the gap between its groups.
const BAR_PAD: f64 = 8.0;
const BAR_GAP: f64 = 8.0;
/// A handle's corners: squares, for precision.
const HANDLE_RADIUS: f32 = 2.0;

fn white(alpha: f32) -> Color {
    Color::WHITE.alpha(alpha)
}

fn black(alpha: f32) -> Color {
    Color::BLACK.alpha(alpha)
}

/// An element covering `rect` (display-local points).
fn placed(element: El, rect: &Rect) -> El {
    element.absolute(rect.x as f32, rect.y as f32).size(rect.width.max(0.0) as f32, rect.height.max(0.0) as f32)
}

/// Shown and removed at once, gliding when the hole does.
fn shape(element: El) -> El {
    element.transition(Transition::none()).frame_motion(Curve::tween(GLIDE_SECONDS, Easing::EASE_IN_OUT))
}

pub(super) fn view(o: &Overlay, _cx: &mut Cx<Overlay>) -> El {
    let v = &o.view;
    let bounds = Size::new(o.display.frame.width, o.display.frame.height);
    let mut root = el().w_full().h_full().cursor(cursor::cursor(v.look.0)).label(tr("Area selection"));
    if let Some(frozen) = &o.frozen {
        root = root.child(el().key("frozen").absolute(0.0, 0.0).size(bounds.width as f32, bounds.height as f32).pixels(frozen));
    }
    root = root.children(dimming(v, bounds)).children(edges(v));
    if let (Some(badge), Some(hole)) = (&v.state.badge, &v.state.hole) {
        root = root.child(badge_view(badge, hole, bounds));
    }
    if let Some(hint) = &v.hint {
        root = root.child(hint_view(hint));
    }
    if let Some(bar) = &v.bar {
        root = root.child(bar_view(bar, &o.width_field, &o.height_field));
    }
    root.on_pointer_move_local(|o: &mut Overlay, e: PointerEvent, tx: &mut Tx| super::pointer_moved(o, e.x, e.y, tx))
        .on_drag(|o: &mut Overlay, drag: &mut Drag, tx: &mut Tx| {
            if drag.escaped() {
                return super::cancel_from(o, tx);
            }
            match drag.phase {
                Phase::Down => super::mouse_down(o, drag.x, drag.y, drag.clicks, tx),
                Phase::Move => super::mouse_dragged(o, drag.x, drag.y, tx),
                Phase::Up => super::mouse_up(o, drag.x, drag.y, tx),
            }
        })
        .on_any_press(|o: &mut Overlay, button: PointerButton, _: PointerEvent, tx: &mut Tx| {
            if button == PointerButton::Secondary {
                super::right_mouse_down(o, tx);
            }
        })
        .on_key_up(|o: &mut Overlay, key: &KeyEvent, tx: &mut Tx| super::key_up(o, key, tx))
}

/// The screen dimmed around the hole (all of it without one): four bands around the hole and
/// its rounded corners, so the hole can glide.
fn dimming(v: &ViewState, bounds: Size) -> Vec<El> {
    let dim = black(if v.high_contrast { 0.55 } else { 0.4 });
    let Some(hole) = v.state.hole else {
        return vec![placed(el().key("dim"), &Rect::new(0.0, 0.0, bounds.width, bounds.height)).fill(dim).transition(Transition::none())];
    };
    let (w, h) = (bounds.width, bounds.height);
    let bands = [
        ("dim-top", Rect::new(0.0, 0.0, w, hole.min_y())),
        ("dim-bottom", Rect::new(0.0, hole.max_y(), w, h - hole.max_y())),
        ("dim-left", Rect::new(0.0, hole.min_y(), hole.min_x(), hole.height)),
        ("dim-right", Rect::new(hole.max_x(), hole.min_y(), w - hole.max_x(), hole.height)),
    ];
    let mut out: Vec<El> = bands.iter().map(|(key, rect)| shape(placed(el().key(*key), rect).fill(dim))).collect();
    let r = look::corner_radius(v.state.highlight, &hole);
    if r > 0.0 {
        let f = r as f32;
        // Each corner: the square's corner outside the quarter circle.
        let corners = [
            ("dim-corner-tl", hole.min_x(), hole.min_y(), format!("M0 0L{f} 0A{f} {f} 0 0 0 0 {f}Z")),
            ("dim-corner-tr", hole.max_x() - r, hole.min_y(), format!("M{f} 0L{f} {f}A{f} {f} 0 0 0 0 0Z")),
            ("dim-corner-bl", hole.min_x(), hole.max_y() - r, format!("M0 {f}L0 0A{f} {f} 0 0 0 {f} {f}Z")),
            ("dim-corner-br", hole.max_x() - r, hole.max_y() - r, format!("M{f} {f}L0 {f}A{f} {f} 0 0 0 {f} 0Z")),
        ];
        out.extend(corners.into_iter().map(|(key, x, y, d)| shape(placed(el().key(key), &Rect::new(x, y, r, r)).shape(Shape::new().fill_svg(&d, dim)))));
    }
    out
}

/// The hole's outline: a thin white edge for a selection, a white band on a slightly wider dark
/// one for a window or a display (visible around light and dark targets); handles on an
/// adjustable selection.
fn edges(v: &ViewState) -> Vec<El> {
    let Some(hole) = v.state.hole else { return Vec::new() };
    let mut out = Vec::new();
    match v.state.highlight {
        Highlight::Selection { shows_handles } => {
            let width = if v.high_contrast { 2.0 } else { 1.0 };
            out.push(shape(placed(el().key("edge-outer"), &hole.inset(-1.5, -1.5)).border(1.0, black(0.35))));
            out.push(shape(placed(el().key("edge"), &hole.inset(-width / 2.0, -width / 2.0)).border(width as f32, Color::WHITE)));
            if shows_handles {
                out.extend(Handle::ALL.iter().map(|handle| {
                    let center = handle.position(&hole);
                    let r = HANDLE_DIAMETER / 2.0;
                    placed(el().key(format!("handle-{handle:?}")), &Rect::new(center.x - r, center.y - r, HANDLE_DIAMETER, HANDLE_DIAMETER))
                        .radius(HANDLE_RADIUS)
                        .fill(Color::WHITE)
                        .border(1.0, black(0.45))
                        .shadow(1.0, 3.0, black(0.3))
                        .transition(Transition::none())
                }));
            }
        }
        Highlight::Window { .. } | Highlight::Display => {
            let width = look::band_width(v.state.highlight);
            let radius = look::corner_radius(v.state.highlight, &hole);
            if matches!(v.state.highlight, Highlight::Window { .. }) {
                out.push(shape(placed(el().key("tint"), &hole).radius(radius as f32).fill(white(0.1))));
            }
            let outer_radius = if radius > 0.0 { radius + 1.0 } else { 0.0 };
            out.push(shape(placed(el().key("band-outer"), &hole.inset(-1.0, -1.0)).radius(outer_radius as f32).border((width + 2.0) as f32, black(0.35))));
            out.push(shape(placed(el().key("band"), &hole).radius(radius as f32).border(width as f32, Color::WHITE)));
        }
    }
    out
}

/// A label on the dimmed screen: OpenCode's dark floating surface, 22 points tall.
fn pill(content: El) -> El {
    let k = capture_kit();
    float::surface(k, row().h(BADGE_HEIGHT as f32).px(8.0).gap(8.0).items_center(), float::LABEL_RADIUS).child(content)
}

/// The size under the selection's bottom-right corner, or the target's name and size near its
/// top, kept 4 points inside the display.
fn badge_view(badge: &Badge, hole: &Rect, bounds: Size) -> El {
    let k = capture_kit();
    let top = look::badge_top(badge, hole, bounds.height) as f32;
    match badge {
        Badge::Size(size) => {
            let content = text(look::size_text(*size)).font(float::mono_medium(12.0)).color(k.c.text_base);
            // Right-aligned on the hole's right edge.
            let right = (bounds.width - hole.max_x()).max(4.0) as f32;
            row().key("badge").pin(Some(4.0), Some(top), Some(right), None).h(BADGE_HEIGHT as f32).justify_end().child(pill(content))
        }
        Badge::Target { title, size } => {
            let size_text = look::size_text(*size);
            let content = row()
                .gap(8.0)
                .items_center()
                .child(text(title.clone()).font(k.ty.small_medium).color(k.c.text_base))
                .child(text(size_text.clone()).font(float::mono(12.0)).color(k.c.text_muted));
            // Centered on the hole, clamped with the pill's estimated width.
            let estimate = title.chars().count() as f64 * 6.6 + size_text.chars().count() as f64 * 7.3 + 32.0;
            let center = if estimate + 8.0 >= bounds.width {
                bounds.width / 2.0
            } else {
                hole.mid_x().clamp(4.0 + estimate / 2.0, bounds.width - 4.0 - estimate / 2.0)
            };
            let half = (center - 4.0).min(bounds.width - 4.0 - center).max(0.0);
            row()
                .key("badge")
                .absolute((center - half) as f32, top)
                .size((half * 2.0) as f32, BADGE_HEIGHT as f32)
                .justify_center()
                .child(pill(content))
        }
    }
}

/// The tip, 64 points above the bottom of the display.
fn hint_view(hint: &str) -> El {
    let k = capture_kit();
    let capsule = float::panel(k, row().px(12.0).py(8.0)).child(text(hint.to_string()).font(k.ty.text_xsmall_medium).color(k.c.text_base));
    row().key("hint").pin(Some(0.0), None, Some(0.0), Some(64.0)).justify_center().child(capsule)
}

/// The bar's size for a confirm button titled `confirm_title` and the caller's switch (its parts
/// have fixed widths, the titles' are measured in the bar's fonts).
pub(super) fn bar_size(confirm_title: &str, accessory: Option<&str>) -> Size {
    let k = capture_kit();
    let confirm = confirm_width(k, confirm_title) as f64;
    let accessory = accessory.map_or(0.0, |title| 1.0 + BAR_GAP + accessory_width(k, title) as f64 + BAR_GAP);
    let width = BAR_PAD + SIZE_FIELDS_WIDTH + BAR_GAP + accessory + 1.0 + BAR_GAP + 28.0 + BAR_GAP + confirm + BAR_PAD;
    Size::new(width.ceil(), BAR_HEIGHT)
}

/// `title`'s width in `font`.
fn measured(title: &str, font: rune::TextStyle) -> f32 {
    let (width, _) = rune::text::measure(title, &[], font, None);
    if width.is_finite() { width.max(0.0) } else { title.chars().count() as f32 * font.size * 0.6 }
}

/// The confirm button's width: a large kit button with a 16-point glyph (12-point padding, a
/// 6-point gap), a little slack for rounding.
fn confirm_width(k: &Kit, title: &str) -> f32 {
    12.0 + 16.0 + 6.0 + measured(title, k.ty.ui_medium) + 12.0 + 4.0
}

/// The switch's width: a kit check box (16 points, 12 to its title) and its title.
fn accessory_width(k: &Kit, title: &str) -> f32 {
    16.0 + 12.0 + measured(title, k.ty.text_small) + 4.0
}

/// A width or height field: points, committed with Return.
fn size_field(k: &Kit, edit: &TextEdit, key: &'static str, label: String, access: fn(&mut Overlay) -> &mut TextEdit) -> El {
    text_input(edit, float::mono(12.0).lh(16.0))
        .single_line()
        .on_edit(access)
        .on_submit(|o: &mut Overlay, tx: &mut Tx| super::commit_size(o, tx))
        .caret_color(k.c.text_base)
        .color(k.c.text_base)
        .key(key)
        .w(FIELD_WIDTH)
        .px(8.0)
        .py(6.0)
        .radius(k.radius.sm)
        .fill(k.c.bg_base)
        .border(1.0, k.c.border_base)
        .help(label.clone())
        .label(label)
}

/// The bar of an adjustable selection: its size (editable), the ratio lock, the caller's switch,
/// Cancel and the confirm button.
fn bar_view(bar: &BarState, width: &TextEdit, height: &TextEdit) -> El {
    let k = capture_kit();
    let lock = IconButton::new(if bar.keeps_ratio { &oc::LOCK } else { &icons::LOCK_OPEN_LINE })
        .variant(if bar.keeps_ratio { IconButtonVariant::Ghost } else { IconButtonVariant::GhostMuted })
        .control_size(ControlSize::Regular)
        .pressed(bar.keeps_ratio)
        .on_press(|o: &mut Overlay, tx: &mut Tx| super::toggle_keeps_ratio(o, tx))
        .build(k)
        .help(tr("Keep the aspect ratio when resizing (or hold Shift)"))
        .label(tr("Keep Aspect Ratio"))
        .role("checkbox")
        .checked(bar.keeps_ratio);
    let fields = row()
        .w(SIZE_FIELDS_WIDTH as f32)
        .gap(4.0)
        .items_center()
        .child(size_field(k, width, "width", crate::i18n::tr_pro("Width"), |o| &mut o.width_field))
        .child(text("×").font(float::mono(12.0)).color(k.c.text_faint).w(8.0).a11y_hidden())
        .child(size_field(k, height, "height", tr("Height"), |o| &mut o.height_field))
        .child(lock);
    let cancel = IconButton::new(&oc::CLOSE)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Large)
        .on_press(|o: &mut Overlay, tx: &mut Tx| super::cancel_from(o, tx))
        .build(k)
        .help(tr("Cancel (Esc)"))
        .label(tr("Cancel"));
    let confirm = Button::new(bar.confirm_title.clone())
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Large)
        .icon(icons::confirm_symbol(bar.confirm_symbol))
        .on_press(|o: &mut Overlay, tx: &mut Tx| super::confirm(o, tx))
        .build(k)
        .help(trf("%@ (Return)", &[&bar.confirm_title]));
    let mut bar_row = float::panel(k, placed(row().key("bar"), &bar.frame).items_center().justify_center().gap(BAR_GAP as f32).px(BAR_PAD as f32)).child(fields);
    if let Some((title, is_on)) = &bar.accessory {
        let switch = Checkbox::new(*is_on).label(title.clone()).on_toggle_tx(|o: &mut Overlay, tx: &mut Tx| super::toggle_accessory(o, tx)).build(k);
        bar_row = bar_row.child(float::vrule(k, 20.0)).child(switch);
    }
    bar_row.child(float::vrule(k, 20.0)).child(cancel).child(confirm)
}
