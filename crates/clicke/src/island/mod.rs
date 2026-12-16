//! The notch island (ports `IslandController`, `ProIsland` and `IslandCenter`'s place in the
//! app): a Dynamic-Island-style panel hanging from the notch that receives captures, shows
//! notifications, holds the recent captures and quick captures, and takes dropped images.
//!
//! One island per chosen screen (Settings ▸ Notch ▸ Displays): a canvas overlay over the
//! notch, above the menu bar, on every Space, never in captures, plus on notched screens a
//! sensor exactly over the camera housing. Screens without a notch get a virtual one at the top
//! center, hidden until the pointer reaches it. The pointer is followed desktop-wide (non
//! consuming), which also notices images dragged from other apps toward the notch.
//!
//! When the island is on, every notification shows in the notch (`toast::show` asks
//! [`present_toast`] first) and new captures land under the notch instead of the floating
//! preview ([`present_capture`], the capture's `present_hook`).

mod actions;
mod activity_view;
mod card;
mod glyphs;
mod home;
mod overlay;
mod scenes;
mod sensor;
mod settings_pane;
mod style;
#[cfg(test)]
mod tests;
mod view;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use clicke_core::island::logic::{CaptureHiding, DragDetector, DragState};
use clicke_core::island::{
    ActionRole, ActivityAction, ActivityStyle, IslandActivity, IslandCenter, IslandConfiguration, IslandGeometry, IslandLayout, IslandSettings,
};
use clicke_core::selection::{Point, Rect};
use clicke_mac::notch::{SystemEvent, SystemObserver};
use rune::{
    AppHandle, DesktopPointerEvent, DesktopPointerKind, DesktopPointerSubscription, DisplayTarget, LiveRegion, NativeDisplayId, OverlayHandle,
    OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Pixels, PointerButton, Tx,
};

use crate::app::Clicke;
use crate::capture::Shot;
use crate::i18n::tr;
use crate::toast::Toast;

pub(crate) use actions::{CardAction, ShelfAction, activity_action, card_action, drop_files, run_quick_action, shelf_action, show_history};
pub(crate) use overlay::ShelfItem;
pub(crate) use scenes::register_scenes;
pub(crate) use settings_pane::pane as settings_pane;
use overlay::{CaptureCard, DropTarget, IslandView};
use sensor::Sensor;

/// Above the menu bar and its status items, under menus (`NSWindow.Level.mainMenu + 3`).
const ISLAND_LEVEL: isize = 27;
/// The canvas overlay's key (`--window island` in headless runs).
pub const OVERLAY: &str = "island";
/// Displays change in bursts (arrangement, resolution, lid): settle first.
const SCREEN_CHANGE_DELAY: f64 = 0.25;
/// Entering full screen and switching Spaces animate: check once things settled.
const FULL_SCREEN_CHECK_DELAY: f64 = 0.9;

/// Seconds on the island's clock (activities' deadlines and timers).
pub(crate) fn now() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// What the library plugs into the island when it's ported (the shelf, history, drops).
#[derive(Clone, Copy, Default)]
pub struct IslandHooks {
    /// The recent captures, newest first.
    pub shelf_items: Option<fn(&Clicke) -> Vec<ShelfItem>>,
    /// Runs an action on a shelf item (by its id).
    pub shelf_action: Option<fn(&mut Clicke, &str, ShelfAction, &mut Tx)>,
    /// Keeps dropped images in the shelf. `true` when something was added.
    pub add_to_shelf: Option<AddToShelf>,
    /// Opens the capture history.
    pub show_history: Option<fn(&mut Clicke, &mut Tx)>,
}

/// Keeps dropped images in the shelf. `true` when something was added.
pub type AddToShelf = fn(&mut Clicke, &[PathBuf], &mut Tx) -> bool;

/// Runs an activity's button (`action id`).
pub type ActivityHandler = fn(&mut Clicke, &str, &mut Tx);

