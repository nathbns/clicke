//! Clické's area selection over every display (ports `AreaSelector`, `SelectionSession` and
//! `DesktopSnapshot`): one overlay per display, the screen frozen under it when Settings ask for
//! it, drag to select, click a window or the desktop, Esc to cancel.
//!
//! The overlays share one [`Session`] (the model and what ends it). Each overlay draws a
//! [`ViewState`] the session computes for its display; an event on one overlay pushes the new
//! states to the others.

mod cursor;
mod scenes;
mod view;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use clicke_core::image::Bitmap;
use clicke_core::selection::overlay::{self as look, OverlayState, PointerLook};
use clicke_core::selection::{AreaSelection, Configuration, DisplayGeometry, Outcome, Point, Rect, SelectionModel, Size, WindowCandidate, previous};
use clicke_mac::displays::Display;
use rune::{
    AppHandle, DisplayTarget, Key, KeyEvent, KeyPolicy, LiveRegion, Modifier, NativeDisplayId, OverlayHandle, OverlayInput, OverlayLevel,
    OverlayOptions, OverlayPlacement, OverlaySpec, Pixels, TextEdit, Tx,
};

use crate::app::Clicke;
use crate::i18n::tr;

pub(super) use scenes::register_scenes;

/// What the selection is for: its tip differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Screenshot,
    /// A recording or a scrolling capture: adjust, then confirm.
    Adjusted,
}

/// The caller's option in the bar of an adjustable selection, before Cancel (a recording's
/// microphone): a switch with a title.
#[derive(Clone, Debug)]
pub(crate) struct Accessory {
    pub title: String,
    pub is_on: bool,
    /// Told when the user flips it, on the UI thread.
    pub changed: fn(&mut Clicke, bool, &mut Tx),
}

/// How the selection behaves (`AreaSelectorOptions`).
#[derive(Clone, Debug)]
pub(crate) struct SelectOptions {
    pub purpose: Purpose,
    /// A click on a window (without dragging) picks the window.
    pub allows_windows: bool,
    /// A click on the desktop (or Return over it) picks the whole display.
    pub allows_full_screen: bool,
    /// The selection stays adjustable (handles, arrows, a bar) until confirmed.
    pub is_adjustable: bool,
    /// Title of the bar's confirm button ("Capture" by default).
    pub confirm_title: Option<String>,
    /// SF Symbol of the confirm button ("camera.viewfinder" by default; "arrow.down").
    pub confirm_symbol: Option<&'static str>,
    /// The caller's option in the bar.
    pub accessory: Option<Accessory>,
    /// Where the selection starts.
    pub initial_rect: Option<Rect>,
    pub minimum_size: Size,
    /// Shows the screen frozen while selecting; `None`: as set in Settings.
    pub freezes_screen: Option<bool>,
}

impl SelectOptions {
    pub fn screenshot() -> SelectOptions {
        SelectOptions {
            purpose: Purpose::Screenshot,
            allows_windows: true,
            allows_full_screen: true,
            is_adjustable: false,
            confirm_title: None,
            confirm_symbol: None,
            accessory: None,
            initial_rect: None,
            minimum_size: Size::new(16.0, 16.0),
            freezes_screen: None,
        }
    }
}

/// A confirmed selection, with the frozen image of its display when the user saw one (what to
/// capture is then that image).
pub(crate) struct Selected {
    pub selection: AreaSelection,
    pub display: DisplayGeometry,
    pub frozen: Option<Bitmap>,
}

/// Gets the selection (`None`: cancelled) on the UI thread.
pub(crate) type Done = fn(&mut Clicke, Option<Selected>, &mut Tx);

static SELECTING: AtomicBool = AtomicBool::new(false);
static CURRENT: Mutex<Option<Arc<Mutex<Session>>>> = Mutex::new(None);
/// The last confirmed selection (Capture Previous Area); `None` until loaded.
static LAST: Mutex<Option<Option<AreaSelection>>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether a selection is on screen (or about to be).
pub(super) fn is_selecting() -> bool {
    SELECTING.load(Ordering::SeqCst)
}

/// Ends the selection on screen, if any, as if the user pressed Esc.
#[allow(dead_code)] // Through `capture::cancel_selection`.
pub(super) fn cancel() {
    let current = lock(&CURRENT).clone();
    if let Some(session) = current {
        lock(&session).finish(None);
    }
}

