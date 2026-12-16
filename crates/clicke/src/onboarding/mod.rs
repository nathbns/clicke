//! The welcome guide (`Onboarding.swift`, `OnboardingView.swift`): what someone sees the first
//! time Clické opens. One window, a few pages: welcome, the Screen Recording permission, the
//! capture shortcut, the notch, the editor, then a first capture, which opens in the editor with
//! a short tour of it ([`tour`]). Settings ▸ General ▸ Welcome Guide shows it again.
//!
//! It opens with a short, skippable intro; Return presses the main button, Esc closes it. When
//! Clické is quit in the middle (macOS asks to, once the permission is given), it comes back on
//! the same page.

pub mod landscape;
pub mod pages;
pub mod scenes;
pub mod tour;
mod view;
pub mod visuals;

use std::path::PathBuf;

use clicke_core::image::Bitmap;
use clicke_core::settings::CaptureMode;
use rune::{ColorScheme, KeyEvent, MacWindowOptions, Mods, Pixels, Player, SharedWindowSpec, Titlebar, Tx, WindowEvent, WindowHandle, WindowOptions};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::{self, Pane, recorder};
use pages::Action;

pub use scenes::SCENES;

pub const KEY: &str = "onboarding";
/// The window's size: the guide has one.
pub const SIZE: (f32, f32) = (960.0, 560.0);
/// Set once Clické has run (`AppDelegate.hasLaunchedBeforeKey`).
pub const HAS_LAUNCHED_KEY: &str = "HasLaunchedBefore";
/// The page to show again when Clické reopens in the middle of the guide; absent once it's done
/// or closed.
pub const RESUME_KEY: &str = "OnboardingResumeStep";
/// `-ClickeDebugOnboarding <step>`: the guide on that page, remembering nothing (debug builds).
const DEBUG_STEP_ARG: &str = "-ClickeDebugOnboarding";

/// How the guide opens: on black, the first page's picture rises like daylight, Clické's icon
/// comes up into it with a soft chime, the welcome line appears letter by letter, then the guide
/// fades in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Intro {
    Dark,
    Risen,
    Title,
    Over,
}

impl Intro {
    /// When each part starts, in seconds after the window opens.
    const RISE: f64 = 0.3;
    const TITLE: f64 = 1.0;
    const END: f64 = 3.0;

    pub(crate) fn at(elapsed: f64) -> Intro {
        if elapsed >= Self::END {
            Intro::Over
        } else if elapsed >= Self::TITLE {
            Intro::Title
        } else if elapsed >= Self::RISE {
            Intro::Risen
        } else {
            Intro::Dark
        }
    }

    fn next_due(self) -> Option<f64> {
        match self {
            Intro::Dark => Some(Self::RISE),
            Intro::Risen => Some(Self::TITLE),
            Intro::Title => Some(Self::END),
            Intro::Over => None,
        }
    }
}

pub struct Onboarding {
    /// The guide's window is open.
    pub is_open: bool,
    /// The page on screen.
    pub index: usize,
    pub intro: Intro,
    /// Screen Recording is allowed (checked every second until it is).
    pub granted: bool,
    /// The guide has the permission's page (not when it was allowed before it opened).
    pub asks_permission: bool,
    /// A display has a notch: the island's page says so.
    pub has_notch: bool,
    /// The last page is on screen: the next capture opens in the editor, with the tour.
    pub waiting_for_first_capture: bool,
    /// The editor's tour.
    pub tour: tour::Tour,
    /// Shown for a look (`-ClickeDebugOnboarding`, scenes): nothing is remembered, no chime.
    pub(crate) preview: bool,
    pub(crate) reduce_motion: bool,
    pub(crate) window: Option<WindowHandle>,
    /// Modifiers held (Carbon flags) and the key held, for the live keys of the last page.
    pub(crate) held_mods: u64,
    pub(crate) held_key: Option<u16>,
    pub(crate) landscapes: Vec<Pixels>,
    pub(crate) landscapes_requested: bool,
    intro_started: Option<f64>,
    next_permission_check: f64,
    /// The films, loaded when their page first shows; let go when the window closes.
    pub(crate) players: Vec<(&'static str, Player)>,
}

impl Default for Onboarding {
    fn default() -> Onboarding {
        Onboarding {
            is_open: false,
            index: 0,
            intro: Intro::Dark,
            granted: true,
            asks_permission: false,
            has_notch: false,
            waiting_for_first_capture: false,
            tour: tour::Tour::default(),
            preview: false,
            reduce_motion: false,
            window: None,
            held_mods: 0,
            held_key: None,
            landscapes: Vec::new(),
            landscapes_requested: false,
            intro_started: None,
            next_permission_check: 0.0,
            players: Vec::new(),
        }
    }
}

// MARK: - Showing

/// At launch, once Clické may be used: the first time it runs, or when it was quit in the middle
/// of the guide.
pub fn launch(s: &mut Clicke, tx: &mut Tx) {
    if cfg!(test) {
        return;
    }
    let first = !clicke_mac::prefs::bool(HAS_LAUNCHED_KEY).unwrap_or(false);
    clicke_mac::prefs::set_bool(HAS_LAUNCHED_KEY, true);
    if cfg!(debug_assertions) && let Some(step) = debug_step() {
        s.onboarding.preview = true;
        show_step(s, step, tx);
    } else if first {
        show_step(s, 0, tx);
    } else if let Some(step) = clicke_mac::prefs::number(RESUME_KEY) {
        show_step(s, step.max(0.0) as usize, tx);
    }
}

fn debug_step() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|a| a == DEBUG_STEP_ARG)?;
    args.get(at + 1)?.parse().ok()
}

