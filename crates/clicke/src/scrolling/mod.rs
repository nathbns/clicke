//! Scrolling capture (port of `ScrollingCapture.swift`): select an area (adjustable, "Start"),
//! then scroll it, by hand or with Auto-Scroll: frames are grabbed about 12 times a second
//! (without any of Clické's windows), matched and stitched into one tall image, shown growing in
//! a panel beside the area. Done (or the shortcut again, or the content standing still for 3 s
//! when Settings ask for it) delivers the image like any capture; Esc stops Auto-Scroll, then
//! cancels. Frames stay in memory and go once the image is made.
//!
//! - `panel`: the side panel (preview, message, Auto-Scroll, Cancel, Done);
//! - `frame`: the area outlined on screen, the rest dimmed;
//! - `scenes`: headless snapshots with demo frames.
//!
//! The stitching itself is `clicke_core::scrolling`; the frames come from
//! `clicke_mac::scroll::AreaGrabber`, the scroll events from `clicke_mac::events`.

mod frame;
mod panel;
mod scenes;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clicke_core::scrolling::{
    self as core, AUTO_SCROLL_INTERVAL_MS, AUTO_SCROLL_STALLS, Event, FRAME_INTERVAL_MS, IDLE_TIMEOUT_SECONDS, MAXIMUM_FAILURES, MAXIMUM_HEIGHT,
    POINTER_TAKEN_BACK_DISTANCE, PREVIEW_INTERVAL_MS, PanelState, Progress, SCROLLBAR_ZONE_POINTS, StartDecision, StitchingEngine,
};
use clicke_core::selection::{Point, Rect};
use clicke_mac::displays::Display;
use rune::{LiveRegion, OverlayHandle, Shortcut, ShortcutId, Tx};

use crate::app::Clicke;
use crate::capture::{Purpose, SelectOptions, Selected};
use crate::i18n::tr;
use crate::toast::{self, Toast};

pub(crate) use scenes::register_scenes;

/// Hook: the notch island shows the capture's activity ("Scrolling Capture", its height, Done
/// and Cancel). `None`: the capture ended.
pub type ActivityHook = fn(&mut Clicke, Option<Activity>, &mut Tx);

/// What the island shows while a scrolling capture runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub title: String,
    pub detail: String,
    pub symbol: &'static str,
}

/// The scrolling capture's state, in `Clicke::scrolling`.
#[derive(Default)]
pub struct Scrolling {
    /// Its area is being selected.
    selecting: bool,
    /// The app the user was in when it was asked for (until the area is chosen).
    pending_source: Option<String>,
    session: Option<Session>,
    next_id: u64,
    /// The notch island, when it's on.
    pub activity_hook: Option<ActivityHook>,
}

/// Shared with the capture thread.
struct Shared {
    stop: AtomicBool,
    engine: Mutex<StitchingEngine>,
}

/// One scrolling capture on screen.
struct Session {
    id: u64,
    /// Global AppKit coordinates.
    area: Rect,
    source_app: Option<String>,
    shared: Arc<Shared>,
    frame: OverlayHandle<frame::FrameOverlay>,
    panel: OverlayHandle<panel::PanelOverlay>,
    state: PanelState,
    height: usize,
    has_moved: bool,
    /// Frames that moved the content (Auto-Scroll watches it to find the end).
    movement_count: u64,
    last_movement: Instant,
    /// Auto-Scroll is on: its run (a newer run replaces it).
    auto_scroll: Option<u64>,
    /// "Too fast" shows: its run.
    warning: u64,
    escape: Option<ShortcutId>,
}

/// How a capture ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    Done,
    Cancelled,
    Failed,
}

/// The tool's entry: starts a scrolling capture; while one runs, finishes it. Ignored while
/// another capture or selection is on screen.
pub fn start_or_finish(s: &mut Clicke, tx: &mut Tx) {
    let is_other = crate::capture::is_busy(s);
    match core::decision(s.scrolling.selecting, s.scrolling.session.is_some(), is_other) {
        StartDecision::FinishCurrent => return finish(s, tx),
        StartDecision::Ignore => return eprintln!("clické: ignoring a scrolling capture request: another capture is running"),
        StartDecision::Start => {}
    }
    if !clicke_mac::permission::is_granted() {
        crate::capture::handle_missing_access(s, tx);
        return;
    }
    let source_app = crate::capture::source_app();
    s.scrolling.selecting = true;
    let options = SelectOptions {
        purpose: Purpose::Adjusted,
        allows_windows: true,
        allows_full_screen: false,
        is_adjustable: true,
        confirm_title: Some(tr("Start")),
        confirm_symbol: Some("arrow.down"),
        accessory: None,
        initial_rect: None,
        minimum_size: core::MINIMUM_AREA,
        // What's captured next is the live screen.
        freezes_screen: Some(false),
    };
    s.scrolling.pending_source = source_app;
    crate::capture::select(s, options, selected, tx);
}

