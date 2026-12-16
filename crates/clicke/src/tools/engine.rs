//! Runs tools: gets their image (a capture, the clipboard, the last screenshot, or one given by
//! the editor), runs them off the UI thread, shows their progress after 400 ms and presents what
//! they found. One run per tool at a time; Vision itself runs at most two requests at once.

use clicke_core::cancel::Cancel;
use clicke_core::image::Bitmap;
use clicke_core::settings::CaptureMode;
use clicke_core::tools::presentation::{PROGRESS_DELAY, Representation, TextFormat};
use clicke_core::tools::{ToolCaptureMode, ToolDescriptor};
use rune::Tx;

use super::results::{Action, Outcome, ToolError};
use super::{hud, panels, registry};
use crate::app::Clicke;
use crate::capture;
use crate::i18n::{tr, trf};

/// A run in progress.
pub struct Job {
    pub tool: &'static str,
    /// The tool's title without its ellipsis.
    pub title: String,
    pub cancel: Cancel,
}

/// Where a tool's image comes from.
#[derive(Clone, Debug)]
pub enum Input {
    /// A new capture of the tool's kind (an area for Capture Text).
    Capture,
    Clipboard,
    LastCapture,
    /// An image the caller already has (editor, preview).
    Image(Bitmap),
}

/// Runs tool `id` on `input`. A tool that's already running ignores the request.
pub fn invoke(s: &mut Clicke, id: &str, input: Input, tx: &mut Tx) {
    let Some(descriptor) = registry::descriptor(id) else {
        hud::show_message(s, tr("This tool isn’t available in this version of Clické."), "exclamationmark.triangle.fill", true, tx);
        return;
    };
    if s.tools.jobs.values().any(|j| j.tool == descriptor.id) {
        return;
    }
    // Tools that take no image start on their own.
    if let Some(begin) = registry::starter(descriptor.id) {
        return begin(s, tx);
    }
    match input {
        Input::Image(image) => start(s, descriptor, image, false, tx),
        Input::Capture => match capture_mode(descriptor.capture_mode) {
            Some(mode) => capture::capture_for_tool(
                s,
                mode,
                tx,
                Box::new(move |s, input, tx| {
                    if let Some(input) = input {
                        start(s, descriptor, input.image, true, tx);
                    }
                }),
            ),
            // A tool that only works on an existing image: the last capture.
            None => invoke(s, id, Input::LastCapture, tx),
        },
        Input::LastCapture => match s.capture.last.clone() {
            Some(image) => start(s, descriptor, image, false, tx),
            None => hud::show_message(s, tr("Take a Screenshot First"), "camera.viewfinder", false, tx),
        },
        Input::Clipboard => match clicke_mac::pasteboard::read_image() {
            Some(image) => start(s, descriptor, image, false, tx),
            None => hud::show_message(s, tr("No Image on the Clipboard"), "doc.on.clipboard", false, tx),
        },
    }
}

/// The capture to run when a tool is invoked without an image.
fn capture_mode(mode: ToolCaptureMode) -> Option<CaptureMode> {
    match mode {
        ToolCaptureMode::Area => Some(CaptureMode::Area),
        ToolCaptureMode::Window => Some(CaptureMode::Window),
        ToolCaptureMode::FullScreen => Some(CaptureMode::FullScreen),
        ToolCaptureMode::None | ToolCaptureMode::Standalone => None,
    }
}

/// Runs a tool on `image` (`captured`: just captured for it).
fn start(s: &mut Clicke, descriptor: ToolDescriptor, image: Bitmap, captured: bool, tx: &mut Tx) {
    if s.tools.jobs.values().any(|j| j.tool == descriptor.id) {
        return;
    }
    // Tools that show the image themselves (a pin) need no work off the UI thread.
    if let Some(show) = registry::presenter(descriptor.id) {
        return show(s, image, captured, tx);
    }
    let Some(app) = s.handle.clone() else { return };
    s.tools.next_job += 1;
    let job = s.tools.next_job;
    let cancel = Cancel::new();
    let title = tr(ToolDescriptor::plain_title(descriptor.title));
    s.tools.jobs.insert(job, Job { tool: descriptor.id, title, cancel: cancel.clone() });
    s.tools.busy = true;
    let _ = tx;

    // Fast runs show no progress.
    let progress_app = app.clone();
    let _ = rune::task::spawn_after("tool-progress", PROGRESS_DELAY, move || {
        progress_app.update(move |s, tx| {
            if let Some(running) = s.tools.jobs.get(&job) {
                let title = running.title.clone();
                hud::show_progress(s, job, title, tx);
            }
        });
    });

    let run = registry::runner(descriptor.id);
    let spawned = rune::task::spawn("tool-run", move || {
        let result = match run {
            Some(run) => run(&image, &cancel),
            None => Err(ToolError::Unexpected),
        };
        let result = if cancel.is_cancelled() { Err(ToolError::Cancelled) } else { result };
        app.update(move |s, tx| finish(s, job, descriptor, result, tx));
    });
    if spawned.is_err() {
        s.tools.jobs.remove(&job);
        s.tools.busy = !s.tools.jobs.is_empty();
        failed(s, descriptor, tx);
    }
}