/// The last confirmed selection, kept across launches (without its window there).
pub(super) fn last_selection() -> Option<AreaSelection> {
    let mut last = lock(&LAST);
    *last.get_or_insert_with(super::previous_area)
}

fn remember(selection: &AreaSelection) {
    *lock(&LAST) = Some(Some(*selection));
    clicke_mac::prefs::set_data(previous::STORAGE_KEY, &previous::encode(selection));
}

/// What the overlays need, gathered off the UI thread.
struct Prepared {
    options: SelectOptions,
    displays: Vec<Display>,
    windows: Vec<WindowCandidate>,
    frozen: Vec<(u32, Bitmap)>,
    freezes: bool,
    granted: bool,
    previous_app: Option<i32>,
    done: Done,
}

/// Shows the selection over every display and hands the result to `done` (on the UI thread).
/// The screen is captured first when it's shown frozen (every display at once, at most 2 s).
pub(crate) fn select(s: &mut Clicke, options: SelectOptions, done: Done, tx: &mut Tx) {
    if SELECTING.swap(true, Ordering::SeqCst) {
        eprintln!("clické: ignoring a selection request: one is already on screen");
        done(s, None, tx);
        return;
    }
    let displays = clicke_mac::displays::all();
    if displays.is_empty() {
        SELECTING.store(false, Ordering::SeqCst);
        done(s, None, tx);
        return;
    }
    let freezes = options.freezes_screen.unwrap_or_else(|| super::flow::capture_settings().freezes_screen);
    let granted = clicke_mac::permission::is_granted();
    let previous_app = clicke_mac::workspace::frontmost_other_app();
    let handle = s.handle().clone();
    let spawned = rune::task::spawn("selection", move || {
        // Started from the status menu: it's still fading out, and mustn't be in the frozen screen.
        clicke_mac::windows::wait_until_menus_closed();
        let geometries: Vec<DisplayGeometry> = displays.iter().map(Display::geometry).collect();
        let windows = if options.allows_windows { clicke_mac::windows::candidates(&geometries, &[]) } else { Vec::new() };
        let frozen = if freezes && granted {
            let ids: Vec<u32> = displays.iter().map(|d| d.id).collect();
            clicke_mac::capture::capture_displays(&ids, &clicke_mac::windows::own_overlays(), Duration::from_secs(2))
        } else {
            Vec::new()
        };
        let prepared = Prepared { options, displays, windows, frozen, freezes, granted, previous_app, done };
        handle.update(move |s, tx| present(s, prepared, tx));
    });
    if let Err(error) = spawned {
        eprintln!("clické: couldn't start the selection: {error}");
        SELECTING.store(false, Ordering::SeqCst);
        done(s, None, tx);
    }
}

/// The tip at the bottom of the pointer's display: why the screen isn't frozen (every time), or
/// how to select (the first three times).
fn hint_text(options: &SelectOptions, freezes: bool, granted: bool) -> Option<String> {
    if !granted {
        return freezes.then(|| tr("Allow Screen Recording to freeze the screen while selecting."));
    }
    let mut settings = super::flow::capture_settings();
    if settings.selection_hints_shown >= 3 {
        return None;
    }
    settings.selection_hints_shown += 1;
    clicke_mac::prefs::set_data(clicke_core::capture_settings::STORAGE_KEY, &settings.encode());
    Some(match options.purpose {
        Purpose::Screenshot => tr("Drag to select · Click a window or the desktop · Hold Space to move · Esc to cancel"),
        Purpose::Adjusted => tr("Drag to select · Click a window · Adjust, then press Return · Esc to cancel"),
    })
}

/// How long the tip stays.
const HINT_SECONDS: u64 = 4;

