//! Pinned screenshots (port of `PinController.swift` and `PinWindow.swift`): images floating
//! above the other windows, to compare or copy from. Each pin is its own overlay (never in
//! captures): drag it to move it, its edges to resize it (at its ratio), scroll or pinch to zoom
//! around the pointer; a bar on hover copies, edits, sets the opacity, the actual size or click
//! through, and closes it. While pins exist, the status menu has "Pinned Screenshots ▸".
//!
//! - `window`: one pin's overlay, its view and its events;
//! - `scenes`: headless snapshots of a pin.
//!
//! Pins follow Settings: "Show a shadow" (`pin_shows_shadow`, dropped while a pin is
//! semi-transparent) and "Show pins on all Spaces" (`pins_show_on_all_spaces`).

pub(crate) mod glyphs;
mod scenes;
mod window;

use std::time::Duration;

use clicke_core::capture_settings::CaptureSettings;
use clicke_core::image::Bitmap;
use clicke_core::pin as geometry;
use clicke_core::selection::{Rect, Size};
use clicke_core::style::ExportFormat;
use rune::{LiveRegion, OverlayHandle, OverlayInput, TrayItem, Tx};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::toast::{self, Toast};

pub(crate) use scenes::register_scenes;
use window::PinWindow;

/// The pins on screen, in `Clicke::pins`.
#[derive(Default)]
pub struct Pins {
    pins: Vec<Pin>,
    next_id: u64,
    /// "Hide All Pins": they're out of sight until shown again (or a new pin opens).
    are_hidden: bool,
}

struct Pin {
    id: u64,
    image: Bitmap,
    overlay: OverlayHandle<PinWindow>,
    /// Click-through: the pin lets clicks through to the windows below.
    locked: bool,
}

impl Pins {
    fn pin(&self, id: u64) -> Option<&Pin> {
        self.pins.iter().find(|p| p.id == id)
    }
}

/// Pins `image` in the middle of the screen under the pointer (the preview card, the island,
/// the editor).
#[allow(dead_code)] // Called by the preview card, the island and the editor.
pub fn pin_image(s: &mut Clicke, image: Bitmap, tx: &mut Tx) {
    present(s, image, false, tx);
}

/// The Pin tool: a capture just made opens over the area it came from (when that area was just
/// selected and has the image's size); any other image in the middle of the screen, each new pin
/// a little lower and to the right.
pub fn present(s: &mut Clicke, image: Bitmap, just_captured: bool, tx: &mut Tx) {
    let [width, height] = image.point_size();
    let image_size = Size::new(width, height);
    let preferred = just_captured
        .then(crate::capture::previous_area)
        .flatten()
        .and_then(|area| geometry::opens_where_captured(Some((area.rect, 0.0)), image_size));
    let display = clicke_mac::displays::under_pointer();
    let visible = display.map_or(Rect::new(0.0, 0.0, 1440.0, 900.0), |d| d.visible_frame);
    let frame = geometry::initial_frame(image_size, preferred, &visible, s.pins.pins.len());
    let settings = crate::capture::settings();
    if s.pins.are_hidden {
        show_all(s);
    }
    let id = s.pins.next_id;
    s.pins.next_id += 1;
    let app = s.handle().clone();
    let state = PinWindow::new(id, &image, frame, settings.pin_shows_shadow, Some(app));
    let overlay = s.handle().overlay(move || (window::spec(&state), state));
    overlay.fade_in(fade(0.2));
    overlay.request_keys();
    // The window exists once it's shown: then it can join the Spaces the settings ask for.
    overlay.after_presented(move |pin: &mut PinWindow, _, _| pin.send(apply_spaces));
    s.pins.pins.push(Pin { id, image, overlay, locked: false });
    crate::tray::refresh(s);
    tx.announce(tr("Pinned to the screen. Press Escape to close the pin."), LiveRegion::Polite);
}