/// The island's state, in `Clicke::island`.
pub struct Island {
    settings: IslandSettings,
    pub hooks: IslandHooks,
    islands: Vec<Instance>,
    center: IslandCenter,
    handlers: Vec<(u64, ActivityHandler)>,
    last_activity_id: Option<u64>,
    capture_hiding: CaptureHiding,
    /// A message posted while the island was hidden for a capture: shown again once it ends.
    banner_posted_while_hidden: Option<IslandActivity>,
    screens_asleep: bool,
    voice_over: bool,
    started: bool,
    /// The running scrolling capture's activity.
    scrolling_activity: Option<u64>,
    observer: Option<SystemObserver>,
    pointer: Option<DesktopPointerSubscription>,
    router: Arc<Mutex<Router>>,
    /// The capture behind each island's card: (card, display, capture).
    shots: Vec<(u64, u32, Shot)>,
    next_card: u64,
    screen_change: u64,
    full_screen_check: u64,
    expiry: u64,
}

impl Default for Island {
    fn default() -> Island {
        Island {
            settings: IslandSettings::decode(clicke_mac::prefs::data(IslandSettings::STORAGE_KEY).as_deref()),
            hooks: IslandHooks::default(),
            islands: Vec::new(),
            center: IslandCenter::default(),
            handlers: Vec::new(),
            last_activity_id: None,
            capture_hiding: CaptureHiding::default(),
            banner_posted_while_hidden: None,
            screens_asleep: false,
            voice_over: false,
            started: false,
            scrolling_activity: None,
            observer: None,
            pointer: None,
            router: Arc::new(Mutex::new(Router::default())),
            shots: Vec::new(),
            next_card: 0,
            screen_change: 0,
            full_screen_check: 0,
            expiry: 0,
        }
    }
}

/// One island: its screen, its overlays.
struct Instance {
    display_id: u32,
    geometry: IslandGeometry,
    canvas: OverlayHandle<IslandView>,
    sensor: Option<OverlayHandle<Sensor>>,
}

// MARK: - Starting

/// Starts the island once Clické runs (after the license): watches the Mac and builds the
/// islands the settings ask for.
pub fn start(s: &mut Clicke, tx: &mut Tx) {
    if s.island.started || rune::is_headless() || !clicke_mac::notch::is_available() {
        return;
    }
    s.island.started = true;
    let app = s.handle().clone();
    s.island.observer = clicke_mac::notch::observe(move |event| app.update(move |s, tx| system_event(s, event, tx)));
    s.island.voice_over = clicke_mac::notch::voice_over_enabled();
    refresh(s, tx);
}

/// The island's settings.
pub fn settings(s: &Clicke) -> &IslandSettings {
    &s.island.settings
}

/// Saves new settings (under `Pro.Island`, as the Swift app) and rebuilds the islands.
pub fn set_settings(s: &mut Clicke, new: IslandSettings, tx: &mut Tx) {
    if new == s.island.settings {
        return;
    }
    s.island.settings = new;
    clicke_mac::prefs::set_data(IslandSettings::STORAGE_KEY, &s.island.settings.encode());
    if s.island.started {
        refresh(s, tx);
    }
}

/// Whether the island is on.
pub fn is_enabled(s: &Clicke) -> bool {
    s.island.settings.is_enabled
}

// MARK: - Islands

/// Builds, updates or removes the islands for the current settings and screens.
pub fn refresh(s: &mut Clicke, tx: &mut Tx) {
    if !is_enabled(s) {
        tear_down(s);
        return;
    }
    let configuration = s.island.settings.configuration(s.island.voice_over);
    let screens = clicke_core::island::geometry::screens_for(s.island.settings.displays, &clicke_mac::notch::screens());
    let mut kept = Vec::new();
    let mut created = Vec::new();
    for screen in &screens {
        let geometry = IslandGeometry::new(screen);
        if let Some(position) = s.island.islands.iter().position(|i| i.display_id == screen.display_id) {
            let island = s.island.islands.remove(position);
            if island.geometry != geometry {
                place(&island.canvas, island.sensor.as_ref(), &geometry);
            }
            island.canvas.update(move |v, tx| {
                v.set_configuration(configuration);
                v.set_geometry(geometry, tx);
            });
            kept.push(Instance { geometry, ..island });
        } else {
            created.push(kept.len());
            kept.push(make(s, geometry, configuration));
        }
    }
    for island in s.island.islands.drain(..) {
        close(&island);
    }
    s.island.islands = kept;

    // New islands catch up with what's going on.
    let hidden = s.island.capture_hiding.is_hidden() || s.island.screens_asleep;
    let current = s.island.center.current().cloned();
    for index in created {
        let current = current.clone();
        s.island.islands[index].canvas.update(move |v, tx| {
            if hidden {
                v.set_hidden(true, tx);
            }
            if current.is_some() {
                v.set_activity(current, false, false, tx);
            }
        });
    }
    s.island.center.is_showing = !s.island.islands.is_empty();
    update_content(s);
    update_full_screen_state(s);
    update_router(s);
    let _ = tx;
}