fn present(s: &mut Clicke, p: Prepared, tx: &mut Tx) {
    let shows_frozen = p.freezes && !p.frozen.is_empty();
    let configuration = Configuration {
        allows_windows: p.options.allows_windows,
        allows_full_screen: p.options.allows_full_screen,
        is_adjustable: p.options.is_adjustable,
        minimum_size: p.options.minimum_size,
        ..Configuration::default()
    };
    let geometries: Vec<DisplayGeometry> = p.displays.iter().map(Display::geometry).collect();
    let model = SelectionModel::new(configuration, geometries, p.windows, clicke_mac::displays::pointer(), p.options.initial_rect);
    let hint = hint_text(&p.options, p.freezes, p.granted);
    let hint_display = model.pointer_display().map(|d| d.display_id).or(p.displays.first().map(|d| d.id));
    let mut session = Session {
        model,
        options: p.options,
        displays: p.displays,
        frozen: if shows_frozen { p.frozen } else { Vec::new() },
        overlays: Vec::new(),
        views: HashMap::new(),
        previous_app: p.previous_app,
        was_frontmost: false,
        started: Instant::now(),
        last_check: Instant::now(),
        hint: hint.zip(hint_display).map(|(text, display)| (display, text)),
        hint_until: Some(Instant::now() + Duration::from_secs(HINT_SECONDS)),
        done: Some(p.done),
        app: s.handle().clone(),
        high_contrast: clicke_mac::workspace::increase_contrast(),
        reduce_motion: clicke_mac::workspace::reduce_motion(),
    };
    let views = session.compute_views();
    session.views = views.iter().cloned().collect();
    let session = Arc::new(Mutex::new(session));
    *lock(&CURRENT) = Some(session.clone());

    let mut overlays = Vec::new();
    {
        let guard = lock(&session);
        for display in &guard.displays {
            let geometry = display.geometry();
            let frozen = guard.frozen.iter().find(|(id, _)| *id == display.id).map(|(_, b)| Pixels::from_shared(b.width, b.height, b.rgba.clone()));
            let view = views.iter().find(|(id, _)| *id == display.id).map(|(_, v)| v.clone()).unwrap_or_default();
            let shared = session.clone();
            let handle = s.handle().overlay(move || {
                let mut overlay = Overlay::still(geometry, frozen, view);
                overlay.session = Some(shared);
                (spec(&geometry), overlay)
            });
            overlays.push((display.id, handle));
        }
    }
    let key_display = lock(&session).model.pointer_display().map(|d| d.display_id);
    for (id, handle) in &overlays {
        handle.show();
        if Some(*id) == key_display {
            handle.request_keys();
        }
    }
    if key_display.is_none()
        && let Some((_, handle)) = overlays.first()
    {
        handle.request_keys();
    }
    lock(&session).overlays = overlays;
    // The pointer's look only changes for the frontmost app: the app the user is in hands
    // activation over, and gets it back afterwards.
    clicke_mac::workspace::activate_from(p.previous_app);
    tx.announce(tr("Select an area. Drag to select, click a window, then press Return. Press Escape to cancel."), LiveRegion::Assertive);
}

/// The overlay of `display`: above everything (the screen saver's level), never in captures,
/// taking every click.
fn spec(display: &DisplayGeometry) -> OverlaySpec<Overlay> {
    let options = OverlayOptions {
        display: DisplayTarget::Native(NativeDisplayId::MacOS(display.display_id)),
        placement: Some(OverlayPlacement::FullScreen),
        level: OverlayLevel::AboveOverlays,
        input: OverlayInput::All,
        keys: KeyPolicy::OnDemand,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new("selection", (display.frame.width as f32, display.frame.height as f32), view::view)
        .options(options)
        .macos_level(1000)
        .modifier_keys()
        .on_key(on_key)
        .poll(poll)
        .max_native_materials(1)
}

/// What one overlay draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ViewState {
    pub state: OverlayState,
    /// The hole glides to its new place (hovering from a window to another).
    pub glides: bool,
    pub look: PointerLookState,
    /// The tip, on the pointer's display.
    pub hint: Option<String>,
    /// An adjustable selection's bar.
    pub bar: Option<BarState>,
    pub high_contrast: bool,
}

/// [`PointerLook`] with a default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PointerLookState(pub PointerLook);

impl Default for PointerLookState {
    fn default() -> Self {
        PointerLookState(PointerLook::Crosshair)
    }
}

/// The bar of an adjustable selection (display-local frame).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BarState {
    pub frame: Rect,
    pub size: Size,
    pub keeps_ratio: bool,
    pub confirm_title: String,
    /// SF Symbol of the confirm button.
    pub confirm_symbol: &'static str,
    /// The caller's switch: its title and whether it's on.
    pub accessory: Option<(String, bool)>,
}

/// One overlay's state.
pub(super) struct Overlay {
    pub display: DisplayGeometry,
    pub frozen: Option<Pixels>,
    pub view: ViewState,
    /// The bar's width and height fields (points), following the selection unless typed in.
    pub width_field: TextEdit,
    pub height_field: TextEdit,
    /// `None` in headless scenes.
    session: Option<Arc<Mutex<Session>>>,
}

