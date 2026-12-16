//! The floating capture preview (ports `CapturePreviewController` and `CapturePreviewView`): a
//! floating card with the capture's thumbnail in the bottom-right corner of the screen, for 6
//! seconds (paused while hovered). Hovering shows Close, Edit, Copy and Save…; a click opens the
//! editor, a drag drops the PNG into another app, a right click shows the same commands.
//!
//! The cards live in one overlay (newest at the bottom, 3 at most); the app keeps the captures
//! behind them, the overlay only their thumbnails.

mod scenes;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clicke_core::capture::preview::{self as metrics, DISPLAY_SECONDS, MARGIN, MAX_PER_SCREEN};
use rune::{
    AppHandle, DisplayTarget, LiveRegion, NativeDisplayId, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec,
    Pixels, Tx,
};

use crate::app::Clicke;
use crate::capture::{self, Shot};
use crate::i18n::tr;
use crate::toast::{self, Toast};

pub(crate) use scenes::register_scenes;

/// The overlay's size: room for three of the largest cards.
const STACK_SIZE: [f64; 2] = [
    metrics::MAX_IMAGE_SIZE[0] + 2.0 * metrics::PADDING,
    (metrics::MAX_IMAGE_SIZE[1] + 2.0 * metrics::PADDING) * MAX_PER_SCREEN as f64 + metrics::SPACING * (MAX_PER_SCREEN - 1) as f64,
];
/// `NSWindow.Level.floating`.
const FLOATING_LEVEL: isize = 3;

#[derive(Default)]
pub struct Preview {
    /// A preview is on screen.
    pub is_showing: bool,
    overlay: Option<OverlayHandle<Cards>>,
    /// The captures behind the cards, oldest first.
    shots: Vec<(u64, Shot)>,
    next_id: u64,
}

/// The cards on screen (the overlay's state).
pub(crate) struct Cards {
    cards: Vec<Card>,
    /// `None` in headless scenes.
    app: Option<AppHandle<Clicke>>,
    /// "Desktop": where "Save to “Desktop”" saves.
    folder_name: String,
}

pub(crate) struct Card {
    id: u64,
    thumbnail: Pixels,
    /// The thumbnail's size in the card, in points.
    image_size: [f64; 2],
    card_size: [f64; 2],
    /// When the card goes (the overlay's clock); `None` while paused.
    deadline: Option<f64>,
    /// Seconds left when it was paused.
    remaining: f64,
    hovered: bool,
    /// A save panel or a drag is under way.
    busy: bool,
    /// Asked the app to dismiss it.
    leaving: bool,
    png: Arc<Vec<u8>>,
    /// The PNG written for dragging (once ready).
    drag_file: Option<PathBuf>,
}

impl Card {
    fn new(id: u64, shot: &Shot) -> Card {
        let thumbnail = Pixels::from_shared(shot.thumbnail.width, shot.thumbnail.height, shot.thumbnail.rgba.clone());
        let image_size = metrics::thumbnail_size(shot.bitmap.point_size());
        Card {
            id,
            thumbnail,
            image_size,
            card_size: metrics::card_size(image_size),
            deadline: None,
            remaining: DISPLAY_SECONDS,
            hovered: false,
            busy: false,
            leaving: false,
            png: shot.png.clone(),
            drag_file: None,
        }
    }

    fn paused(&self) -> bool {
        self.hovered || self.busy
    }

    /// Stops the countdown (hover, a save panel, a drag).
    fn pause(&mut self, clock: f64) {
        if let Some(deadline) = self.deadline.take() {
            self.remaining = (deadline - clock).max(0.0);
        }
    }

    /// Starts it again, with at least 2 seconds left.
    fn resume(&mut self, clock: f64, tx: &mut Tx) {
        if self.paused() || self.deadline.is_some() {
            return;
        }
        let deadline = clock + metrics::remaining_after_pause(self.remaining);
        self.deadline = Some(deadline);
        tx.wake_at(deadline);
    }
}

impl Cards {
    fn card(&mut self, id: u64) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.id == id)
    }

    /// Runs `action` on the app for card `id`.
    fn send(&self, id: u64, action: fn(&mut Clicke, u64, &mut Tx)) {
        if let Some(app) = &self.app {
            app.update(move |s, tx| action(s, id, tx));
        }
    }
}