/// The overlays of a new island.
fn make(s: &Clicke, geometry: IslandGeometry, configuration: IslandConfiguration) -> Instance {
    let app = s.handle().clone();
    let size = geometry.canvas_rect().size();
    let canvas = s.handle().overlay(move || (spec((size.width as f32, size.height as f32)), IslandView::new(geometry, configuration, Some(app))));
    let sensor = geometry.has_notch.then(|| {
        let target = canvas.clone();
        let size = geometry.sensor_rect().size();
        s.handle().overlay(move || (sensor::spec((size.width as f32, size.height as f32)), Sensor::new(target)))
    });
    place(&canvas, sensor.as_ref(), &geometry);
    let (own, sensor_handle) = (canvas.clone(), sensor.clone());
    canvas.update(move |v, _| {
        v.handle = Some(own);
        v.sensor = sensor_handle;
        v.apply_resting_windows();
    });
    Instance { display_id: geometry.display_id, geometry, canvas, sensor }
}

fn spec(size: (f32, f32)) -> OverlaySpec<IslandView> {
    let options = OverlayOptions {
        level: OverlayLevel::Status,
        input: OverlayInput::None,
        exclude_from_capture: true,
        ..Default::default()
    };
    OverlaySpec::new(OVERLAY, size, view::view)
        .options(options)
        .macos_level(ISLAND_LEVEL)
        .poll(|v: &mut IslandView, clock: f64, tx: &mut Tx| v.poll(clock, tx))
}

/// The canvas over the notch (room for every shape), the sensor exactly over it.
fn place(canvas: &OverlayHandle<IslandView>, sensor: Option<&OverlayHandle<Sensor>>, geometry: &IslandGeometry) {
    let display = DisplayTarget::Native(NativeDisplayId::MacOS(geometry.display_id));
    let rect = |r: Rect| {
        let local = geometry.local_top_left(r);
        Some(OverlayPlacement::Rect { x: local.x as f32, y: local.y as f32, width: local.width as f32, height: local.height as f32 })
    };
    canvas.set_display(display.clone());
    canvas.set_placement(rect(geometry.canvas_rect()));
    if let Some(sensor) = sensor {
        sensor.set_display(display);
        sensor.set_placement(rect(geometry.sensor_rect()));
    }
}

fn close(island: &Instance) {
    island.canvas.close();
    if let Some(sensor) = &island.sensor {
        sensor.close();
    }
}

fn tear_down(s: &mut Clicke) {
    for island in s.island.islands.drain(..) {
        close(&island);
    }
    s.island.center.is_showing = false;
    s.island.shots.clear();
    update_router(s);
}

/// What the islands show that comes from the app: the quick captures, the shelf, the tools,
/// the folder, the haptics setting.
pub(crate) fn update_content(s: &Clicke) {
    let home = actions::home_model(s);
    let card_tools = actions::card_tools();
    let folder_name = crate::capture::folder_display_name(s);
    let haptics = s.island.settings.haptic_feedback;
    for island in &s.island.islands {
        let (home, card_tools, folder_name) = (home.clone(), card_tools.clone(), folder_name.clone());
        island.canvas.update(move |v, _| {
            v.home = home;
            v.card_tools = card_tools;
            v.folder_name = folder_name;
            v.haptics = haptics;
        });
    }
    if let Ok(mut router) = s.island.router.lock() {
        router.targets = actions::drop_targets(s);
    }
}