impl Overlay {
    /// An overlay with no session behind it (headless scenes).
    pub fn still(display: DisplayGeometry, frozen: Option<Pixels>, view: ViewState) -> Overlay {
        let mut overlay = Overlay { display, frozen, view, width_field: TextEdit::default(), height_field: TextEdit::default(), session: None };
        overlay.sync_fields();
        overlay
    }

    /// Shows `view` (and its size in the fields that aren't being typed in).
    fn show(&mut self, view: ViewState) {
        self.view = view;
        self.sync_fields();
    }

    /// The fields show the selection's size, unless one is being typed in.
    pub fn sync_fields(&mut self) {
        let Some(bar) = &self.view.bar else { return };
        let (width, height) = (format!("{}", bar.size.width.round() as i64), format!("{}", bar.size.height.round() as i64));
        for (field, value) in [(&mut self.width_field, width), (&mut self.height_field, height)] {
            if !field.focused && field.text != value {
                *field = TextEdit::new(value);
            }
        }
    }

    /// `(x, y)` in this overlay (points, y down) in global AppKit coordinates.
    fn global(&self, x: f32, y: f32) -> Point {
        clicke_core::selection::space::global_point(Point::new(x as f64, y as f64), &self.display)
    }
}

/// Runs `change` on the session's model, then ends the selection (an outcome) or redraws.
pub(super) fn update(o: &mut Overlay, tx: &mut Tx, change: impl FnOnce(&mut Session, &mut Tx) -> Option<Outcome>) {
    let Some(session) = o.session.clone() else { return };
    let mut session = lock(&session);
    if session.done.is_none() {
        return;
    }
    match change(&mut session, tx) {
        Some(Outcome::Confirm(selection)) => session.finish(Some(selection)),
        Some(Outcome::Cancel) => session.finish(None),
        None => session.render(o, tx),
    }
}

pub(super) fn pointer_moved(o: &mut Overlay, x: f32, y: f32, tx: &mut Tx) {
    let point = o.global(x, y);
    let mods = tx.mods();
    update(o, tx, |s, _| {
        s.model.set_modifiers(mods.shift, mods.alt);
        s.model.pointer_moved(point);
        None
    });
}

pub(super) fn mouse_down(o: &mut Overlay, x: f32, y: f32, clicks: u32, tx: &mut Tx) {
    let point = o.global(x, y);
    let mods = tx.mods();
    update(o, tx, |s, _| {
        s.hint_until = None;
        s.model.set_modifiers(mods.shift, mods.alt);
        s.model.mouse_down(point, clicks.max(1))
    });
}

pub(super) fn mouse_dragged(o: &mut Overlay, x: f32, y: f32, tx: &mut Tx) {
    let point = o.global(x, y);
    let mods = tx.mods();
    update(o, tx, |s, _| {
        // Modifiers first: the rectangle follows them right away.
        s.model.set_modifiers(mods.shift, mods.alt);
        s.model.mouse_dragged(point);
        None
    });
}

pub(super) fn mouse_up(o: &mut Overlay, x: f32, y: f32, tx: &mut Tx) {
    let point = o.global(x, y);
    let mods = tx.mods();
    update(o, tx, |s, _| {
        s.model.set_modifiers(mods.shift, mods.alt);
        s.model.mouse_up(point)
    });
}

pub(super) fn cancel_from(o: &mut Overlay, tx: &mut Tx) {
    update(o, tx, |_, _| Some(Outcome::Cancel));
}

pub(super) fn right_mouse_down(o: &mut Overlay, tx: &mut Tx) {
    update(o, tx, |s, _| Some(s.model.right_mouse_down()));
}

/// The bar's buttons.
pub(super) fn confirm(o: &mut Overlay, tx: &mut Tx) {
    update(o, tx, |s, _| s.model.confirm());
}

pub(super) fn toggle_keeps_ratio(o: &mut Overlay, tx: &mut Tx) {
    update(o, tx, |s, _| {
        s.model.keeps_ratio = !s.model.keeps_ratio;
        None
    });
}

