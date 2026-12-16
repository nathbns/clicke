//! One pin's overlay (port of `PinWindow`'s panel, `PinContentView` and `PinHoverBar`): the
//! image with rounded corners and a hairline, a shadow drawn around it (the overlay is a little
//! larger than the image; only the image takes clicks), a floating toolbar on hover (OpenCode's
//! panel and icon buttons), the scale while it changes, and the pin's menu.

use clicke_core::image::Bitmap;
use clicke_core::pin::{self as geometry, OPACITIES, RESIZE_MARGIN};
use clicke_core::selection::overlay::BADGE_HEIGHT;
use clicke_core::selection::{Handle, Point, Rect, Size};
use rune::{
    AppHandle, Curve, Cursor, Cx, Drag, Easing, El, Icon, Key, KeyEvent, KeyPolicy, MagnifyEvent, OverlayInput, OverlayLevel, OverlayOptions,
    OverlayPlacement, OverlaySpec, Phase, Pixels, PointerDispatch, PointerEvent, PointerPress, PopupItem, PopupMenu, Shortcut, Tx, WheelEvent, el,
    row, text,
};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as oc;

use super::glyphs;
use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::ui;
use crate::ui::overlay as float;

/// Room around the image for its shadow.
pub(super) const SHADOW_MARGIN: f64 = 24.0;
/// `PinContentView.cornerRadius`.
const CORNER_RADIUS: f32 = 8.0;
/// `NSWindow.Level.floating`.
const FLOATING_LEVEL: isize = 3;
/// How long the scale shows after a zoom or a resize.
const BADGE_SECONDS: f64 = 0.9;
/// The bar's fade.
const BAR_FADE: f32 = 0.15;

/// A pin's overlay state.
pub(crate) struct PinWindow {
    pub id: u64,
    image: Pixels,
    /// The image's size in points (100 %).
    image_size: Size,
    /// The image's frame on screen (global AppKit coordinates).
    pub frame: Rect,
    pub opacity: f64,
    /// Settings ▸ "Show a shadow".
    pub shows_shadow: bool,
    locked: bool,
    hovered: bool,
    /// The edge or corner under the pointer (its resize cursor).
    edge: Option<Handle>,
    /// An edge being dragged, and the frame it started from.
    resizing: Option<(Handle, Rect)>,
    /// The scale shows until then (the overlay's clock).
    badge_until: Option<f64>,
    /// `None` in headless scenes.
    app: Option<AppHandle<Clicke>>,
}

impl PinWindow {
    pub fn new(id: u64, image: &Bitmap, frame: Rect, shows_shadow: bool, app: Option<AppHandle<Clicke>>) -> PinWindow {
        let [width, height] = image.point_size();
        PinWindow {
            id,
            image: Pixels::from_shared(image.width, image.height, image.rgba.clone()),
            image_size: Size::new(width, height),
            frame,
            opacity: 1.0,
            shows_shadow,
            locked: false,
            hovered: false,
            edge: None,
            resizing: None,
            badge_until: None,
            app,
        }
    }

    /// Runs `action` on the app for this pin.
    pub fn send(&self, action: fn(&mut Clicke, u64, &mut Tx)) {
        let id = self.id;
        if let Some(app) = &self.app {
            app.update(move |s, tx| action(s, id, tx));
        }
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
        if locked {
            self.hovered = false;
            self.resizing = None;
        }
    }

    /// Takes `frame` (zoom, resize, nudge): the window follows, the scale shows when it changed.
    fn set_frame(&mut self, frame: Rect, shows_scale: bool, tx: &mut Tx) {
        self.frame = frame;
        if shows_scale {
            let until = tx.clock() + BADGE_SECONDS;
            self.badge_until = Some(until);
            tx.wake_at(until);
        }
        let id = self.id;
        if let Some(app) = &self.app {
            app.update(move |s, _| super::place(s, id, frame));
        }
    }