/// The island of the screen under the pointer, if that screen has one.
fn island_under_pointer(s: &Clicke) -> Option<usize> {
    let Some(display) = clicke_mac::displays::under_pointer() else {
        return (!s.island.islands.is_empty()).then_some(0);
    };
    s.island.islands.iter().position(|i| i.display_id == display.id)
}

/// Runs `action` on the island of `display`.
fn with_island(s: &Clicke, display: u32, action: impl FnOnce(&mut IslandView, &mut Tx) + Send + 'static) {
    if let Some(island) = s.island.islands.iter().find(|i| i.display_id == display) {
        island.canvas.update(action);
    }
}

// MARK: - The Mac

fn system_event(s: &mut Clicke, event: SystemEvent, tx: &mut Tx) {
    match event {
        SystemEvent::ActiveSpaceChanged => {
            // Another Space is shown: the windows follow.
            for island in &s.island.islands {
                island.canvas.update(|v, _| v.apply_resting_windows());
            }
            schedule_full_screen_check(s);
        }
        SystemEvent::AppActivated => {
            let voice_over = clicke_mac::notch::voice_over_enabled();
            if voice_over != s.island.voice_over {
                s.island.voice_over = voice_over;
                refresh(s, tx);
            }
            schedule_full_screen_check(s);
        }
        SystemEvent::ScreensSlept => set_screens_asleep(s, true, tx),
        SystemEvent::ScreensWoke => set_screens_asleep(s, false, tx),
        SystemEvent::ScreenParametersChanged => {
            s.island.screen_change += 1;
            let generation = s.island.screen_change;
            after(s, SCREEN_CHANGE_DELAY, move |s, tx| {
                if s.island.screen_change == generation {
                    refresh(s, tx);
                }
            });
        }
    }
}

/// Runs `action` on the app after `seconds`.
fn after(s: &Clicke, seconds: f64, action: impl FnOnce(&mut Clicke, &mut Tx) + Send + 'static) {
    let app: AppHandle<Clicke> = s.handle().clone();
    let spawned = rune::task::spawn("island-delay", move || {
        std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
        app.update(action);
    });
    if let Err(error) = spawned {
        eprintln!("clické: island timer: {error}");
    }
}

fn set_screens_asleep(s: &mut Clicke, asleep: bool, tx: &mut Tx) {
    s.island.screens_asleep = asleep;
    if asleep {
        for island in &s.island.islands {
            island.canvas.update(|v, tx| {
                v.set_hidden(true, tx);
            });
        }
    } else {
        refresh(s, tx);
        if !s.island.capture_hiding.is_hidden() {
            for island in &s.island.islands {
                island.canvas.update(|v, tx| {
                    v.set_hidden(false, tx);
                });
            }
        }
    }
}

/// Checks once things settled, not at every step: reading the window list isn't free.
fn schedule_full_screen_check(s: &mut Clicke) {
    if s.island.islands.is_empty() {
        return;
    }
    s.island.full_screen_check += 1;
    let generation = s.island.full_screen_check;
    after(s, FULL_SCREEN_CHECK_DELAY, move |s, _| {
        if s.island.full_screen_check == generation {
            update_full_screen_state(s);
        }
    });
}

/// Over a full-screen app the island doesn't open on hover, unless the settings allow it
/// (activities show in any case).
fn update_full_screen_state(s: &Clicke) {
    if s.island.islands.is_empty() {
        return;
    }
    let shows = s.island.settings.shows_in_full_screen;
    let full_screen = if shows {
        Vec::new()
    } else {
        let geometries: Vec<IslandGeometry> = s.island.islands.iter().map(|i| i.geometry).collect();
        clicke_mac::notch::displays_showing_full_screen_apps(&geometries)
    };
    for island in &s.island.islands {
        let allowed = shows || !full_screen.contains(&island.display_id);
        island.canvas.update(move |v, tx| v.set_hover_opening_allowed(allowed, tx));
    }
}

// MARK: - Captures

/// Clické captures the screen: the islands step aside and what was open closes. Captures may
/// overlap: the islands come back when the last one ends (called by `capture::flow`).
pub fn capture_will_begin(s: &mut Clicke) {
    if !s.island.capture_hiding.begin() {
        return;
    }
    for island in &s.island.islands {
        island.canvas.update(|v, tx| {
            v.close(tx);
            v.set_hidden(true, tx);
        });
    }
}

