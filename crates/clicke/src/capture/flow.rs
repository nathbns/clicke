//! A capture from the request to the after-capture actions (ports `CaptureController.capture`,
//! `captureForTool`, `deliver`, `finish`, `AreaCapture` and `CaptureFlows.capturePreviousArea`).
//!
//! The pixels are grabbed, encoded and auto-saved on a task thread; [`grabbed`] gets the result
//! back on the UI thread and hands it to whoever asked ([`Pending`]).

use std::path::PathBuf;
use std::time::Duration;

use clicke_core::capture_settings::{self, CaptureSettings};
use clicke_core::image::Bitmap;
use clicke_core::selection::{AreaSelection, DisplayGeometry, space};
use clicke_core::settings::{AfterCaptureAction, CaptureMode};
use clicke_core::tool_settings::{self, ToolSettings};
use rune::Tx;

use super::export::{self, Shot};
use super::selection::{self, SelectOptions, Selected};
use super::{ToolCapture, ToolInput, flash, permission};
use crate::app::Clicke;
use crate::i18n::tr;
use crate::toast::{self, Toast};
use crate::{editor, preview, tray};

/// Who's waiting for the pixels.
pub(super) enum Pending {
    /// A capture: the after-capture actions follow.
    Capture,
    /// A tool's capture: the pixels go to the tool, nothing else happens.
    #[allow(dead_code)] // Made by `capture_for_tool`, which the tools call.
    Tool { source: Option<String>, done: ToolCapture },
}

/// What a grab came back with.
enum Grab {
    /// For a capture: encoded, maybe auto-saved (`Err`: the folder it couldn't be saved in).
    Shot { shot: Shot, saved: Option<Result<PathBuf, PathBuf>> },
    /// For a tool.
    Pixels(Bitmap),
    Cancelled,
    Failed(String),
}

/// What the task thread does with the pixels before handing them back.
#[derive(Clone)]
pub(super) struct Delivery {
    /// Encode, make the thumbnail (a capture, not a tool's).
    encodes: bool,
    source: Option<String>,
    /// Auto-save in this folder.
    auto_save: Option<PathBuf>,
}

pub(super) fn capture_settings() -> CaptureSettings {
    clicke_mac::prefs::data(capture_settings::STORAGE_KEY).map(|b| CaptureSettings::decode(&b)).unwrap_or_default()
}

/// The app the user is working in: the frontmost one, unless it's Clické itself.
pub(super) fn source_app() -> Option<String> {
    let own = clicke_mac::prefs::main_bundle_id();
    clicke_mac::workspace::frontmost_bundle_id().filter(|id| Some(id) != own.as_ref() && clicke_mac::workspace::frontmost_other_app().is_some())
}

/// Refuses while busy, asks for the permission when it's missing. `true` when a capture can go.
fn can_start(s: &mut Clicke, tx: &mut Tx) -> bool {
    if super::is_busy(s) {
        eprintln!("clické: ignoring a capture request: a capture is already running");
        return false;
    }
    if !clicke_mac::permission::is_granted() {
        eprintln!("clické: no Screen Recording permission: asking for it");
        permission::handle_missing_access(s, tx);
        return false;
    }
    true
}

fn delivery(s: &Clicke, encodes: bool, source: Option<String>) -> Delivery {
    let auto_save = (encodes && s.settings.auto_save_captures).then(|| export::default_folder(s));
    Delivery { encodes, source, auto_save }
}

pub(super) fn start(s: &mut Clicke, mode: CaptureMode, tx: &mut Tx) {
    if !can_start(s, tx) {
        return;
    }
    let delivery = delivery(s, true, source_app());
    s.capture.pending = Some(Pending::Capture);
    grab(s, mode, delivery, tx);
}

#[allow(dead_code)] // Through `capture_for_tool`, which the tools call.
pub(super) fn start_for_tool(s: &mut Clicke, mode: CaptureMode, tx: &mut Tx, done: ToolCapture) {
    if !can_start(s, tx) {
        done(s, None, tx);
        return;
    }
    let source = source_app();
    let delivery = delivery(s, false, source.clone());
    s.capture.pending = Some(Pending::Tool { source, done });
    grab(s, mode, delivery, tx);
}