/// Shows `shot` in a new card (the oldest goes past three).
pub fn show(s: &mut Clicke, shot: Shot, tx: &mut Tx) {
    let id = s.preview.next_id;
    s.preview.next_id += 1;
    let card = Card::new(id, &shot);
    write_drag_file(s, id, &shot);
    s.preview.shots.push((id, shot));
    let overflow: Vec<u64> = s.preview.shots.iter().rev().skip(MAX_PER_SCREEN).map(|(id, _)| *id).collect();
    s.preview.shots.retain(|(id, _)| !overflow.contains(id));

    let folder_name = capture::folder_display_name(s);
    let was_showing = s.preview.is_showing;
    let overlay = overlay(s);
    if !was_showing {
        place(&overlay);
    }
    overlay.update(move |cards, tx| {
        cards.cards.retain(|c| !overflow.contains(&c.id));
        cards.folder_name = folder_name;
        let mut card = card;
        let deadline = tx.clock() + DISPLAY_SECONDS;
        card.deadline = Some(deadline);
        tx.wake_at(deadline);
        tx.animated();
        cards.cards.push(card);
    });
    overlay.fade_in(Duration::from_millis(if clicke_mac::workspace::reduce_motion() { 0 } else { 200 }));
    s.preview.is_showing = true;
    tx.announce(tr("Screenshot taken. A preview is in the bottom-right corner of the screen."), LiveRegion::Polite);
}

/// Removes every card at once (Settings turning previews off).
#[allow(dead_code)] // For Settings.
pub fn dismiss_all(s: &mut Clicke) {
    s.preview.shots.clear();
    s.preview.is_showing = false;
    if let Some(overlay) = &s.preview.overlay {
        overlay.hide();
        overlay.update(|cards, _| cards.cards.clear());
    }
}

/// The overlay, made the first time.
fn overlay(s: &mut Clicke) -> OverlayHandle<Cards> {
    if let Some(overlay) = &s.preview.overlay {
        return overlay.clone();
    }
    let app = s.handle().clone();
    let overlay = s.handle().overlay(move || (spec(), Cards { cards: Vec::new(), app: Some(app), folder_name: String::new() }));
    s.preview.overlay = Some(overlay.clone());
    overlay
}