pub fn capture_did_end(s: &mut Clicke, tx: &mut Tx) {
    if !s.island.capture_hiding.end() {
        return;
    }
    let asleep = s.island.screens_asleep;
    for island in &s.island.islands {
        island.canvas.update(move |v, tx| {
            v.set_hidden(asleep, tx);
        });
    }
    // A message that played while the island was hidden plays again, in full.
    if let Some(banner) = s.island.banner_posted_while_hidden.take() {
        let duration = if banner.style == ActivityStyle::Error { IslandCenter::FLASH_ERROR_DURATION } else { IslandCenter::FLASH_DURATION };
        s.island.center.show(banner, Some(now() + duration));
        activities_did_change(s, tx);
    }
}

/// Shows a new capture under the notch of the screen under the pointer (the capture's
/// `present_hook`): new captures always appear in the notch while the island is on. `false`
/// when the screen under the pointer has no island (the floating preview shows it then).
pub fn present_capture(s: &mut Clicke, shot: &Shot, tx: &mut Tx) -> bool {
    if !is_enabled(s) || s.island.screens_asleep {
        return false;
    }
    let Some(index) = island_under_pointer(s) else { return false };
    let (display, has_notch) = (s.island.islands[index].display_id, s.island.islands[index].geometry.has_notch);
    let id = s.island.next_card;
    s.island.next_card += 1;
    let [width, height] = shot.bitmap.point_size();
    let card = CaptureCard {
        id,
        thumbnail: Pixels::from_shared(shot.thumbnail.width, shot.thumbnail.height, shot.thumbnail.rgba.clone()),
        thumbnail_size: IslandLayout::capture_thumbnail_size(clicke_core::selection::Size::new(width, height)),
        pixel_size: (shot.bitmap.width, shot.bitmap.height),
        png: shot.png.clone(),
        drag_file: None,
        hovered: false,
    };
    s.island.shots.retain(|(_, d, _)| *d != display);
    s.island.shots.push((id, display, shot.clone()));
    s.island.islands[index].canvas.update(move |v, tx| v.show_capture(card, tx));
    actions::write_drag_file(s, display, id, shot);
    let message = if has_notch {
        tr("Screenshot taken. It’s under the notch, at the top of the screen.")
    } else {
        tr("Screenshot taken. It’s at the top center of the screen.")
    };
    tx.announce(message, LiveRegion::Assertive);
    true
}

/// The capture's `present_hook`.
pub fn present_hook(s: &mut Clicke, shot: &Shot, tx: &mut Tx) -> bool {
    present_capture(s, shot, tx)
}

// MARK: - Messages and Activities

/// Shows a message in the island, if the screen under the pointer has one (`toast::show`
/// asks first). `false` when the island is off: the app's own message shows it instead.
pub fn present_toast(s: &mut Clicke, toast: &Toast, tx: &mut Tx) -> bool {
    // While Clické captures the screen the selection covers the island: the app's own message
    // shows it instead.
    let capturing = s.island.capture_hiding.is_hidden() || crate::capture::is_busy(s);
    if !is_enabled(s) || s.island.screens_asleep || capturing || island_under_pointer(s).is_none() {
        return false;
    }
    let style = if toast.success { ActivityStyle::Success } else { ActivityStyle::Error };
    if s.island.center.flash(&toast.message, toast.icon, style, now()).is_none() {
        return false;
    }
    activities_did_change(s, tx);
    true
}

/// The scrolling capture in the island (`ScrollingCapture.showActivity`): its title, the height
/// so far, Done and Cancel; `None` ends it. Set as `s.scrolling.activity_hook`.
pub fn scrolling_activity(s: &mut Clicke, activity: Option<crate::scrolling::Activity>, tx: &mut Tx) {
    let Some(activity) = activity else {
        if let Some(id) = s.island.scrolling_activity.take() {
            dismiss_activity(s, id, tx);
        }
        return;
    };
    let mut shown = IslandActivity::new("scrolling", &activity.title, activity.symbol);
    shown.detail = Some(activity.detail);
    let mut done = ActivityAction::new("done", &tr("Done"), "checkmark");
    done.role = ActionRole::Primary;
    let mut cancel = ActivityAction::new("cancel", &tr("Cancel"), "xmark");
    cancel.role = ActionRole::Destructive;
    shown.actions = vec![done, cancel];
    if let Some(id) = s.island.scrolling_activity {
        shown.id = id;
    }
    let handler: ActivityHandler = |s, action, tx| match action {
        "done" => crate::scrolling::finish(s, tx),
        "cancel" => crate::scrolling::cancel(s, tx),
        _ => {}
    };
    let id = show_activity(s, shown, None, Some(handler), tx);
    s.island.scrolling_activity = Some(id);
}