/// The area is chosen (`None`: cancelled): the capture starts.
fn selected(s: &mut Clicke, selected: Option<Selected>, tx: &mut Tx) {
    s.scrolling.selecting = false;
    let source_app = s.scrolling.pending_source.take();
    let Some(selected) = selected else { return };
    let Some(display) = clicke_mac::displays::with_id(selected.display.display_id) else { return };
    begin(s, selected.selection.rect, display, source_app, tx);
}

fn begin(s: &mut Clicke, area: Rect, display: Display, source_app: Option<String>, tx: &mut Tx) {
    let id = s.scrolling.next_id;
    s.scrolling.next_id += 1;
    let app = s.handle().clone();
    // The panel shows the preview at its size, in the display's pixels.
    let preview_width = (panel::PREVIEW_WIDTH * display.scale).round() as usize;
    let scrollbar_zone = (SCROLLBAR_ZONE_POINTS * display.scale).round() as usize;
    let shared = Arc::new(Shared { stop: AtomicBool::new(false), engine: Mutex::new(StitchingEngine::new(MAXIMUM_HEIGHT, preview_width, scrollbar_zone)) });
    let frame = frame::show(s, area, &display);
    let panel = panel::show(s, &area, &display, app.clone());
    let escape = "escape".parse::<Shortcut>().ok().and_then(|shortcut| s.handle().register_shortcut(shortcut, escape_pressed).ok());
    s.scrolling.session = Some(Session {
        id,
        area,
        source_app,
        shared: shared.clone(),
        frame,
        panel,
        state: PanelState::Waiting,
        height: 0,
        has_moved: false,
        movement_count: 0,
        last_movement: Instant::now(),
        auto_scroll: None,
        warning: 0,
        escape,
    });
    show_activity(s, tx);
    tx.announce(tr("Scrolling capture started. Scroll down slowly, then choose Done."), LiveRegion::Assertive);

    let geometry = display.geometry();
    let spawned = rune::task::spawn("scrolling-capture", move || capture_loop(id, area, geometry, shared, app));
    if spawned.is_err() {
        end(s, id, Ending::Failed, tx);
    }
}

