//! Captures: Clické's area selection, window picking, full screen, and what follows (sound,
//! clipboard, auto-save, the preview card or the editor). Ports `CaptureController`,
//! `ClickeAreaCapturer`, `CaptureFlows` and `ProCapture`.
//!
//! The pixels come from ScreenCaptureKit (`clicke_mac::capture`), off the UI thread; results
//! come back through the app handle. A request waiting for its pixels is kept in
//! [`Capture::pending`], so callbacks that aren't `Send` (a tool's) never leave the UI thread.

pub(crate) mod demo;
mod export;
mod flash;
mod flow;
pub(crate) mod icons;
mod permission;
mod selection;

use clicke_core::image::Bitmap;
use clicke_core::selection::AreaSelection;
use clicke_core::settings::CaptureMode;
use rune::{App, Tx};

use crate::app::Clicke;

pub use export::{Shot, copy_to_clipboard, present_save_panel, save_to_default_folder};
// For the other areas (the tools, scrolling capture, the onboarding, the status menu): not called
// on this branch yet.
#[allow(unused_imports)]
pub use export::base_file_name;
#[allow(unused_imports)]
pub use flow::{capture_previous_area, deliver};
#[allow(unused_imports)]
pub use permission::handle_missing_access;
// The adjustable selection, for scrolling captures (and recordings).
pub(crate) use selection::{Purpose, SelectOptions, Selected, select};

/// Hook: something else presents a finished capture instead of the preview card (the notch
/// island). Returns `true` when it took the capture.
pub type PresentHook = fn(&mut Clicke, &Shot, &mut Tx) -> bool;
/// Hook: told about every finished capture, with the app it was taken in (the history).
pub type FinishedHook = fn(&mut Clicke, &Bitmap, Option<&str>, &mut Tx);
/// Hook: the onboarding's guided first capture. Returns `true` when it took the capture (then
/// neither the preview, the editor nor a confirmation shows).
pub type GuidedHook = fn(&mut Clicke, &Bitmap, &mut Tx) -> bool;

#[derive(Default)]
pub struct Capture {
    /// A capture is running: new requests are ignored.
    pub in_progress: bool,
    /// The most recent capture ("Edit Last Screenshot").
    pub last: Option<Bitmap>,
    /// The app the most recent capture was taken in (its bundle identifier).
    pub last_source_app: Option<String>,
    /// The notch island, when it's on: it shows captures before the preview card would.
    pub present_hook: Option<PresentHook>,
    /// The capture history.
    pub finished_hook: Option<FinishedHook>,
    /// The onboarding's first capture.
    pub guided_hook: Option<GuidedHook>,
    /// The request waiting for its pixels.
    pending: Option<flow::Pending>,
    /// What to do with the pixels of the selection on screen.
    delivery: Option<flow::Delivery>,
    /// The "Couldn’t Save" alert was shown this session (later failures are toasts).
    folder_alert_shown: bool,
}

/// Starts a capture unless one is running (or a selection is on screen).
pub fn start(s: &mut Clicke, mode: CaptureMode, tx: &mut Tx) {
    flow::start(s, mode, tx);
}

/// An image a tool works on, and the app it came from.
#[allow(dead_code)] // Read by the tools.
pub struct ToolInput {
    pub image: Bitmap,
    /// Bundle id of the app the user was in (not Clické).
    pub source_app: Option<String>,
}

/// What a tool does with its capture (`None`: cancelled, refused or already capturing).
pub type ToolCapture = Box<dyn FnOnce(&mut Clicke, Option<ToolInput>, &mut Tx)>;

/// Captures for a tool: no preview, clipboard, auto-save or toast, not kept as the last
/// capture. The capture sound plays if the tool settings ask for it.
#[allow(dead_code)] // Called by the tools.
pub fn capture_for_tool(s: &mut Clicke, mode: CaptureMode, tx: &mut Tx, done: ToolCapture) {
    flow::start_for_tool(s, mode, tx, done);
}

/// Whether a capture or a selection is under way.
pub fn is_busy(s: &Clicke) -> bool {
    s.capture.in_progress || s.capture.pending.is_some() || selection::is_selecting()
}

/// Whether a selection is on screen (any thread).
pub fn is_selecting() -> bool {
    selection::is_selecting()
}

/// Ends the selection on screen, if any, as if the user pressed Esc.
#[allow(dead_code)] // For the island and recordings.
pub fn cancel_selection() {
    selection::cancel();
}

/// The last confirmed selection (Capture Previous Area), kept across launches (without its
/// window).
pub fn previous_area() -> Option<AreaSelection> {
    clicke_mac::prefs::data(clicke_core::selection::previous::STORAGE_KEY).and_then(|b| clicke_core::selection::previous::decode(&b))
}

/// At launch: removes temporary capture files left by an earlier run. Headless, registers the
/// selection overlay and the preview card for snapshots (`--window selection --scene …`,
/// `--window capture-preview --scene …`); a normal run creates them when needed.
pub fn register_scenes(app: &mut App<Clicke>) {
    if rune::is_headless() {
        selection::register_scenes(app);
        crate::preview::register_scenes(app);
    } else {
        clicke_mac::capture::remove_temporary_files();
    }
}

/// The capture settings (`Pro.Capture`), as stored now.
pub fn settings() -> clicke_core::capture_settings::CaptureSettings {
    flow::capture_settings()
}

/// The app the user is working in (its bundle identifier): the frontmost one, unless it's
/// Clické itself.
pub fn source_app() -> Option<String> {
    flow::source_app()
}

/// The name of the folder captures are saved in ("Desktop").
pub fn folder_display_name(s: &Clicke) -> String {
    export::display_name(&export::default_folder(s))
}