/// Shows an activity in the island (a tool at work, a message with a button), until `until`
/// seconds on [`now`]'s clock if given. A new activity from the same source replaces the last;
/// the same id updates it in place. `on_action` runs its buttons.
#[allow(dead_code)] // For the tools and the library.
pub fn show_activity(s: &mut Clicke, activity: IslandActivity, until: Option<f64>, on_action: Option<ActivityHandler>, tx: &mut Tx) -> u64 {
    let id = s.island.center.show(activity, until);
    s.island.handlers.retain(|(h, _)| *h != id);
    if let Some(handler) = on_action {
        s.island.handlers.push((id, handler));
    }
    activities_did_change(s, tx);
    id
}

/// Ends an activity.
#[allow(dead_code)] // For the tools and the library.
pub fn dismiss_activity(s: &mut Clicke, id: u64, tx: &mut Tx) {
    s.island.center.dismiss(id);
    s.island.handlers.retain(|(h, _)| *h != id);
    activities_did_change(s, tx);
}

/// Follows `IslandCenter.current`: which activity is shown (the state machine), and what it
/// says (the views).
fn activities_did_change(s: &mut Clicke, tx: &mut Tx) {
    let current = s.island.center.current().cloned();
    let is_new = current.as_ref().map(|a| a.id) != s.island.last_activity_id;
    s.island.last_activity_id = current.as_ref().map(|a| a.id);
    let alive: Vec<u64> = s.island.center.activities().map(|a| a.id).collect();
    s.island.handlers.retain(|(id, _)| alive.contains(id));
    if is_new
        && s.island.capture_hiding.is_hidden()
        && let Some(banner) = current.as_ref().filter(|a| a.is_banner())
    {
        // An error isn't replaced by a confirmation.
        let kept_error = s.island.banner_posted_while_hidden.as_ref().is_some_and(|b| b.style == ActivityStyle::Error);
        if !kept_error || banner.style == ActivityStyle::Error {
            s.island.banner_posted_while_hidden = Some(banner.clone());
        }
    }
    // A finished recording with its thumbnail opens for a moment; a message stays a banner.
    let presents_expanded = current.as_ref().is_some_and(|a| a.has_thumbnail && !a.is_banner());
    for island in &s.island.islands {
        let current = current.clone();
        if is_new {
            island.canvas.update(move |v, tx| v.set_activity(current, true, presents_expanded, tx));
        } else {
            island.canvas.update(move |v, tx| v.update_activity(current, tx));
        }
    }
    if is_new
        && let Some(current) = &current
        && !s.island.islands.is_empty()
    {
        tx.announce(current.title.clone(), LiveRegion::Polite);
    }
    schedule_expiry(s);
}

/// Flash messages go when their time is up.
fn schedule_expiry(s: &mut Clicke) {
    let Some(due) = s.island.center.next_expiry() else { return };
    if s.handle.is_none() {
        return;
    }
    s.island.expiry += 1;
    let generation = s.island.expiry;
    after(s, due - now() + 0.01, move |s, tx| {
        if s.island.expiry == generation && s.island.center.expire(now()) {
            activities_did_change(s, tx);
        } else if s.island.expiry == generation {
            schedule_expiry(s);
        }
    });
}

// MARK: - Home

/// Opens the home panel of the island under the pointer (or the first one).
#[allow(dead_code)] // For "Open Notch" (`island.open`) once the tools take non-image tools.
pub fn open_home(s: &mut Clicke, tx: &mut Tx) -> bool {
    let _ = tx;
    let Some(index) = island_under_pointer(s).or((!s.island.islands.is_empty()).then_some(0)) else { return false };
    if !is_enabled(s) {
        return false;
    }
    update_content(s);
    s.island.islands[index].canvas.update(|v, tx| {
        v.open_home(tx);
    });
    true
}