    fn zoom(&mut self, factor: f64, anchor: Option<Point>, tx: &mut Tx) {
        let anchor = anchor.unwrap_or(Point::new(self.frame.mid_x(), self.frame.mid_y()));
        let frame = geometry::zoomed_by(&self.frame, factor, anchor, self.image_size);
        self.set_frame(frame, true, tx);
    }

    fn actual_size(&mut self, tx: &mut Tx) {
        let frame = geometry::actual_size(&self.frame, self.image_size);
        self.set_frame(frame, true, tx);
    }

    fn nudge(&mut self, dx: f64, dy: f64, tx: &mut Tx) {
        let frame = self.frame.offset(dx, dy);
        self.set_frame(frame, false, tx);
    }

    fn set_opacity(&mut self, opacity: f64) {
        self.opacity = geometry::clamped_opacity(opacity);
    }

    fn scale(&self) -> f64 {
        geometry::scale(&self.frame, self.image_size)
    }

    /// The bar shows, as with the pointer over the pin (scenes).
    pub fn show_hovered(&mut self) {
        self.hovered = true;
    }

    /// The scale shows until `until` (scenes).
    pub fn show_scale_until(&mut self, until: f64) {
        self.badge_until = Some(until);
    }
}

/// Where the overlay goes for an image at `frame` (AppKit): the frame and the shadow's room
/// around it, in the primary display's top-left space.
pub(super) fn placement(frame: &Rect) -> OverlayPlacement {
    let top = clicke_mac::displays::primary_height() - frame.max_y();
    OverlayPlacement::Rect {
        x: (frame.x - SHADOW_MARGIN) as f32,
        y: (top - SHADOW_MARGIN) as f32,
        width: (frame.width + 2.0 * SHADOW_MARGIN) as f32,
        height: (frame.height + 2.0 * SHADOW_MARGIN) as f32,
    }
}

fn window_size(frame: &Rect) -> (f32, f32) {
    ((frame.width + 2.0 * SHADOW_MARGIN) as f32, (frame.height + 2.0 * SHADOW_MARGIN) as f32)
}

