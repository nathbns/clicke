//! The app state shared by every window, and the launch.

use std::path::PathBuf;

use clicke_core::settings::{AppSettings, CaptureMode};
use rune::{App, AppHandle, AppSpec, Cx, El, Tx};

use crate::{annotate, capture, editor, history, island, onboarding, pin, preview, privacy, redact, scrolling, settings, shortcuts, templates, toast, tools, tray, updates};

/// Everything the app knows. One field per feature; each feature owns its struct and the
/// functions that change it (`crate::<feature>::…`).
pub struct Clicke {
    /// The app's handle (set at launch), for overlays, shared windows and background work.
    pub handle: Option<AppHandle<Clicke>>,
    pub settings: AppSettings,
    pub tray: tray::TraySlot,
    pub shortcuts: shortcuts::Shortcuts,
    pub capture: capture::Capture,
    pub editor: editor::Editor,
    pub settings_window: settings::SettingsWindow,
    pub toasts: toast::Toasts,
    pub preview: preview::Preview,
    pub onboarding: onboarding::Onboarding,
    pub tools: tools::Tools,
    pub pins: pin::Pins,
    pub scrolling: scrolling::Scrolling,
    pub island: island::Island,
    pub history: history::History,
    pub redact: redact::Redact,
    pub privacy: privacy::Privacy,
    pub templates: templates::Templates,
    pub annotate: annotate::Annotate,
    pub updates: updates::Updates,
}

impl Clicke {
    pub(crate) fn new() -> Clicke {
        Clicke {
            handle: None,
            settings: clicke_mac::prefs::load_settings(),
            tray: tray::TraySlot::default(),
            shortcuts: shortcuts::Shortcuts::default(),
            capture: capture::Capture::default(),
            editor: editor::Editor::default(),
            settings_window: settings::SettingsWindow::default(),
            toasts: toast::Toasts::default(),
            preview: preview::Preview::default(),
            onboarding: onboarding::Onboarding::default(),
            tools: tools::Tools::default(),
            pins: pin::Pins::default(),
            scrolling: scrolling::Scrolling::default(),
            island: island::Island::default(),
            history: history::History::default(),
            redact: redact::Redact::default(),
            privacy: privacy::Privacy::default(),
            templates: templates::Templates::default(),
            annotate: annotate::Annotate::default(),
            updates: updates::Updates::load(),
        }
    }

    /// The app handle. Present from the first turn of the event loop on.
    pub fn handle(&self) -> &AppHandle<Clicke> {
        self.handle.as_ref().expect("the app handle is set at launch")
    }

    /// Saves new settings and re-applies what depends on them (shortcuts, Dock icon, menus).
    pub fn set_settings(&mut self, new: AppSettings, tx: &mut Tx) {
        if new == self.settings {
            return;
        }
        let dock_changed = new.show_dock_icon != self.settings.show_dock_icon;
        self.settings = new;
        clicke_mac::prefs::save_settings(&self.settings);
        shortcuts::apply(self, tx);
        if dock_changed {
            settings::dock::update(self);
        }
        tray::refresh(self);
    }

    /// Starts a capture (from a shortcut, the menu, the island…).
    pub fn capture(&mut self, mode: CaptureMode, tx: &mut Tx) {
        capture::start(self, mode, tx);
    }
}

/// The primary window: the Studio.
fn view(s: &Clicke, cx: &mut Cx<Clicke>) -> El {
    editor::view(s, cx)
}

fn open_files(s: &mut Clicke, paths: &[PathBuf], tx: &mut Tx) {
    editor::open_files(s, paths, tx);
}

/// Everything Clické does at launch: shortcuts, the menu bar item, the welcome guide.
fn start(s: &mut Clicke, tx: &mut Tx) {
    // The guide's first capture opens in the editor with the tour, before any other action.
    s.capture.guided_hook = Some(|s, image, tx| onboarding::take_first_capture(s, image.clone(), tx));
    s.capture.finished_hook = Some(history::record_capture);
    history::start(s, tx);
    shortcuts::apply(s, tx);
    tray::install(s);
    settings::dock::update(s);
    // New captures and messages land in the notch while the island is on.
    s.capture.present_hook = Some(island::present_hook);
    s.scrolling.activity_hook = Some(island::scrolling_activity);
    s.island.hooks.show_history = Some(history::show);
    s.island.hooks.shelf_items = Some(history::shelf_items);
    s.island.hooks.shelf_action = Some(history::shelf_action);
    s.island.hooks.add_to_shelf = Some(history::add_to_shelf);
    // A template's words and marks become the image's annotations, editable in Annotate.
    s.templates.annotations_hook = Some(annotate::overlay::take_template_annotations);
    island::start(s, tx);
    onboarding::launch(s, tx);
    updates::start(s, tx);
}

/// Dock icon clicked with no window open: Settings.
fn reopen(s: &mut Clicke, has_visible_windows: bool, tx: &mut Tx) -> bool {
    if !has_visible_windows {
        settings::show(s, tx);
    }
    false
}

pub fn run() {
    let spec = AppSpec::<Clicke> {
        min_size: Some((900.0, 600.0)),
        scenes: scenes(),
        on_key: Some(editor::on_key),
        // OpenCode's typefaces: Inter for the interface, IBM Plex Mono for values and keys.
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        ..AppSpec::new("Clické", (1180.0, 760.0), Clicke::new, view)
    };
    let mut app = App::new(spec)
        .windowless()
        .keep_running()
        .standard_menus()
        .on_open_files(open_files)
        .on_reopen(reopen)
        .on_close_request(editor::on_close_request)
        .on_close(editor::on_close)
        .titlebar(editor::titlebar())
        .max_native_materials(12)
        .on_quit_cleanup(std::time::Duration::from_secs(5), history::quit_cleanup)
        .on_power(history::power_changed);
    let show_dock = clicke_mac::prefs::load_settings().show_dock_icon;
    if !show_dock {
        app = app.accessory();
    }
    let toasts = toast::install(&mut app);
    let handle = app.handle();
    let for_state = handle.clone();
    handle.update(move |s, tx| {
        s.handle = Some(for_state);
        toast::attach(s, toasts);
        // Scenes and snapshots draw what they set up: no menu bar item, shortcuts or windows.
        if rune::is_headless() {
            return;
        }
        start(s, tx);
    });
    capture::register_scenes(&mut app);
    pin::register_scenes(&mut app);
    scrolling::register_scenes(&mut app);
    island::register_scenes(&mut app);
    let app = tools::register(app);
    app.run();
}

/// Every area's headless scenes (`--scene NAME`).
fn scenes() -> &'static [(&'static str, fn(&mut Clicke))] {
    let all = [editor::SCENES, settings::scenes::SCENES, onboarding::SCENES, history::SCENES, redact::SCENES, privacy::SCENES, templates::SCENES, annotate::scenes::SCENES].concat();
    Box::leak(all.into_boxed_slice())
}