/// Opens the home panel, or closes it when it's open ("Open Notch" from a shortcut). Opens
/// Settings ▸ Notch when the island is off.
#[allow(dead_code)] // For "Open Notch" (`island.open`) once the tools take non-image tools.
pub fn toggle_home(s: &mut Clicke, tx: &mut Tx) {
    let Some(index) = island_under_pointer(s).or((!s.island.islands.is_empty()).then_some(0)).filter(|_| is_enabled(s)) else {
        crate::settings::show_pane(s, crate::settings::Pane::Notch, tx);
        return;
    };
    update_content(s);
    s.island.islands[index].canvas.update(|v, tx| v.toggle_home(tx));
}

// MARK: - Pointer

/// The islands as the desktop pointer callback sees them.
#[derive(Default)]
struct Router {
    /// Global AppKit y = primary height − top-down y.
    primary_height: f64,
    islands: Vec<Route>,
    drag: DragDetector,
    button_down: bool,
    targets: Vec<DropTarget>,
}

struct Route {
    /// The canvas, in global AppKit coordinates.
    canvas: Rect,
    overlay: OverlayHandle<IslandView>,
    /// The last move was near the canvas (the next one tells the island it left).
    near: bool,
}

/// Follows the pointer desktop-wide while there are islands (no Accessibility permission is
/// needed for mouse events): moves near an island go to it; a press in another app that starts
/// a drag of images goes to every island.
fn update_router(s: &mut Clicke) {
    let routes: Vec<Route> =
        s.island.islands.iter().map(|i| Route { canvas: i.geometry.canvas_rect(), overlay: i.canvas.clone(), near: false }).collect();
    let empty = routes.is_empty();
    if let Ok(mut router) = s.island.router.lock() {
        router.primary_height = clicke_mac::displays::primary_height();
        router.islands = routes;
    }
    if empty {
        s.island.pointer = None;
        return;
    }
    if s.island.pointer.is_some() || s.handle.is_none() {
        return;
    }
    let router = s.island.router.clone();
    match s.handle().observe_desktop_pointer(move |event| route(&router, event)) {
        Ok(subscription) => s.island.pointer = Some(subscription),
        Err(error) => eprintln!("clické: the island can't follow the pointer: {error:?}"),
    }
}

/// One desktop pointer event (on the event-loop thread).
fn route(router: &Mutex<Router>, event: DesktopPointerEvent) {
    let Ok(mut router) = router.lock() else { return };
    let (x, y) = event.position();
    let point = Point::new(f64::from(x), router.primary_height - f64::from(y));
    match event.kind {
        DesktopPointerKind::Down(PointerButton::Primary) => {
            router.button_down = true;
            // Clické's own drags (the capture card, the editor) aren't dropped back on the island.
            if clicke_mac::notch::is_own_window_at(point) {
                router.drag = DragDetector::default();
            } else {
                router.drag.mouse_down(point, clicke_mac::notch::drag_change_count());
            }
        }
        DesktopPointerKind::Up(PointerButton::Primary) => {
            router.button_down = false;
            if router.drag.mouse_up() {
                for island in &router.islands {
                    island.overlay.update(|v, tx| v.drag_ended(tx));
                }
            }
        }
        DesktopPointerKind::Move => {
            if router.button_down && router.drag.state() != DragState::Idle {
                let images = router.drag.mouse_dragged(point, clicke_mac::notch::drag_change_count, clicke_mac::notch::drag_has_images);
                if images {
                    for island in &router.islands {
                        let targets = router.targets.clone();
                        island.overlay.update_if(move |v, tx| v.drag_moved(point, &targets, tx));
                    }
                }
            }
            for island in &mut router.islands {
                let near = island.canvas.inset(0.0, -4.0).contains(point);
                if near || island.near {
                    island.near = near;
                    island.overlay.update_if(move |v, tx| v.pointer_moved(point, tx));
                }
            }
        }
        _ => {}
    }
}