/// A floating panel above the windows (`.floating`), never in captures; only the image takes
/// clicks, a click gives it the keys (Esc, arrows, ⌘C…). Presses run at once, so a drag can hand
/// the window to the system to move.
pub(super) fn spec(pin: &PinWindow) -> OverlaySpec<PinWindow> {
    let options = OverlayOptions {
        placement: Some(placement(&pin.frame)),
        level: OverlayLevel::Status,
        input: OverlayInput::Regions,
        keys: KeyPolicy::OnDemand,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new("pin", window_size(&pin.frame), view)
        .options(options)
        .macos_level(FLOATING_LEVEL)
        .pointer_dispatch(PointerDispatch::Immediate)
        .on_key(on_key)
        .poll(poll)
        .max_native_materials(2)
}

/// The scale goes away after a moment.
fn poll(pin: &mut PinWindow, clock: f64, _tx: &mut Tx) -> bool {
    match pin.badge_until {
        Some(until) if until <= clock => {
            pin.badge_until = None;
            true
        }
        _ => false,
    }
}

fn on_key(pin: &mut PinWindow, key: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = key.mods;
    let step = if mods.shift { 10.0 } else { 1.0 };
    if mods.cmd && !mods.alt && !mods.ctrl {
        match &key.key {
            Key::Text(t) if t.eq_ignore_ascii_case("c") => pin.send(super::copy),
            Key::Text(t) if t.eq_ignore_ascii_case("s") => pin.send(super::save),
            Key::Text(t) if t.eq_ignore_ascii_case("w") => pin.send(super::close),
            Key::Text(t) if t == "0" => pin.actual_size(tx),
            Key::Text(t) if t == "=" || t == "+" => pin.zoom(1.25, None, tx),
            Key::Text(t) if t == "-" => pin.zoom(0.8, None, tx),
            _ => return false,
        }
        return true;
    }
    match key.key {
        Key::Escape => pin.send(super::close),
        Key::Left => pin.nudge(-step, 0.0, tx),
        Key::Right => pin.nudge(step, 0.0, tx),
        Key::Up => pin.nudge(0.0, step, tx),
        Key::Down => pin.nudge(0.0, -step, tx),
        _ => return false,
    }
    true
}

// MARK: - Pointer

/// `(x, y)` in the image (points, y down) as a point from its bottom-left corner (y up).
fn from_bottom(pin: &PinWindow, x: f32, y: f32) -> Point {
    Point::new(x as f64, pin.frame.height - y as f64)
}

fn on_drag(pin: &mut PinWindow, drag: &mut Drag, tx: &mut Tx) {
    if pin.locked {
        return;
    }
    match drag.phase {
        Phase::Down => {
            if drag.clicks >= 2 {
                return pin.send(super::edit);
            }
            let size = Size::new(pin.frame.width, pin.frame.height);
            match geometry::handle_at(from_bottom(pin, drag.x, drag.y), size, RESIZE_MARGIN) {
                Some(handle) => pin.resizing = Some((handle, pin.frame)),
                // The system moves the window; `on_screen_layout` hears where it went.
                None => tx.drag_window(),
            }
        }
        Phase::Move => {
            if let Some((handle, original)) = pin.resizing {
                let frame = geometry::resized(&original, handle, clicke_mac::displays::pointer(), pin.image_size);
                pin.set_frame(frame, true, tx);
            }
        }
        Phase::Up => pin.resizing = None,
    }
}

/// The window moved (dragged by the system): the image's frame follows. Sizes come from the pin
/// itself, so only a move at the same size is taken.
fn on_moved(pin: &mut PinWindow, rect: [f32; 4]) {
    let [x, y, width, height] = rect.map(f64::from);
    if pin.resizing.is_some() || (width - pin.frame.width).abs() > 0.5 || (height - pin.frame.height).abs() > 0.5 {
        return;
    }
    let bottom = clicke_mac::displays::primary_height() - y - height;
    pin.frame = Rect::new(x, bottom, pin.frame.width, pin.frame.height);
}

fn on_wheel(pin: &mut PinWindow, e: WheelEvent, tx: &mut Tx) -> bool {
    if pin.locked || e.momentum {
        return pin.locked;
    }
    let delta = if e.precise { e.dy } else { e.ticks.unwrap_or(e.dy / 10.0) };
    if delta == 0.0 {
        return true;
    }
    pin.zoom(geometry::wheel_zoom_factor(delta as f64, e.precise), Some(clicke_mac::displays::pointer()), tx);
    true
}

fn on_magnify(pin: &mut PinWindow, e: MagnifyEvent, tx: &mut Tx) -> bool {
    if !pin.locked {
        pin.zoom(1.0 + e.delta as f64, Some(clicke_mac::displays::pointer()), tx);
    }
    true
}

fn edge_cursor(edge: Option<Handle>) -> Cursor {
    match edge {
        Some(Handle::Left | Handle::Right) => Cursor::ResizeEw,
        Some(Handle::Top | Handle::Bottom) => Cursor::ResizeNs,
        Some(Handle::TopLeft | Handle::BottomRight) => Cursor::ResizeNwse,
        Some(Handle::TopRight | Handle::BottomLeft) => Cursor::ResizeNesw,
        None => Cursor::Default,
    }
}

// MARK: - View

pub(super) fn view(pin: &PinWindow, cx: &mut Cx<PinWindow>) -> El {
    let k = ui::kit(cx);
    let (width, height) = (pin.frame.width as f32, pin.frame.height as f32);
    let shadow = pin.shows_shadow && pin.opacity >= 0.99;
    let mut image = el()
        .key("image")
        .absolute(SHADOW_MARGIN as f32, SHADOW_MARGIN as f32)
        .size(width, height)
        .radius(CORNER_RADIUS)
        .pixels(&pin.image)
        .hit()
        .role("image")
        .label(tr("Pinned screenshot"))
        .cursor(edge_cursor(pin.resizing.map(|(h, _)| h).or(pin.edge)))
        .on_drag(on_drag)
        .on_wheel(on_wheel)
        .on_magnify(on_magnify)
        .on_screen_layout(on_moved)
        .on_hover_change(|pin: &mut PinWindow, inside: bool, _: &mut Tx| pin.hovered = inside && !pin.locked)
        .on_pointer_move_local(|pin: &mut PinWindow, e: PointerEvent, tx: &mut Tx| {
            let size = Size::new(pin.frame.width, pin.frame.height);
            let edge = geometry::handle_at(from_bottom(pin, e.x, e.y), size, RESIZE_MARGIN);
            if edge == pin.edge {
                tx.live_only();
            }
            pin.edge = edge;
        })
        .on_secondary_press(|pin: &mut PinWindow, at: PointerPress, tx: &mut Tx| show_menu(pin, at, tx));
    // The capture's edge: a hairline over its pixels, and the floating elevation (its own ring
    // outside the edge) when it casts a shadow.
    image = image.child(el().key("edge").absolute(0.0, 0.0).w_full().h_full().radius(CORNER_RADIUS).border(0.5, k.c.border_strong).a11y_hidden());
    if shadow {
        image = k.elevate(image, &k.elevation.floating);
    }
    if pin.hovered && !pin.locked {
        image = image.child(bar(pin, &k).transition_motion(fade(), fade()));
    }
    if pin.badge_until.is_some() {
        image = image.child(scale_badge(pin.scale(), &k));
    }
    el().w_full().h_full().opacity(pin.opacity as f32).child(image)
}

fn fade() -> Curve {
    Curve::tween(BAR_FADE, Easing::EASE_OUT)
}

/// The scale, on a small floating label 10 points above the bottom.
fn scale_badge(scale: f64, k: &Kit) -> El {
    let label = text(geometry::percent_text(scale, crate::i18n::is_french())).font(float::mono_medium(12.0)).color(k.c.text_base);
    row()
        .key("scale")
        .pin(Some(0.0), None, Some(0.0), Some(10.0))
        .justify_center()
        .child(float::surface(k, row().h(BADGE_HEIGHT as f32).px(8.0).items_center(), float::LABEL_RADIUS).child(label))
}

/// A 24-point icon button of the bar.
fn bar_button(k: &Kit, glyph: &'static Icon, title: String, help: Option<String>, action: impl Fn(&mut PinWindow, &mut Tx) + 'static) -> El {
    IconButton::new(glyph)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(action)
        .build(k)
        .help(help.unwrap_or_else(|| title.clone()))
        .label(title)
}

fn separator(k: &Kit) -> El {
    float::vrule(k, 16.0).mx(4.0)
}

/// A floating toolbar at the top of the pin while the pointer is over it: Copy, Edit, the
/// opacity, Actual Size, Click Through, More and Close; a narrow pin keeps More and Close.
fn bar(pin: &PinWindow, k: &Kit) -> El {
    let compact = pin.frame.width < geometry::COMPACT_BAR_WIDTH;
    let mut buttons = row().items_center().gap(2.0);
    if !compact {
        let percent = geometry::percent_text(pin.opacity, crate::i18n::is_french());
        buttons = buttons
            .child(bar_button(k, &oc::COPY, tr("Copy"), Some(tr("Copy (⌘C)")), |pin, _| pin.send(super::copy)))
            .child(bar_button(k, &oc::SLIDERS, tr("Edit"), None, |pin, _| pin.send(super::edit)))
            // Not ported yet: Annotate (the annotate tool isn't on this branch).
            .child(separator(k))
            .child(
                bar_button(k, &glyphs::HALF_CIRCLE, tr("Opacity"), Some(trf("Opacity: %@", &[&percent])), |pin, tx| opacity_menu(pin, tx))
                    .key("opacity"),
            )
            .child(bar_button(k, &glyphs::ACTUAL_SIZE, tr("Actual Size"), Some(tr("Actual Size (⌘0)")), |pin, tx| pin.actual_size(tx)))
            .child(bar_button(k, &oc::LOCK, tr("Click Through"), None, |pin, _| pin.send(super::lock)));
    }
    buttons = buttons
        .child(bar_button(k, &oc::OUTLINE_DOTS, tr("More"), None, |pin, tx| show_menu(pin, "more", tx)).key("more"))
        .child(separator(k))
        .child(bar_button(k, &oc::CLOSE, tr("Close"), Some(tr("Close (Esc)")), |pin, _| pin.send(super::close)));
    row().key("bar").pin(Some(0.0), Some(8.0), Some(0.0), None).justify_center().child(float::panel(k, buttons.padding(4.0)))
}

/// The opacities, the current one checked.
fn opacity_items(current: f64) -> PopupMenu {
    OPACITIES.iter().enumerate().fold(PopupMenu::new(), |menu, (i, value)| {
        menu.item(PopupItem::new(format!("opacity-{i}"), geometry::percent_text(*value, crate::i18n::is_french())).checked((current - value).abs() < 0.01))
    })
}

/// The bar's opacity button: the opacities, under it.
fn opacity_menu(pin: &PinWindow, tx: &mut Tx) {
    tx.popup_menu(opacity_items(pin.opacity), "opacity", |pin: &mut PinWindow, picked: Option<&str>, tx: &mut Tx| pick(pin, picked, tx));
}

fn shortcut(text: &str) -> Option<Shortcut> {
    text.parse().ok()
}

fn item(id: &str, title: String, symbol: &str, key: Option<&str>) -> PopupItem {
    let item = PopupItem::new(id, title).symbol(symbol);
    match key.and_then(shortcut) {
        Some(key) => item.key_equivalent(key),
        None => item,
    }
}

/// The pin's menu (right click, and More): Copy, Save…, Edit, Copy Text, the opacity, Actual
/// Size, Click Through and Close.
fn show_menu(pin: &PinWindow, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(item("copy", tr("Copy"), "doc.on.doc", Some("cmd+c")))
        .item(item("save", tr("Save…"), "square.and.arrow.down", Some("cmd+s")))
        .item(item("edit", tr("Edit"), "slider.horizontal.3", None))
        // Not ported yet: Annotate (the annotate tool isn't on this branch).
        .separator()
        .item(item("copy-text", tr("Copy Text"), "text.viewfinder", None))
        .separator()
        .submenu(tr("Opacity"), opacity_items(pin.opacity))
        .item(item("actual-size", tr("Actual Size"), "1.magnifyingglass", Some("cmd+0")))
        .item(item("click-through", tr("Click Through"), "lock", None).checked(pin.locked))
        .separator()
        .item(item("close", tr("Close"), "xmark", Some("cmd+w")));
    tx.popup_menu(menu, at, |pin: &mut PinWindow, picked: Option<&str>, tx: &mut Tx| pick(pin, picked, tx));
}

fn pick(pin: &mut PinWindow, picked: Option<&str>, tx: &mut Tx) {
    let Some(picked) = picked else { return };
    if let Some(index) = picked.strip_prefix("opacity-").and_then(|i| i.parse::<usize>().ok()) {
        if let Some(value) = OPACITIES.get(index) {
            pin.set_opacity(*value);
        }
        return;
    }
    match picked {
        "copy" => pin.send(super::copy),
        "save" => pin.send(super::save),
        "edit" => pin.send(super::edit),
        "copy-text" => pin.send(super::copy_text),
        "actual-size" => pin.actual_size(tx),
        "click-through" => pin.send(if pin.locked { super::unlock } else { super::lock }),
        "close" => pin.send(super::close),
        _ => {}
    }
}