/// Shows the guide from its first page (Settings ▸ General ▸ Welcome Guide ▸ Show).
pub fn show(s: &mut Clicke, tx: &mut Tx) {
    show_step(s, 0, tx);
}

/// The whole experience again, as on a first launch (Debug ▸ Replay Onboarding).
pub fn replay(s: &mut Clicke, tx: &mut Tx) {
    s.onboarding.preview = false;
    s.onboarding.tour.step = None;
    close(s);
    show_step(s, 0, tx);
}

/// The editor's tour, on the open image (the last capture if none is open).
pub fn replay_tour(s: &mut Clicke, tx: &mut Tx) {
    if !s.editor.is_open {
        crate::editor::open_last_capture(s, tx);
    }
    match s.handle.clone() {
        Some(handle) => {
            let _ = rune::task::spawn("clicke editor tour", move || {
                std::thread::sleep(std::time::Duration::from_millis(700));
                handle.update(|s, tx| tour::start(s, tx));
            });
        }
        None => tour::start(s, tx),
    }
}

/// Shows the guide on `step` (in front of every app, with the keyboard).
pub fn show_step(s: &mut Clicke, step: usize, tx: &mut Tx) {
    crate::settings::activate_app();
    if s.onboarding.is_open && s.onboarding.window.as_ref().is_some_and(|w| !w.is_closed()) {
        tx.focus_window(KEY);
        return;
    }
    prepare(s, step);
    landscape::load_if_needed(s);
    s.onboarding.window = Some(tx.open_shared_window(spec()));
    let index = s.onboarding.index;
    did_show_page(s, index);
    settings::dock::update(s);
}

/// The state of a guide opening on `step` (the intro opens it, not a page it comes back to).
pub(crate) fn prepare(s: &mut Clicke, step: usize) {
    let granted = clicke_mac::system::has_screen_recording_access();
    let o = &mut s.onboarding;
    o.is_open = true;
    o.granted = granted;
    o.asks_permission = !granted;
    o.has_notch = clicke_mac::system::has_notch();
    o.reduce_motion = clicke_mac::system::reduces_motion();
    o.intro = if step > 0 || o.reduce_motion { Intro::Over } else { Intro::Dark };
    o.intro_started = None;
    o.next_permission_check = 0.0;
    o.held_mods = 0;
    o.held_key = None;
    let count = pages::pages(s).len();
    s.onboarding.index = step.min(count - 1);
}

pub(crate) fn spec() -> SharedWindowSpec<Clicke> {
    SharedWindowSpec::new(KEY, tr("Welcome to Clické"), SIZE, view::view)
        .options(WindowOptions::default().resizable(false))
        // `NSWindowCollectionBehaviorFullScreenNone`.
        .macos_window(MacWindowOptions::default().show_title(false).collection_behavior(1 << 9))
        // Dark, like the landscape's surroundings, whatever the Mac's appearance.
        .color_scheme(ColorScheme::Dark)
        // A unified toolbar's height: the window's buttons sit at the top of the left column.
        .titlebar(Titlebar::new(52.0).traffic_lights(18.0, 19.0))
        .centered()
        .poll(poll)
        .on_key(on_key)
        .on_mods(on_mods)
        .on_window_event(on_window_event)
        .on_close(closed)
}