fn spec() -> OverlaySpec<Cards> {
    let options = OverlayOptions {
        level: OverlayLevel::Status,
        input: OverlayInput::Regions,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new("capture-preview", (STACK_SIZE[0] as f32, STACK_SIZE[1] as f32), view::view)
        .options(options)
        .macos_level(FLOATING_LEVEL)
        .poll(poll)
        .max_native_materials(MAX_PER_SCREEN + 1)
}

/// In the bottom-right corner of the visible area of the screen under the pointer.
fn place(overlay: &OverlayHandle<Cards>) {
    let Some(display) = clicke_mac::displays::under_pointer() else { return };
    let visible = display.visible_frame;
    let right = visible.max_x() - display.frame.x;
    let bottom = display.frame.max_y() - visible.y;
    overlay.set_display(DisplayTarget::Native(NativeDisplayId::MacOS(display.id)));
    overlay.set_placement(Some(OverlayPlacement::Rect {
        x: (right - MARGIN - STACK_SIZE[0]) as f32,
        y: (bottom - MARGIN - STACK_SIZE[1]) as f32,
        width: STACK_SIZE[0] as f32,
        height: STACK_SIZE[1] as f32,
    }));
}

/// Writes the PNG handed to drop targets, off the UI thread.
fn write_drag_file(s: &Clicke, id: u64, shot: &Shot) {
    let png = shot.png.clone();
    let name = shot.file_name();
    let app = s.handle().clone();
    let spawned = rune::task::spawn("preview-drag-file", move || match clicke_mac::capture::write_drag_file(&png, &name) {
        Ok(path) => app.update(move |s, _| {
            if let Some(overlay) = &s.preview.overlay {
                overlay.update(move |cards, _| {
                    if let Some(card) = cards.card(id) {
                        card.drag_file = Some(path);
                    }
                });
            }
        }),
        Err(error) => eprintln!("clické: couldn't write the capture for dragging: {error}"),
    });
    if let Err(error) = spawned {
        eprintln!("clické: couldn't write the capture for dragging: {error}");
    }
}

/// Cards whose time is up ask the app to go.
fn poll(cards: &mut Cards, clock: f64, tx: &mut Tx) -> bool {
    let mut next: Option<f64> = None;
    let mut expired = Vec::new();
    for card in &mut cards.cards {
        match card.deadline {
            Some(deadline) if deadline <= clock && !card.paused() && !card.leaving => {
                card.leaving = true;
                expired.push(card.id);
            }
            Some(deadline) if !card.leaving => next = Some(next.map_or(deadline, |n: f64| n.min(deadline))),
            _ => {}
        }
    }
    if let Some(next) = next {
        tx.wake_at(next);
    }
    for id in &expired {
        cards.send(*id, dismiss);
    }
    false
}

/// The capture behind card `id`.
fn shot(s: &Clicke, id: u64) -> Option<Shot> {
    s.preview.shots.iter().find(|(shot_id, _)| *shot_id == id).map(|(_, shot)| shot.clone())
}

/// Removes card `id` (fading out the overlay with the last one).
pub(crate) fn dismiss(s: &mut Clicke, id: u64, _tx: &mut Tx) {
    s.preview.shots.retain(|(shot_id, _)| *shot_id != id);
    let last = s.preview.shots.is_empty();
    s.preview.is_showing = !last;
    let Some(overlay) = s.preview.overlay.clone() else { return };
    if last {
        overlay.fade_out(Duration::from_millis(if clicke_mac::workspace::reduce_motion() { 0 } else { 240 }));
        overlay.after_hidden(move |cards, _| cards.cards.retain(|c| c.id != id));
    } else {
        overlay.update(move |cards, tx| {
            tx.animated();
            cards.cards.retain(|c| c.id != id);
        });
    }
}

/// Edit: the capture opens in the editor.
pub(crate) fn edit(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(shot) = shot(s, id) else { return };
    dismiss(s, id, tx);
    crate::editor::open_image(s, shot.bitmap, tx);
}

/// A tool of the card's Tools menu: the card goes as the tool starts on the screenshot.
pub(crate) fn run_tool(s: &mut Clicke, id: u64, tool: &str, tx: &mut Tx) {
    let Some(shot) = shot(s, id) else { return };
    dismiss(s, id, tx);
    crate::tools::run_on_image(s, tool, shot.bitmap, tx);
}

/// Copy: to the clipboard, with a toast.
pub(crate) fn copy(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(shot) = shot(s, id) else { return };
    dismiss(s, id, tx);
    if capture::copy_to_clipboard(&shot) {
        toast::show(s, tx, Toast::success(tr("Copied to Clipboard"), "doc.on.clipboard.fill"));
    } else {
        toast::show(s, tx, Toast::error(tr("Couldn’t Copy the Screenshot")));
    }
}

/// Save…: the save panel (the card waits, under it), dismissed once saved.
pub(crate) fn save(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(shot) = shot(s, id) else { return };
    set_busy(s, id, true);
    if let Some(overlay) = &s.preview.overlay {
        overlay.set_macos_level(0);
    }
    capture::present_save_panel(s, &shot, tx, move |s, saved, tx| {
        if let Some(overlay) = &s.preview.overlay {
            overlay.set_macos_level(FLOATING_LEVEL);
        }
        end_busy(s, id, saved, tx);
    });
}

/// Save to “Desktop”: in the Settings folder, with a toast.
pub(crate) fn save_to_folder(s: &mut Clicke, id: u64, tx: &mut Tx) {
    let Some(shot) = shot(s, id) else { return };
    let saved = capture::save_to_default_folder(s, &shot, tx);
    end_busy(s, id, saved, tx);
}

/// Close.
pub(crate) fn close(s: &mut Clicke, id: u64, tx: &mut Tx) {
    dismiss(s, id, tx);
}

fn set_busy(s: &Clicke, id: u64, busy: bool) {
    if let Some(overlay) = &s.preview.overlay {
        overlay.update(move |cards, tx| {
            let clock = tx.clock();
            if let Some(card) = cards.card(id) {
                card.busy = busy;
                if busy {
                    card.pause(clock);
                } else {
                    card.resume(clock, tx);
                }
            }
        });
    }
}

/// A save or a drag ended: the card goes if it did what it was for, else counts down again.
fn end_busy(s: &mut Clicke, id: u64, done: bool, tx: &mut Tx) {
    if done {
        dismiss(s, id, tx);
    } else {
        set_busy(s, id, false);
    }
}

/// A drag of card `id` ended on a drop target.
pub(crate) fn dropped(s: &mut Clicke, id: u64, tx: &mut Tx) {
    end_busy(s, id, true, tx);
}

/// A drag of card `id` ended without a drop.
pub(crate) fn not_dropped(s: &mut Clicke, id: u64, tx: &mut Tx) {
    end_busy(s, id, false, tx);
}