/// Return in a size field: the selection takes the typed size (kept on its display, at least
/// the minimum), and the keyboard goes back to the selection (Return then confirms).
pub(super) fn commit_size(o: &mut Overlay, tx: &mut Tx) {
    let number = |field: &TextEdit| field.text.trim().replace(['\u{a0}', '\u{202f}', ' ', ','], "").parse::<f64>().ok().filter(|v| *v > 0.0);
    let typed = number(&o.width_field).zip(number(&o.height_field));
    o.width_field.focused = false;
    o.height_field.focused = false;
    tx.blur();
    update(o, tx, |s, _| {
        if let Some((width, height)) = typed {
            s.model.set_size(Size::new(width.round(), height.round()));
        }
        None
    });
    o.sync_fields();
}

/// The caller's switch in the bar.
pub(super) fn toggle_accessory(o: &mut Overlay, tx: &mut Tx) {
    update(o, tx, |s, _| {
        if let Some(accessory) = &mut s.options.accessory {
            accessory.is_on = !accessory.is_on;
            let (changed, is_on) = (accessory.changed, accessory.is_on);
            s.app.update(move |s, tx| changed(s, is_on, tx));
        }
        None
    });
}

fn on_key(o: &mut Overlay, key: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = tx.mods();
    let repeat = tx.key_repeat();
    update(o, tx, |s, _| {
        let model = &mut s.model;
        match &key.key {
            Key::Escape => return Some(Outcome::Cancel),
            Key::Enter => return model.confirm_from_keyboard(),
            Key::Text(text) if text == " " => {
                if !repeat {
                    model.set_space(true);
                }
            }
            Key::Tab => model.toggle_window_picking(),
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let step = if mods.shift { 10.0 } else { 1.0 };
                let (dx, dy) = match key.key {
                    Key::Left => (-step, 0.0),
                    Key::Right => (step, 0.0),
                    Key::Up => (0.0, step),
                    _ => (0.0, -step),
                };
                model.nudge(dx, dy, mods.alt);
            }
            Key::Modifier { modifier, pressed } => {
                let shift = matches!(modifier, Modifier::ShiftLeft | Modifier::ShiftRight).then_some(*pressed).unwrap_or(key.mods.shift);
                let option = matches!(modifier, Modifier::AltLeft | Modifier::AltRight).then_some(*pressed).unwrap_or(key.mods.alt);
                model.set_modifiers(shift, option);
            }
            _ => {}
        }
        None
    });
    true
}

pub(super) fn key_up(o: &mut Overlay, key: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(&key.key, Key::Text(text) if text == " ") {
        update(o, tx, |s, _| {
            s.model.set_space(false);
            None
        });
        return true;
    }
    false
}

/// Ends the selection when the user leaves it some other way: another app comes forward, a
/// display is connected or removed. Also puts the tip away after a few seconds.
fn poll(o: &mut Overlay, _clock: f64, tx: &mut Tx) -> bool {
    let Some(shared) = o.session.clone() else { return false };
    let mut session = lock(&shared);
    if session.done.is_none() {
        return false;
    }
    tx.wake_after(Duration::from_millis(250));
    if session.last_check.elapsed() < Duration::from_millis(200) {
        return false;
    }
    session.last_check = Instant::now();
    if session.left() {
        session.finish(None);
        return false;
    }
    if session.hint_until.is_some_and(|until| Instant::now() >= until) {
        session.hint_until = None;
    }
    let before = o.view.clone();
    session.render(o, tx);
    o.view != before
}

/// One selection on screen.
pub(super) struct Session {
    model: SelectionModel,
    options: SelectOptions,
    displays: Vec<Display>,
    frozen: Vec<(u32, Bitmap)>,
    overlays: Vec<(u32, OverlayHandle<Overlay>)>,
    /// What each overlay was last told to draw.
    views: HashMap<u32, ViewState>,
    /// The app the user was in: it gets the keyboard back afterwards.
    previous_app: Option<i32>,
    was_frontmost: bool,
    started: Instant,
    last_check: Instant,
    /// The tip and the display it's on.
    hint: Option<(u32, String)>,
    /// When the tip goes away (`None`: gone).
    hint_until: Option<Instant>,
    /// `None` once finished.
    done: Option<Done>,
    app: AppHandle<Clicke>,
    high_contrast: bool,
    reduce_motion: bool,
}