/// A fade's length, none when Reduce Motion is on.
fn fade(seconds: f64) -> Duration {
    if clicke_mac::workspace::reduce_motion() { Duration::ZERO } else { Duration::from_secs_f64(seconds) }
}

/// Pin `id` shows on every Space or only on its own, as Settings say.
fn apply_spaces(s: &mut Clicke, id: u64, _tx: &mut Tx) {
    let all = crate::capture::settings().pins_show_on_all_spaces;
    if let Some(number) = s.pins.pin(id).and_then(|p| p.overlay.window_number()) {
        clicke_mac::spaces::set_on_all_spaces(number, all);
    }
}

/// Settings changed: every pin takes the shadow and Spaces options again.
#[allow(dead_code)] // Called by Settings ▸ Capture (settings area).
pub fn settings_changed(s: &mut Clicke, settings: &CaptureSettings) {
    for pin in &s.pins.pins {
        if let Some(number) = pin.overlay.window_number() {
            clicke_mac::spaces::set_on_all_spaces(number, settings.pins_show_on_all_spaces);
        }
        let shadow = settings.pin_shows_shadow;
        pin.overlay.update(move |w, _| w.shows_shadow = shadow);
    }
}

// MARK: - Actions

/// Close: the pin fades out and goes.
pub(crate) fn close(s: &mut Clicke, id: u64, _tx: &mut Tx) {
    let Some(index) = s.pins.pins.iter().position(|p| p.id == id) else { return };
    let pin = s.pins.pins.remove(index);
    let overlay = pin.overlay.clone();
    pin.overlay.fade_out(fade(0.15));
    pin.overlay.after_hidden(move |_, _| overlay.close());
    if s.pins.pins.is_empty() {
        s.pins.are_hidden = false;
    }
    crate::tray::refresh(s);
}

/// Copy: the image on the clipboard (as a PNG, made off the UI thread).
pub(crate) fn copy(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(image) = s.pins.pin(id).map(|p| p.image.clone()) else { return };
    let app = s.handle().clone();
    let spawned = rune::task::spawn("pin-copy", move || {
        let png = clicke_mac::imageio::encode(&image, ExportFormat::Png, 1.0).ok();
        app.update(move |s, tx| {
            if png.is_some_and(|png| clicke_mac::pasteboard::write_png(&png, None)) {
                toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
            } else {
                toast::show(s, tx, Toast::error(tr("Couldn’t Copy the Image")));
            }
        });
    });
    if spawned.is_err() {
        toast::show(s, tx, Toast::error(tr("Couldn’t Copy the Image")));
    }
}

/// Save…: the save panel, for a PNG made off the UI thread.
pub(crate) fn save(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(image) = s.pins.pin(id).map(|p| p.image.clone()) else { return };
    let app = s.handle().clone();
    let spawned = rune::task::spawn("pin-save", move || {
        let shot = crate::capture::Shot::make(image, None);
        app.update(move |s, tx| match shot {
            Some(shot) => crate::capture::present_save_panel(s, &shot, tx, |_, _, _| {}),
            None => toast::show(s, tx, Toast::error(tr("Couldn’t Save the Image"))),
        });
    });
    if spawned.is_err() {
        toast::show(s, tx, Toast::error(tr("Couldn’t Save the Image")));
    }
}

/// Edit: the image opens in the editor (the pin stays).
pub(crate) fn edit(s: &mut Clicke, id: u64, tx: &mut Tx) {
    if let Some(image) = s.pins.pin(id).map(|p| p.image.clone()) {
        crate::editor::open_image(s, image, tx);
    }
}

/// Copy Text: Capture Text on the image.
pub(crate) fn copy_text(s: &mut Clicke, id: u64, tx: &mut Tx) {
    if let Some(image) = s.pins.pin(id).map(|p| p.image.clone()) {
        crate::tools::run_on_image(s, "text.capture", image, tx);
    }
}