fn finish(s: &mut Clicke, job: u64, descriptor: ToolDescriptor, result: Result<Outcome, ToolError>, tx: &mut Tx) {
    let Some(running) = s.tools.jobs.remove(&job) else { return };
    s.tools.busy = !s.tools.jobs.is_empty();
    hud::hide_progress(s, job, tx);
    // A result arriving after the user cancelled is dropped.
    if running.cancel.is_cancelled() {
        return;
    }
    match result {
        Ok(outcome) => present(s, &descriptor, outcome, tx),
        Err(ToolError::Cancelled) => {}
        Err(ToolError::NothingFound(message)) => hud::show_message(s, message, "magnifyingglass", false, tx),
        Err(ToolError::Failed(message)) => hud::show_message(s, message, "exclamationmark.triangle.fill", true, tx),
        Err(ToolError::Unexpected) => failed(s, descriptor, tx),
    }
}

/// "Couldn’t Complete “Capture Text”".
fn failed(s: &mut Clicke, descriptor: ToolDescriptor, tx: &mut Tx) {
    let title = tr(ToolDescriptor::plain_title(descriptor.title));
    hud::show_message(s, trf("Couldn’t Complete “%@”", &[&title]), "exclamationmark.triangle.fill", true, tx);
}

/// Shows a result: the bar for short text (or text copied right away), the text panel for long
/// text, the codes panel for codes.
pub fn present(s: &mut Clicke, descriptor: &ToolDescriptor, outcome: Outcome, tx: &mut Tx) {
    let title = tr(ToolDescriptor::plain_title(descriptor.title));
    match outcome {
        Outcome::Text(result) if result.uses_bar() => {
            let (copied, failed) = if result.copies_immediately {
                // The bar says when copying failed, and offers to copy again.
                if copy(&result.primary) { (Some(0), false) } else { (None, true) }
            } else {
                (None, false)
            };
            hud::show_text(s, result, title, descriptor.symbol, copied, failed, tx);
        }
        Outcome::Text(result) => panels::show_text(s, result, title, 0),
        Outcome::Summary(summary) => hud::show_summary(s, summary, tx),
        Outcome::Codes(codes) => {
            let copied = super::codes::copy_single(&codes);
            panels::show_codes(s, codes, copied);
        }
    }
}

/// Runs a summary's button.
pub fn perform(s: &mut Clicke, action: Action, tx: &mut Tx) {
    match action {
        Action::OpenUrl(url) => {
            // Only the schemes Clické hands to other apps (web, mail, phone, maps…).
            if let Some(url) = clicke_core::codes::Url::parse(&url) {
                clicke_mac::handoff::open(&url);
            }
        }
        Action::CopyLink { text, secret } => {
            if super::codes::write_text(&text, secret) {
                hud::show_copied(s, tr("Copied Link"), tx);
            } else {
                hud::show_message(s, tr("Couldn’t Copy the Link"), "exclamationmark.triangle.fill", true, tx);
            }
        }
    }
}

/// Copies a text result: plain text for every app, plus the typed flavor of tables and Markdown
/// so spreadsheets and editors paste them natively.
pub fn copy(representation: &Representation) -> bool {
    use clicke_mac::text_pasteboard::{Flavor, write_typed};
    let flavor = match representation.format {
        TextFormat::Tsv => Some(Flavor::Tsv),
        TextFormat::Csv => Some(Flavor::Csv),
        TextFormat::Markdown => Some(Flavor::Markdown),
        TextFormat::Plain | TextFormat::Code(_) => None,
    };
    write_typed(&representation.text, flavor)
}