impl Session {
    fn compute_views(&self) -> Vec<(u32, ViewState)> {
        let bar_shows = self.options.is_adjustable && self.model.shows_adjustment_controls();
        let full_screen = tr("Full Screen");
        let pointer = PointerLookState(look::pointer_look(&self.model, self.model.pointer()));
        let selected_display = self.model.selected().map(|s| s.display.display_id);
        self.displays
            .iter()
            .map(|display| {
                let geometry = display.geometry();
                let state = look::overlay_state(&self.model, &geometry, bar_shows, &full_screen);
                let bar = (bar_shows && selected_display == Some(display.id))
                    .then(|| self.bar(display, state.hole))
                    .flatten();
                let hint = self.hint.as_ref().filter(|(id, _)| *id == display.id && self.hint_until.is_some()).map(|(_, text)| text.clone());
                (display.id, ViewState { state, glides: false, look: pointer, hint, bar, high_contrast: self.high_contrast })
            })
            .collect()
    }

    fn bar(&self, display: &Display, hole: Option<Rect>) -> Option<BarState> {
        let hole = hole?;
        let confirm_title = self.options.confirm_title.clone().unwrap_or_else(|| crate::i18n::tr_pro("Capture"));
        let accessory = self.options.accessory.as_ref().map(|a| (a.title.clone(), a.is_on));
        let size = view::bar_size(&confirm_title, accessory.as_ref().map(|(title, _)| title.as_str()));
        let bounds = Size::new(display.frame.width, display.frame.height);
        let frame = look::bar_frame(size, &hole, &look::bar_available_area(bounds, display.top_inset));
        let confirm_symbol = self.options.confirm_symbol.unwrap_or("camera.viewfinder");
        Some(BarState { frame, size: hole.size(), keeps_ratio: self.model.keeps_ratio, confirm_title, confirm_symbol, accessory })
    }

    /// Draws the model: `o` (the overlay the event came to) at once, the others through their
    /// handles when what they draw changed.
    fn render(&mut self, o: &mut Overlay, tx: &mut Tx) {
        let reduce_motion = self.reduce_motion;
        for (id, mut view) in self.compute_views() {
            let previous = self.views.get(&id).cloned().unwrap_or_default();
            view.glides = !reduce_motion
                && view.state.animates
                && previous.state.hole.is_some()
                && view.state.hole.is_some()
                && previous.state.highlight == view.state.highlight;
            if id == o.display.display_id {
                if view == o.view {
                    tx.live_only();
                } else if !view.glides {
                    tx.instant();
                }
                o.show(view.clone());
            } else if view != previous
                && let Some((_, handle)) = self.overlays.iter().find(|(display, _)| *display == id)
            {
                let pushed = view.clone();
                handle.update(move |o, tx| {
                    if !pushed.glides {
                        tx.instant();
                    }
                    o.show(pushed);
                });
            }
            self.views.insert(id, view);
        }
    }

    /// Whether the user left the selection: another app came forward, or the displays changed.
    fn left(&mut self) -> bool {
        let own = clicke_mac::workspace::own_pid();
        let left_app = match clicke_mac::workspace::frontmost_pid() {
            Some(pid) if pid == own => {
                self.was_frontmost = true;
                false
            }
            // The app we came from can be reactivated by the system while we ask to activate.
            Some(pid) if Some(pid) == self.previous_app => self.was_frontmost && self.started.elapsed() > Duration::from_millis(600),
            Some(_) => true,
            None => false,
        };
        let now: Vec<(u32, Rect)> = clicke_mac::displays::all().iter().map(|d| (d.id, d.frame)).collect();
        let then: Vec<(u32, Rect)> = self.displays.iter().map(|d| (d.id, d.frame)).collect();
        left_app || now != then
    }

    /// Ends the selection (`None`: cancelled): the overlays go, the keyboard goes back to the app
    /// the user was in, and the result goes to the caller.
    fn finish(&mut self, selection: Option<AreaSelection>) {
        let Some(done) = self.done.take() else { return };
        for (_, handle) in self.overlays.drain(..) {
            handle.close();
        }
        SELECTING.store(false, Ordering::SeqCst);
        *lock(&CURRENT) = None;
        if let Some(selection) = &selection {
            remember(selection);
        }
        if let Some(pid) = self.previous_app
            && clicke_mac::workspace::is_frontmost()
        {
            clicke_mac::workspace::reactivate(pid);
        }
        let frozen = std::mem::take(&mut self.frozen);
        let result = selection.and_then(|selection| {
            let display = self.displays.iter().find(|d| d.id == selection.display_id)?.geometry();
            let frozen = frozen.into_iter().find(|(id, _)| *id == selection.display_id).map(|(_, b)| b);
            Some(Selected { selection, display, frozen })
        });
        self.app.update(move |s, tx| done(s, result, tx));
    }
}