/// Click Through on or off. Locked, a pin lets every click through; it's unlocked from the
/// status menu, which the toast says.
pub(crate) fn set_locked(s: &mut Clicke, id: u64, locked: bool, tx: &mut Tx) {
    let Some(pin) = s.pins.pins.iter_mut().find(|p| p.id == id) else { return };
    pin.locked = locked;
    pin.overlay.set_input(if locked { OverlayInput::None } else { OverlayInput::Regions });
    pin.overlay.update(move |w, _| w.set_locked(locked));
    if locked {
        pin.overlay.release_keys();
        // Not ported yet: the island's "Pin Locked" activity (the island isn't on this branch).
        toast::show(s, tx, Toast::success(tr("Pin locked. Unlock it from the menu bar."), "lock.fill"));
    }
    crate::tray::refresh(s);
}

pub(crate) fn lock(s: &mut Clicke, id: u64, tx: &mut Tx) {
    set_locked(s, id, true, tx);
}

pub(crate) fn unlock(s: &mut Clicke, id: u64, tx: &mut Tx) {
    set_locked(s, id, false, tx);
}

/// Moves pin `id`'s window to `frame` (its image, AppKit coordinates).
pub(crate) fn place(s: &mut Clicke, id: u64, frame: Rect) {
    if let Some(pin) = s.pins.pin(id) {
        pin.overlay.set_placement(Some(window::placement(&frame)));
    }
}

// MARK: - All pins

fn show_all(s: &mut Clicke) {
    s.pins.are_hidden = false;
    for pin in &s.pins.pins {
        pin.overlay.fade_in(fade(0.15));
    }
}

fn hide_all(s: &mut Clicke) {
    s.pins.are_hidden = true;
    for pin in &s.pins.pins {
        pin.overlay.fade_out(fade(0.15));
    }
}

fn close_all(s: &mut Clicke, tx: &mut Tx) {
    let ids: Vec<u64> = s.pins.pins.iter().map(|p| p.id).collect();
    for id in ids {
        close(s, id, tx);
    }
}

fn unlock_all(s: &mut Clicke, tx: &mut Tx) {
    let ids: Vec<u64> = s.pins.pins.iter().filter(|p| p.locked).map(|p| p.id).collect();
    for id in ids {
        set_locked(s, id, false, tx);
    }
}

// MARK: - Status menu

mod id {
    pub const SHOW_ALL: &str = "pins.showAll";
    pub const HIDE_ALL: &str = "pins.hideAll";
    pub const UNLOCK_ALL: &str = "pins.unlockAll";
    pub const CLOSE_ALL: &str = "pins.closeAll";
}

/// "Pinned Screenshots ▸" while pins exist (after the tools at the top of the status menu).
pub fn menu_items(s: &Clicke) -> Vec<TrayItem> {
    if s.pins.pins.is_empty() {
        return Vec::new();
    }
    let mut items = vec![if s.pins.are_hidden {
        TrayItem::action(id::SHOW_ALL, tr("Show All Pins"))
    } else {
        TrayItem::action(id::HIDE_ALL, tr("Hide All Pins"))
    }];
    if s.pins.pins.iter().any(|p| p.locked) {
        items.push(TrayItem::action(id::UNLOCK_ALL, tr("Unlock All Pins")));
    }
    items.push(TrayItem::Separator);
    items.push(TrayItem::action(id::CLOSE_ALL, tr("Close All Pins")));
    // Not ported yet: the menu item's pin symbol and count badge (the tray has neither).
    vec![TrayItem::submenu(tr("Pinned Screenshots"), items)]
}

/// Runs a "Pinned Screenshots" item. `false` when `item` isn't one.
pub fn handle_menu_item(s: &mut Clicke, item: &str, tx: &mut Tx) -> bool {
    match item {
        id::SHOW_ALL => show_all(s),
        id::HIDE_ALL => hide_all(s),
        id::UNLOCK_ALL => unlock_all(s, tx),
        id::CLOSE_ALL => close_all(s, tx),
        _ => return false,
    }
    crate::tray::refresh(s);
    true
}