/// Grabs the screen as `mode` asks: an area with Clické's selection (the system's when it's
/// turned off in Settings), a window with the system's window picker (as the Swift app), the
/// display under the pointer for the full screen.
fn grab(s: &mut Clicke, mode: CaptureMode, delivery: Delivery, tx: &mut Tx) {
    s.capture.in_progress = true;
    // The island steps aside until the pixels are back (`screenCaptureWillBegin` in Swift).
    crate::island::capture_will_begin(s);
    match mode {
        CaptureMode::FullScreen => {
            let display = clicke_mac::displays::under_pointer().map(|d| d.id);
            work(s, delivery, tx, move || {
                clicke_mac::windows::wait_until_menus_closed();
                let id = display.ok_or_else(|| "no display".to_string())?;
                clicke_mac::capture::capture_display(id, &clicke_mac::windows::own_overlays()).map(Some).map_err(|e| e.to_string())
            });
        }
        CaptureMode::Area if capture_settings().uses_clicke_selection => {
            s.capture.in_progress = false;
            s.capture.delivery = Some(delivery);
            selection::select(s, SelectOptions::screenshot(), selected, tx);
        }
        CaptureMode::Area | CaptureMode::Window => {
            let window = mode == CaptureMode::Window;
            work(s, delivery, tx, move || clicke_mac::capture::system_interactive(window));
        }
    }
}

/// The selection ended: grab what it selected.
fn selected(s: &mut Clicke, result: Option<Selected>, tx: &mut Tx) {
    let Some(delivery) = s.capture.delivery.take() else { return };
    let Some(result) = result else {
        grabbed(s, Grab::Cancelled, tx);
        return;
    };
    s.capture.in_progress = true;
    work(s, delivery, tx, move || image_for(&result).map(Some));
}

/// The pixels of a confirmed selection: a picked window alone, live (transparent corners, no
/// shadow); otherwise what the user saw: the frozen image, or the screen as it is now.
fn image_for(result: &Selected) -> Result<Bitmap, String> {
    if let Some(window) = result.selection.window_id {
        match clicke_mac::capture::capture_window(window) {
            Ok(bitmap) => return Ok(bitmap),
            Err(error) => eprintln!("clické: couldn't capture the window alone, capturing its area: {error}"),
        }
    }
    if let Some(frozen) = &result.frozen
        && let Some(bitmap) = crop(frozen, &result.selection.rect, &result.display)
    {
        return Ok(bitmap);
    }
    // The overlays are gone and the app the user was in is active again: let it redraw.
    std::thread::sleep(Duration::from_millis(120));
    clicke_mac::capture::capture_area(&result.selection.rect, &result.display, &clicke_mac::windows::own_overlays()).map_err(|e| e.to_string())
}

/// `rect` (global) cut out of the frozen image of `display`.
fn crop(frozen: &Bitmap, rect: &clicke_core::selection::Rect, display: &DisplayGeometry) -> Option<Bitmap> {
    let scale = frozen.width as f64 / display.frame.width;
    let area = rect.intersection(&display.frame)?;
    let pixels = space::pixel_rect(&area, display, scale)?;
    let mut bitmap = frozen.cropped([pixels.x as u32, pixels.y as u32, pixels.width as u32, pixels.height as u32])?;
    bitmap.scale = scale;
    Some(bitmap)
}

/// Runs `grab` on a task thread, then encodes and auto-saves as `delivery` says, and hands the
/// result to [`grabbed`]. `Ok(None)`: the user cancelled.
fn work(s: &mut Clicke, delivery: Delivery, tx: &mut Tx, grab: impl FnOnce() -> Result<Option<Bitmap>, String> + Send + 'static) {
    let handle = s.handle().clone();
    let spawned = rune::task::spawn("capture", move || {
        let result = run(grab, &delivery);
        handle.update(move |s, tx| grabbed(s, result, tx));
    });
    if let Err(error) = spawned {
        grabbed(s, Grab::Failed(format!("couldn't start the capture: {error}")), tx);
    }
}

fn run(grab: impl FnOnce() -> Result<Option<Bitmap>, String>, delivery: &Delivery) -> Grab {
    match grab() {
        Ok(Some(bitmap)) => prepare(bitmap, delivery),
        Ok(None) => Grab::Cancelled,
        Err(error) => Grab::Failed(error),
    }
}