/// Closes the guide's window (`did_end` runs as it closes).
pub fn close(s: &mut Clicke) {
    if let Some(window) = s.onboarding.window.take() {
        window.close();
    }
    if s.onboarding.is_open {
        did_end(s);
    }
}

fn closed(s: &mut Clicke, _tx: &mut Tx) {
    s.onboarding.window = None;
    did_end(s);
}

/// The guide was finished or closed: it won't come back by itself.
pub fn did_end(s: &mut Clicke) {
    let o = &mut s.onboarding;
    o.is_open = false;
    o.waiting_for_first_capture = false;
    // The films stop with their players.
    o.players.clear();
    if !o.preview && !cfg!(test) {
        clicke_mac::prefs::remove(RESUME_KEY);
    }
    settings::dock::update(s);
}

/// Takes the capture just made if the guide waits for its first one: it opens in the editor
/// (whatever Clické is set to do after a capture), with the tour. `false` otherwise: the capture
/// goes on as usual. For the capture pipeline, before its after-capture actions.
pub fn take_first_capture(s: &mut Clicke, image: Bitmap, tx: &mut Tx) -> bool {
    if !s.onboarding.waiting_for_first_capture {
        return false;
    }
    close(s);
    crate::editor::open_image(s, image, tx);
    // Once the window and its toolbar are laid out: the tour points at them.
    if let Some(handle) = s.handle.clone() {
        let _ = rune::task::spawn("clicke editor tour", move || {
            std::thread::sleep(std::time::Duration::from_millis(700));
            handle.update(|s, tx| tour::start(s, tx));
        });
    } else {
        tour::start(s, tx);
    }
    true
}

// MARK: - Pages

/// Moves `by` pages (clamped).
pub(crate) fn go(s: &mut Clicke, by: isize, tx: &mut Tx) {
    let count = pages::pages(s).len();
    let index = (s.onboarding.index as isize + by).clamp(0, count as isize - 1) as usize;
    if index == s.onboarding.index {
        return;
    }
    s.onboarding.index = index;
    did_show_page(s, index);
    if let Some(page) = pages::pages(s).get(index) {
        tx.announce(page.title.clone(), rune::LiveRegion::Polite);
    }
}

/// The page on screen is remembered until the guide is done; its film starts.
fn did_show_page(s: &mut Clicke, index: usize) {
    let all = pages::pages(s);
    let last = all.len().saturating_sub(1);
    s.onboarding.waiting_for_first_capture = index == last;
    if !s.onboarding.preview && !cfg!(test) {
        clicke_mac::prefs::set_number(RESUME_KEY, index as f64);
    }
    if let Some(page) = all.get(index) {
        let film = match page.scene {
            pages::Scene::Screen { video: Some(name), .. } => Some((name, 0.0)),
            pages::Scene::Video { name, still } => Some((name, still)),
            _ => None,
        };
        if let Some((name, still)) = film {
            load_player(s, name, still);
        }
    }
}

/// Where a film is: in the app's resources, else in the crate's `assets/films` (dev builds).
pub fn video_path(name: &str) -> Option<PathBuf> {
    let file = format!("{name}.mov");
    let exe = std::env::current_exe().ok();
    let bundled = exe.as_deref().and_then(|e| e.parent()?.parent().map(|c| c.join("Resources").join(&file)));
    // Only debug builds know the source folder: a release binary doesn't carry this Mac's paths.
    #[cfg(debug_assertions)]
    let source = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/films").join(&file));
    #[cfg(not(debug_assertions))]
    let source: Option<PathBuf> = None;
    bundled.into_iter().chain(source).find(|p| p.is_file())
}

/// A film playing in a loop, muted; with Reduce Motion, one still frame.
fn load_player(s: &mut Clicke, name: &'static str, still: f64) {
    if cfg!(test) || s.onboarding.players.iter().any(|(n, _)| *n == name) {
        return;
    }
    let Some(path) = video_path(name) else { return };
    let player = Player::file(path);
    player.set_muted(true);
    if s.onboarding.reduce_motion {
        player.seek(still);
    } else {
        player.set_looping(true);
        player.play();
    }
    s.onboarding.players.push((name, player));
}