/// Grabs the area every 80 ms until stopped; frames go to the engine, progress to the UI thread.
fn capture_loop(id: u64, area: Rect, display: clicke_core::selection::DisplayGeometry, shared: Arc<Shared>, app: rune::AppHandle<Clicke>) {
    let grabber = match clicke_mac::scroll::AreaGrabber::new(&area, &display) {
        Ok(grabber) => grabber,
        Err(error) => {
            eprintln!("clické: couldn't start the scrolling capture: {error}");
            return app.update(move |s, tx| end(s, id, Ending::Failed, tx));
        }
    };
    let interval = Duration::from_millis(FRAME_INTERVAL_MS);
    let mut last_preview: Option<Instant> = None;
    let mut failures = 0;
    while !shared.stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        // A selection or another capture is on screen: its interface would be over the content.
        if crate::capture::is_selecting() {
            app.update(move |s, _| {
                if let Some(session) = s.scrolling.session.as_mut().filter(|x| x.id == id) {
                    session.last_movement = Instant::now();
                }
            });
        } else {
            match grabber.grab(Duration::from_secs(2)) {
                Ok(image) => {
                    failures = 0;
                    if shared.stop.load(Ordering::SeqCst) {
                        return;
                    }
                    let wants_preview = last_preview.is_none_or(|t| t.elapsed() >= Duration::from_millis(PREVIEW_INTERVAL_MS));
                    let progress = shared.engine.lock().unwrap_or_else(PoisonError::into_inner).add(&image, wants_preview);
                    if progress.preview.is_some() {
                        last_preview = Some(Instant::now());
                    }
                    app.update(move |s, tx| apply(s, id, progress, tx));
                }
                Err(error) => {
                    failures += 1;
                    eprintln!("clické: a scrolling frame failed: {error}");
                    if failures >= MAXIMUM_FAILURES {
                        return app.update(move |s, tx| {
                            let moved = s.scrolling.session.as_ref().is_some_and(|x| x.has_moved);
                            end(s, id, if moved { Ending::Done } else { Ending::Failed }, tx);
                        });
                    }
                }
            }
        }
        if let Some(rest) = interval.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// What a frame did: the preview, the height, the message; the end when the content stands
/// still (Settings) or the image is as tall as it gets.
fn apply(s: &mut Clicke, id: u64, progress: Progress, tx: &mut Tx) {
    let Some(session) = s.scrolling.session.as_mut().filter(|x| x.id == id) else { return };
    let mut changed = false;
    if let Some(preview) = progress.preview {
        session.panel.update(move |p, _| p.set_preview(&preview));
        if session.height != progress.height {
            session.height = progress.height;
            changed = true;
        }
    }
    match progress.event {
        Event::First => {}
        Event::Grew(_) | Event::Moved => {
            session.last_movement = Instant::now();
            session.has_moved = true;
            session.movement_count += 1;
            if matches!(session.state, PanelState::Waiting | PanelState::TooFast) {
                session.state = PanelState::Scrolling;
                changed = true;
            }
        }
        Event::Unchanged => {
            let idle = session.last_movement.elapsed().as_secs_f64();
            let finishes = crate::capture::settings().scrolling_finishes_when_idle;
            if session.has_moved && session.auto_scroll.is_none() && finishes && idle >= IDLE_TIMEOUT_SECONDS {
                return end(s, id, Ending::Done, tx);
            }
        }
        Event::TooFast => {
            session.state = PanelState::TooFast;
            session.warning += 1;
            let warning = session.warning;
            changed = true;
            let app = s.handle().clone();
            let _ = rune::task::spawn_after("scrolling-too-fast", Duration::from_secs_f64(core::TOO_FAST_SECONDS), move || {
                app.update(move |s, tx| {
                    let Some(session) = s.scrolling.session.as_mut().filter(|x| x.id == id && x.warning == warning) else { return };
                    if session.state == PanelState::TooFast {
                        session.state = if session.has_moved { PanelState::Scrolling } else { PanelState::Waiting };
                        refresh(s, tx);
                    }
                });
            });
        }
        Event::LimitReached => {
            session.state = PanelState::LimitReached;
            refresh(s, tx);
            toast::show(s, tx, Toast::success(tr("Stopped at the Maximum Height"), "arrow.down.to.line"));
            return end(s, id, Ending::Done, tx);
        }
    }
    if changed {
        refresh(s, tx);
    }
}

/// The panel and the island show the session's state.
fn refresh(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = &s.scrolling.session else { return };
    let (state, height, auto) = (session.state, session.height, session.auto_scroll.is_some());
    session.panel.update(move |p, _| p.set_status(state, height, auto));
    show_activity(s, tx);
}

fn show_activity(s: &mut Clicke, tx: &mut Tx) {
    let (Some(hook), Some(session)) = (s.scrolling.activity_hook, &s.scrolling.session) else { return };
    let detail = if session.height > 0 { panel::height_text(session.height) } else { tr("Scroll down slowly") };
    hook(s, Some(Activity { title: tr("Scrolling Capture"), detail, symbol: "rectangle.expand.vertical" }), tx);
}

// MARK: - Auto-Scroll

/// The panel's Auto-Scroll button: starts or stops it. Without the Accessibility permission,
/// macOS is asked (its prompt shows the first time) and the panel says where to allow it.
pub(crate) fn toggle_auto_scroll(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = s.scrolling.session.as_mut() else { return };
    if session.auto_scroll.is_some() {
        return stop_auto_scroll(s, tx);
    }
    if !clicke_mac::events::can_post_events() {
        clicke_mac::events::request_post_events();
        session.state = PanelState::NeedsAccessibility;
        return refresh(s, tx);
    }
    session.warning += 1;
    let run = session.warning;
    session.auto_scroll = Some(run);
    session.state = PanelState::AutoScrolling;
    let target = Point::new(session.area.mid_x(), session.area.mid_y());
    clicke_mac::events::move_pointer(target);
    let id = session.id;
    refresh(s, tx);
    auto_scroll_step(s, id, run, None, 0, tx);
}

/// One Auto-Scroll step: stops when the user takes the mouse back or the content stops moving
/// (its end: the capture is done), else scrolls a share of the area and comes back in 450 ms.
fn auto_scroll_step(s: &mut Clicke, id: u64, run: u64, before: Option<u64>, stalls: u32, tx: &mut Tx) {
    let Some(session) = s.scrolling.session.as_ref().filter(|x| x.id == id && x.auto_scroll == Some(run)) else { return };
    let stalls = match before {
        Some(before) if before == session.movement_count => stalls + 1,
        _ => 0,
    };
    if stalls >= AUTO_SCROLL_STALLS {
        return end(s, id, Ending::Done, tx);
    }
    let target = Point::new(session.area.mid_x(), session.area.mid_y());
    if clicke_mac::displays::pointer().distance(target) > POINTER_TAKEN_BACK_DISTANCE {
        return stop_auto_scroll(s, tx);
    }
    let count = session.movement_count;
    let step = core::auto_scroll_step(session.area.height, crate::capture::settings().auto_scroll_speed);
    clicke_mac::events::scroll(step, target);
    let app = s.handle().clone();
    let _ = rune::task::spawn_after("auto-scroll", Duration::from_millis(AUTO_SCROLL_INTERVAL_MS), move || {
        app.update(move |s, tx| auto_scroll_step(s, id, run, Some(count), stalls, tx));
    });
}

fn stop_auto_scroll(s: &mut Clicke, tx: &mut Tx) {
    let Some(session) = s.scrolling.session.as_mut() else { return };
    if session.auto_scroll.take().is_some() {
        session.state = if session.has_moved { PanelState::Scrolling } else { PanelState::Waiting };
        session.last_movement = Instant::now();
        refresh(s, tx);
    }
}

/// Esc (a global shortcut while the capture runs): stops Auto-Scroll, else cancels.
fn escape_pressed(s: &mut Clicke, tx: &mut Tx) {
    match &s.scrolling.session {
        Some(session) if session.auto_scroll.is_some() => stop_auto_scroll(s, tx),
        Some(_) => cancel(s, tx),
        None => {}
    }
}

// MARK: - Ending

/// Done: the image is made with what's been captured so far.
pub fn finish(s: &mut Clicke, tx: &mut Tx) {
    if let Some(id) = s.scrolling.session.as_ref().map(|x| x.id) {
        end(s, id, Ending::Done, tx);
    }
}

/// Cancel: nothing is kept.
pub fn cancel(s: &mut Clicke, tx: &mut Tx) {
    if let Some(id) = s.scrolling.session.as_ref().map(|x| x.id) {
        end(s, id, Ending::Cancelled, tx);
    }
}

fn end(s: &mut Clicke, id: u64, ending: Ending, tx: &mut Tx) {
    if s.scrolling.session.as_ref().is_none_or(|x| x.id != id) {
        return;
    }
    let Some(session) = s.scrolling.session.take() else { return };
    session.shared.stop.store(true, Ordering::SeqCst);
    if let Some(escape) = session.escape {
        let _ = s.handle().unregister_shortcut(escape);
    }
    session.frame.close();
    session.panel.close();
    if let Some(hook) = s.scrolling.activity_hook {
        hook(s, None, tx);
    }
    match ending {
        Ending::Done => deliver(s, session.shared, session.source_app, tx),
        Ending::Cancelled => {}
        Ending::Failed => toast::show(s, tx, Toast::error(tr("Couldn’t Capture the Screen"))),
    }
}

/// The image is made off the UI thread (the frames go with it), then delivered like a capture.
fn deliver(s: &mut Clicke, shared: Arc<Shared>, source_app: Option<String>, tx: &mut Tx) {
    if !shared.engine.lock().unwrap_or_else(PoisonError::into_inner).has_frames() {
        toast::show(s, tx, Toast::error(tr("Nothing Was Captured")));
        return;
    }
    // Not ported yet: the island's "Finishing Scrolling Capture" activity.
    let app = s.handle().clone();
    let spawned = rune::task::spawn("scrolling-finish", move || {
        let image = shared.engine.lock().unwrap_or_else(PoisonError::into_inner).finish();
        app.update(move |s, tx| match image {
            Some(image) => crate::capture::deliver(s, image, source_app, tx),
            None => toast::show(s, tx, Toast::error(tr("Couldn’t Capture the Screen"))),
        });
    });
    if spawned.is_err() {
        toast::show(s, tx, Toast::error(tr("Couldn’t Capture the Screen")));
    }
}