/// Encodes, makes the thumbnail and auto-saves (task thread).
fn prepare(bitmap: Bitmap, delivery: &Delivery) -> Grab {
    if !delivery.encodes {
        return Grab::Pixels(bitmap);
    }
    let Some(shot) = Shot::make(bitmap, delivery.source.clone()) else { return Grab::Failed("couldn't encode the capture".into()) };
    let saved = delivery.auto_save.as_ref().map(|folder| match export::write_unique(&shot.png, &shot.base_name, folder) {
        Ok(path) => Ok(path),
        Err(error) => {
            eprintln!("clické: auto-save failed: {error}");
            Err(folder.clone())
        }
    });
    Grab::Shot { shot, saved }
}

/// The pixels are back (UI thread): to the capture or the tool that asked.
fn grabbed(s: &mut Clicke, result: Grab, tx: &mut Tx) {
    s.capture.in_progress = false;
    crate::island::capture_did_end(s, tx);
    match (s.capture.pending.take(), result) {
        (Some(Pending::Tool { source, done }), Grab::Pixels(image)) => {
            let tools = clicke_mac::prefs::data(tool_settings::STORAGE_KEY).map(|b| ToolSettings::decode(&b)).unwrap_or_default();
            if tools.plays_capture_sound && s.settings.sound_effects_enabled {
                play_sound(s);
            }
            done(s, Some(ToolInput { image, source_app: source }), tx);
        }
        (Some(Pending::Tool { done, .. }), other) => {
            report(s, &other, tx);
            done(s, None, tx);
        }
        (_, Grab::Shot { shot, saved }) => finish(s, shot, saved, tx),
        (_, other) => report(s, &other, tx),
    }
}

/// A capture that didn't come back: cancelled with Esc, refused by macOS (the permission was
/// revoked) or failed.
fn report(s: &mut Clicke, result: &Grab, tx: &mut Tx) {
    let failure = match result {
        Grab::Cancelled => None,
        Grab::Failed(error) => Some(error.as_str()),
        Grab::Shot { .. } | Grab::Pixels(_) => Some("unexpected pixels"),
    };
    if let Some(error) = failure {
        eprintln!("clické: capture failed: {error}");
    }
    if !clicke_mac::permission::is_granted() {
        permission::handle_missing_access(s, tx);
    } else if failure.is_some() {
        toast::show(s, tx, Toast::error(tr("Couldn’t Capture the Screen")));
    }
}

fn play_sound(s: &Clicke) {
    if !clicke_mac::sound::play(&s.settings.capture_sound.path(), s.settings.sound_effects_volume) {
        eprintln!("clické: couldn't play the capture sound");
    }
}

/// Applies the user's after-capture settings: sound, clipboard, history, then the preview, the
/// editor or nothing (a confirmation toast then), and the auto-save's outcome.
fn finish(s: &mut Clicke, shot: Shot, saved: Option<Result<PathBuf, PathBuf>>, tx: &mut Tx) {
    s.capture.last = Some(shot.bitmap.clone());
    s.capture.last_source_app = shot.source_app.clone();
    tray::refresh(s);
    if s.settings.sound_effects_enabled {
        play_sound(s);
    }
    let mut copied = false;
    if s.settings.copy_to_clipboard {
        copied = export::copy_to_clipboard(&shot);
        if !copied {
            toast::show(s, tx, Toast::error(tr("Couldn’t Copy the Screenshot")));
        }
    }
    if let Some(hook) = s.capture.finished_hook {
        hook(s, &shot.bitmap, shot.source_app.as_deref(), tx);
    }
    // The welcome guide's first capture opens in the editor, with its tour.
    let guided = s.capture.guided_hook.is_some_and(|hook| hook(s, &shot.bitmap, tx));
    let action = if guided { AfterCaptureAction::Nothing } else { s.settings.after_capture_action };
    match action {
        AfterCaptureAction::ShowPreview => {
            // The notch island, when it's on, shows the capture instead of the card.
            let presented = s.capture.present_hook.is_some_and(|hook| hook(s, &shot, tx));
            if !presented {
                preview::show(s, shot.clone(), tx);
            }
        }
        AfterCaptureAction::OpenEditor => editor::open_image(s, shot.bitmap.clone(), tx),
        AfterCaptureAction::Nothing => {}
    }
    let saved_folder = match saved {
        Some(Err(folder)) => {
            export::present_folder_save_failure(s, &folder, tx);
            return;
        }
        Some(Ok(path)) => path.parent().map(PathBuf::from),
        None => None,
    };
    // Without a preview or the editor, a toast is the only sign that something happened.
    if s.settings.after_capture_action == AfterCaptureAction::Nothing && !guided {
        confirm_silent_capture(s, copied, saved_folder, tx);
    }
}