pub(crate) fn player<'a>(s: &'a Clicke, name: &str) -> Option<&'a Player> {
    s.onboarding.players.iter().find(|(n, _)| *n == name).map(|(_, p)| p)
}

/// What a page's button does.
pub(crate) fn perform(s: &mut Clicke, action: Action, tx: &mut Tx) {
    match action {
        Action::Continue | Action::GetStarted | Action::NotNow => go(s, 1, tx),
        Action::OpenSystemSettings => settings::general::request_screen_access(s, tx),
        Action::ChangeShortcuts => settings::show_pane(s, Pane::Shortcuts, tx),
        Action::CaptureArea => s.capture(CaptureMode::Area, tx),
        Action::Later => close(s),
    }
}

/// The intro is over (played out, or skipped): the guide fades in.
pub(crate) fn end_intro(s: &mut Clicke) {
    s.onboarding.intro = Intro::Over;
}

// MARK: - Window Events

fn poll(s: &mut Clicke, clock: f64, tx: &mut Tx) -> bool {
    if !s.onboarding.is_open {
        return false;
    }
    let mut changed = false;
    let o = &mut s.onboarding;
    if o.intro != Intro::Over {
        let start = *o.intro_started.get_or_insert(clock);
        let phase = Intro::at(clock - start).max(o.intro);
        if phase != o.intro {
            if o.intro < Intro::Risen && phase >= Intro::Risen {
                chime(s);
            }
            s.onboarding.intro = phase;
            // No input caused it, but it's the intro: it plays.
            tx.animated();
            changed = true;
        }
        if let Some(due) = s.onboarding.intro.next_due() {
            tx.wake_at(start + due);
        }
    }
    // Until it's given in System Settings.
    let o = &mut s.onboarding;
    if !o.granted && !o.preview {
        if clock >= o.next_permission_check {
            o.next_permission_check = clock + 1.0;
            if clicke_mac::system::has_screen_recording_access() {
                o.granted = true;
                tx.animated();
                changed = true;
            }
        }
        if !o.granted {
            tx.wake_at(o.next_permission_check);
        }
    }
    changed
}

/// The opening sound: Clické's capture sound, at its volume, when Clické plays its sounds.
fn chime(s: &Clicke) {
    if cfg!(test) || s.onboarding.preview || !s.settings.sound_effects_enabled {
        return;
    }
    clicke_mac::system::play_sound(&s.settings.capture_sound.path(), s.settings.sound_effects_volume);
}

/// Esc closes; Return presses the main button (or skips the intro, as Space does).
fn on_key(s: &mut Clicke, key: &KeyEvent, tx: &mut Tx) -> bool {
    let intro = s.onboarding.intro != Intro::Over;
    match &key.key {
        rune::Key::Escape => {
            tx.close_window();
            true
        }
        rune::Key::Enter if intro => {
            end_intro(s);
            true
        }
        rune::Key::Text(t) if intro && t == " " => {
            end_intro(s);
            true
        }
        rune::Key::Enter => {
            let primary = pages::pages(s).get(s.onboarding.index).map(|p| p.primary);
            if let Some(action) = primary {
                perform(s, action, tx);
            }
            true
        }
        _ => false,
    }
}

fn on_mods(s: &mut Clicke, mods: Mods, _tx: &mut Tx) {
    s.onboarding.held_mods = recorder::modifier_flags(mods);
}

/// Keys pressed while the guide has the keyboard (the shortcut itself starts the capture).
fn on_window_event(s: &mut Clicke, event: &WindowEvent, _tx: &mut Tx) -> bool {
    if let WindowEvent::Key(key) = event {
        if let rune::PhysicalKey::Code(code) = key.physical_key {
            let code = recorder::virtual_key(code);
            if key.pressed {
                s.onboarding.held_key = code;
            } else if s.onboarding.held_key == code {
                s.onboarding.held_key = None;
            }
        }
        s.onboarding.held_mods = recorder::modifier_flags(key.mods);
    }
    false
}

#[cfg(test)]
mod tests;