fn confirm_silent_capture(s: &mut Clicke, copied: bool, saved_folder: Option<PathBuf>, tx: &mut Tx) {
    let (message, icon) = match (copied, saved_folder) {
        (true, Some(folder)) => (crate::i18n::trf("Copied and Saved to “%@”", &[&export::display_name(&folder)]), "checkmark.circle.fill"),
        (true, None) => (tr("Copied to Clipboard"), "doc.on.clipboard.fill"),
        (false, Some(folder)) => (export::saved_message(&folder), "checkmark.circle.fill"),
        (false, None) => return,
    };
    toast::show(s, tx, Toast::success(message, icon));
}

/// Handles an image captured some other way (by a tool, after a timer, while scrolling) like a
/// capture: sound, clipboard, preview or editor, auto-save, as the user's settings say.
#[allow(dead_code)] // For the tools, timed and scrolling captures.
pub fn deliver(s: &mut Clicke, image: Bitmap, source_app: Option<String>, tx: &mut Tx) {
    let delivery = delivery(s, true, source_app);
    let handle = s.handle().clone();
    // Not a request of this module's: whatever capture is pending stays so.
    let spawned = rune::task::spawn("deliver", move || {
        let result = run(move || Ok(Some(image)), &delivery);
        handle.update(move |s, tx| match result {
            Grab::Shot { shot, saved } => finish(s, shot, saved, tx),
            other => report(s, &other, tx),
        });
    });
    if let Err(error) = spawned {
        report(s, &Grab::Failed(format!("couldn't start the capture: {error}")), tx);
    }
}

/// Captures the area selected last time again, without selecting it: the window alone if one
/// was picked and it's still there, else the area, with a flash over it. Without a previous
/// area (or when its display is gone), a plain area capture.
#[allow(dead_code)] // The `capture.previousArea` tool runs it.
pub fn capture_previous_area(s: &mut Clicke, tx: &mut Tx) {
    if !can_start(s, tx) {
        return;
    }
    let Some(previous) = selection::last_selection().filter(is_still_valid) else {
        start(s, CaptureMode::Area, tx);
        return;
    };
    let Some(display) = clicke_mac::displays::with_id(previous.display_id).map(|d| d.geometry()) else { return };
    let delivery = delivery(s, true, source_app());
    s.capture.pending = Some(Pending::Capture);
    s.capture.in_progress = true;
    crate::island::capture_will_begin(s);
    let handle = s.handle().clone();
    work(s, delivery, tx, move || {
        clicke_mac::windows::wait_until_menus_closed();
        let image = live_image(&previous, &display)?;
        handle.update(move |s, _| flash::show(s, previous.rect, previous.display_id));
        Ok(Some(image))
    });
}

/// `selection` as it is on screen now.
fn live_image(selection: &AreaSelection, display: &DisplayGeometry) -> Result<Bitmap, String> {
    if let Some(window) = selection.window_id {
        match clicke_mac::capture::capture_window(window) {
            Ok(bitmap) => return Ok(bitmap),
            Err(error) => eprintln!("clické: couldn't capture the window again, capturing its area: {error}"),
        }
    }
    clicke_mac::capture::capture_area(&selection.rect, display, &clicke_mac::windows::own_overlays()).map_err(|e| e.to_string())
}

/// Whether `selection` can still be captured: its display is connected and shows it.
fn is_still_valid(selection: &AreaSelection) -> bool {
    clicke_mac::displays::with_id(selection.display_id)
        .and_then(|d| d.frame.intersection(&selection.rect))
        .is_some_and(|visible| visible.width >= 4.0 && visible.height >= 4.0)
}
