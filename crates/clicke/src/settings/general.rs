//! Settings ▸ General: the Screen Recording permission first while it's missing, what happens
//! after a capture, where screenshots go, login and Dock, sounds, the history, the welcome
//! guide, and the advanced options folded at the end. Port of `GeneralSettingsView.swift` and
//! `CaptureSettingsView.swift`.

use std::path::{Path, PathBuf};

use clicke_core::settings::{AfterCaptureAction, CaptureSound};
use rune::{Cx, El, FileDialogOptions, FileDialogResult, LoginItemStatus, MessageButton, Tx, col, el, icon, row, text};
use rune_kit::{IconButton, Slider};

use crate::app::Clicke;
use crate::i18n::{tr, trf};
use crate::settings::form::{self, Paint};
use crate::settings::{capture, glyphs};
use crate::{alert, onboarding};

/// The preferences key of the advanced options' fold.
pub const ADVANCED_KEY: &str = "SettingsShowsAdvancedOptions";

// MARK: - Actions

fn change(s: &mut Clicke, tx: &mut Tx, edit: impl FnOnce(&mut clicke_core::settings::AppSettings)) {
    let mut settings = s.settings.clone();
    edit(&mut settings);
    s.set_settings(settings, tx);
}

fn desktop() -> String {
    std::env::var("HOME").map(|h| format!("{h}/Desktop")).unwrap_or_else(|_| "/tmp".into())
}

/// The folder screenshots are saved to.
pub fn save_folder(s: &Clicke) -> PathBuf {
    PathBuf::from(s.settings.save_directory(&desktop()))
}

/// "~/Desktop" for the user's home.
fn abbreviated(path: &Path) -> String {
    let text = path.display().to_string();
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && (text == home || text.starts_with(&format!("{home}/"))) => format!("~{}", &text[home.len()..]),
        _ => text,
    }
}

fn choose_folder(s: &mut Clicke, tx: &mut Tx) {
    let options = FileDialogOptions {
        directory: Some(save_folder(s)),
        confirm_label: Some(tr("Choose")),
        message: Some(tr("Choose where Clické saves your screenshots.")),
        ..FileDialogOptions::default()
    };
    tx.open_folder(options, |s: &mut Clicke, result: FileDialogResult, tx: &mut Tx| {
        if let Ok(Some(folder)) = result {
            change(s, tx, |settings| settings.save_directory_path = Some(folder.display().to_string()));
        }
    });
}

/// Plays the chosen sound at the slider's volume (never in tests).
fn play_preview(s: &Clicke) {
    if cfg!(test) {
        return;
    }
    let volume = s.settings_window.volume_drag.unwrap_or(s.settings.sound_effects_volume);
    clicke_mac::system::play_sound(&s.settings.capture_sound.path(), volume);
}

fn sound_name(sound: CaptureSound) -> String {
    match sound {
        CaptureSound::ScreenCapture => tr("Screen Capture"),
        other => other.name().to_string(),
    }
}

/// Re-reads the login item (it changes in System Settings too).
pub(crate) fn refresh_login_item(s: &mut Clicke) {
    if cfg!(test) {
        return;
    }
    let Some(handle) = s.handle.clone() else { return };
    let _ = rune::task::spawn("clicke login item status", move || {
        let status = rune::login_item_status();
        handle.update(move |s, _| s.settings_window.login_item = Some(status));
    });
}

fn launches_at_login(s: &Clicke) -> bool {
    matches!(s.settings_window.login_item, Some(LoginItemStatus::Enabled | LoginItemStatus::RequiresApproval))
}

fn open_login_items() {
    let _ = rune::task::spawn("clicke login items settings", || {
        let _ = rune::login_item::open_settings();
    });
}

fn toggle_login_item(s: &mut Clicke, _tx: &mut Tx) {
    let target = !launches_at_login(s);
    let Some(handle) = s.handle.clone() else { return };
    let _ = rune::task::spawn("clicke login item", move || {
        let result = rune::set_login_item(target);
        let status = rune::login_item_status();
        handle.update(move |s, tx| {
            s.settings_window.login_item = Some(status);
            if let Err(error) = result {
                let buttons = vec![MessageButton::new(tr("Open Login Items Settings")), MessageButton::cancel(tr("OK"))];
                let dialog = alert::dialog(tr("Couldn’t Change Login Item"), error.to_string(), buttons);
                alert::present(s, tx, dialog, |_s, clicked, _tx| {
                    if clicked == Some(0) {
                        open_login_items();
                    }
                });
            }
        });
    });
}

fn toggle_advanced(s: &mut Clicke, tx: &mut Tx) {
    let open = !s.settings_window.advanced;
    s.settings_window.advanced = open;
    clicke_mac::prefs::set_bool(ADVANCED_KEY, open);
    tx.announce(tr(if open { "Expanded" } else { "Collapsed" }), rune::LiveRegion::Polite);
}

pub(crate) fn request_screen_access(_s: &mut Clicke, tx: &mut Tx) {
    // The first click shows the system prompt; later clicks open System Settings. The status is
    // re-read when the window becomes key again.
    if clicke_mac::system::request_screen_recording_access() {
        let _ = tx.open_url(clicke_mac::system::SCREEN_RECORDING_SETTINGS_URL);
    }
}

// MARK: - Rows

/// Screen Recording: why it's needed and a button while it's missing, "Allowed" once given.
fn permission_row(p: &Paint, granted: bool) -> El {
    if granted {
        let status = row()
            .gap(4.0)
            .center_y()
            .gap(6.0)
            .child(icon(&rune_theme_opencode::icons::CIRCLE_CHECK, 15.0).color(p.k.c.success.icon).a11y_hidden())
            .child(text(tr("Allowed")).font(form::BODY).color(p.secondary));
        return form::row_el(p, "screen-recording", &tr("Screen Recording"), Some(tr("Clické can capture the contents of your screen.")), status);
    }
    form::row_el(
        p,
        "screen-recording",
        &tr("Screen Recording"),
        Some(tr("Clické needs this permission to capture your screen. After allowing it, macOS may ask you to reopen Clické.")),
        form::button(p, "open-system-settings", &tr("Open System Settings"), true, request_screen_access),
    )
}

fn after_capture_row(s: &Clicke, p: &Paint) -> El {
    let (id, summary) = match s.settings.after_capture_action {
        AfterCaptureAction::ShowPreview => ("showPreview", "Shows a preview with quick actions."),
        AfterCaptureAction::OpenEditor => ("openEditor", "Opens the screenshot in the editor right away."),
        AfterCaptureAction::Nothing => ("nothing", "Screenshots are only copied or saved, as set below."),
    };
    let options = vec![
        ("showPreview".to_string(), tr("Show Preview")),
        ("openEditor".to_string(), tr("Open Editor")),
        ("nothing".to_string(), tr("Do Nothing")),
    ];
    let picker = form::popup(p, "after-capture", options, id, true, |s, id, tx| {
        let action = match id {
            "openEditor" => AfterCaptureAction::OpenEditor,
            "nothing" => AfterCaptureAction::Nothing,
            _ => AfterCaptureAction::ShowPreview,
        };
        change(s, tx, |settings| settings.after_capture_action = action);
    });
    form::row_el(p, "after-capture-row", &tr("After capture"), Some(tr(summary)), picker)
}

fn save_folder_row(s: &Clicke, p: &Paint) -> El {
    let folder = save_folder(s);
    let exists = folder.is_dir();
    let path = abbreviated(&folder);
    let subtitle = if exists {
        path.clone()
    } else {
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
        trf("“%@” can’t be found. Choose another folder.", &[&name])
    };
    let reveal = folder.clone();
    let buttons = row()
        .gap(8.0)
        .child(form::button(p, "show-in-finder", &tr("Show in Finder"), exists, move |_s, tx| {
            let _ = tx.reveal_path(&reveal);
        }))
        .child(form::button(p, "choose-folder", &tr("Choose…"), true, choose_folder));
    let row = if exists { form::row_mono(p, "save-to", &tr("Save to"), subtitle, buttons) } else { form::row_el(p, "save-to", &tr("Save to"), Some(subtitle), buttons) };
    row.help(path)
}

fn capture_sections(s: &Clicke, p: &Paint) -> Vec<El> {
    let settings = &s.settings;
    let first = form::section(
        p,
        "after-capture",
        None,
        vec![
            after_capture_row(s, p),
            form::toggle_row(p, "copy", &tr("Copy to clipboard"), None, settings.copy_to_clipboard, true, |s, tx| {
                change(s, tx, |st| st.copy_to_clipboard = !st.copy_to_clipboard)
            }),
        ],
        None,
    );
    // With "Do Nothing" and neither clipboard nor auto-save, a screenshot would go nowhere.
    let discarded = settings.after_capture_action == AfterCaptureAction::Nothing && !settings.copy_to_clipboard && !settings.auto_save_captures;
    let footer = discarded.then(|| {
        form::warning_line(p, "discarded", tr("Screenshots won’t be kept. Turn on “Copy to clipboard” or “Save screenshots automatically”."))
    });
    let second = form::section(
        p,
        "saving",
        None,
        vec![
            form::toggle_row(p, "auto-save", &tr("Save screenshots automatically"), None, settings.auto_save_captures, true, |s, tx| {
                change(s, tx, |st| st.auto_save_captures = !st.auto_save_captures)
            }),
            save_folder_row(s, p),
        ],
        footer,
    );
    vec![first, second]
}

fn app_section(s: &Clicke, p: &Paint) -> El {
    let needs_approval = s.settings_window.login_item == Some(LoginItemStatus::RequiresApproval);
    let dock_hidden = !s.settings.show_dock_icon;
    let footer = (needs_approval || dock_hidden).then(|| {
        let mut lines = col().gap(6.0).w_full();
        if needs_approval {
            lines = lines.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(form::footnote(p, "approval", tr("Clické needs your approval in System Settings to open at login.")).shrink().grow(1.0))
                    .child(form::small_button(p, "open-login-items", &tr("Open Login Items Settings"), |_s, _tx| open_login_items())),
            );
        }
        if dock_hidden {
            lines = lines.child(form::footnote(p, "menu-bar", tr("Clické stays available from its icon in the menu bar.")));
        }
        lines
    });
    form::section(
        p,
        "app",
        None,
        vec![
            form::toggle_row(p, "login", &tr("Launch at login"), None, launches_at_login(s), true, toggle_login_item),
            form::toggle_row(p, "dock", &tr("Show icon in Dock"), None, s.settings.show_dock_icon, true, |s, tx| {
                change(s, tx, |st| st.show_dock_icon = !st.show_dock_icon);
            }),
        ],
        footer,
    )
}

fn sounds_section(s: &Clicke, p: &Paint) -> El {
    let on = s.settings.sound_effects_enabled;
    let options = CaptureSound::ALL.iter().map(|sound| (sound.name().to_string(), sound_name(*sound))).collect();
    let picker = form::popup(p, "sound-picker", options, s.settings.capture_sound.name(), on, |s, id, tx| {
        if let Some(sound) = CaptureSound::ALL.into_iter().find(|c| c.name() == id) {
            change(s, tx, |st| st.capture_sound = sound);
            play_preview(s);
        }
    });
    let mut play = IconButton::new(&glyphs::PLAY_FILL).label(tr("Play Sound")).help(tr("Play the selected sound"));
    if on {
        play = play.on_press(|s: &mut Clicke, _tx: &mut Tx| play_preview(s));
    } else {
        play = play.disabled(true);
    }
    let sound_row = form::row_el(p, "sound", &tr("Sound"), None, row().gap(8.0).center_y().child(picker).child(play.build(&p.k).key("play")));
    let volume = s.settings_window.volume_drag.unwrap_or(s.settings.sound_effects_volume);
    let slider = Slider::new("volume-slider", volume as f32)
        .range(0.0..=1.0)
        .label(tr("Volume"))
        .hide_label()
        .fill()
        .disabled(!on)
        .on_change_tx(|s: &mut Clicke, value: f32, done: bool, tx: &mut Tx| {
            if done {
                // Keyboard and VoiceOver steps arrive done: saved right away, like the end of a drag.
                s.settings_window.volume_drag = Some(f64::from(value));
                play_preview(s);
                s.settings_window.volume_drag = None;
                change(s, tx, |st| st.sound_effects_volume = f64::from(value));
            } else {
                s.settings_window.volume_drag = Some(f64::from(value));
            }
        })
        .build(&p.k);
    let percent = (volume * 100.0).round();
    let percent = if crate::settings::is_french() { format!("{percent}\u{202F}%") } else { format!("{percent}%") };
    let volume_control = row()
        .key("volume-control")
        .w(250.0)
        .gap(8.0)
        .center_y()
        .child(icon(&glyphs::SPEAKER_FILL, 13.0).color(p.icon_muted).a11y_hidden())
        .child(el().grow(1.0).child(slider))
        .child(icon(&glyphs::SPEAKER_WAVES, 15.0).color(p.icon_muted).a11y_hidden())
        .child(form::mono_value(p, "volume-value", percent).w(36.0).align(rune::Align::End).a11y_hidden());
    let mut volume_row = form::row_el(p, "volume", &tr("Volume"), None, volume_control);
    if !on {
        volume_row = volume_row.opacity(0.45);
    }
    let sound_row = if on { sound_row } else { sound_row.opacity(0.45) };
    form::section(
        p,
        "sounds",
        Some(tr("Sounds")),
        vec![
            form::toggle_row(p, "play-sound", &tr("Play sound after capture"), None, on, true, |s, tx| {
                change(s, tx, |st| st.sound_effects_enabled = !st.sound_effects_enabled)
            }),
            sound_row,
            volume_row,
        ],
        None,
    )
}

fn welcome_section(p: &Paint) -> El {
    let row = form::row_el(
        p,
        "welcome-guide",
        &tr("Welcome Guide"),
        Some(tr("The permission, your shortcuts and a first screenshot, step by step.")),
        form::button(p, "show-welcome-guide", &tr("Show"), true, |s, tx| onboarding::show(s, tx)),
    );
    form::section(p, "welcome", None, vec![row], None)
}

fn advanced_row(s: &Clicke, p: &Paint) -> El {
    let open = s.settings_window.advanced;
    let row = row()
        .key("advanced-options")
        .role("button")
        .label(tr("Advanced Options"))
        .a11y_value(tr(if open { "Expanded" } else { "Collapsed" }))
        .focusable(true)
        .w_full()
        .min_h(48.0)
        .px(14.0)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .hover(p.hover)
        .on_press(toggle_advanced)
        .child(
            col()
                .gap(2.0)
                .shrink()
                .child(text(tr("Advanced Options")).font(form::BODY).color(p.label))
                .child(text(tr("Area selection, scrolling capture, pinned screenshots and smart redaction.")).font(form::CALLOUT).color(p.secondary).wrap()),
        )
        .child(icon(&rune_theme_opencode::icons::CHEVRON_DOWN, 16.0).color(p.icon_muted).rotate(if open { std::f32::consts::PI } else { 0.0 }).a11y_hidden());
    form::section(p, "advanced", None, vec![row], None)
}

/// Settings ▸ General ▸ History (`HistorySettingsView`).
fn history_section(s: &Clicke, p: &Paint, cx: &mut Cx<Clicke>) -> Option<El> {
    Some(crate::history::settings_section(s, p, cx))
}

/// Settings ▸ General ▸ Advanced ▸ Smart Redaction, Identity and Custom Rules
/// (`ProPrivacySettingsView`).
fn privacy_section(s: &Clicke, p: &Paint, _cx: &mut Cx<Clicke>) -> Vec<El> { crate::privacy::settings_sections(s, p) }

pub fn view(s: &Clicke, p: &Paint, cx: &mut Cx<Clicke>) -> El {
    let granted = s.settings_window.has_screen_access;
    let mut sections = Vec::new();
    if !granted {
        sections.push(form::section(p, "permission", None, vec![permission_row(p, false)], None));
    }
    sections.extend(capture_sections(s, p));
    sections.push(app_section(s, p));
    sections.push(sounds_section(s, p));
    sections.extend(history_section(s, p, cx));
    sections.push(crate::updates::settings_section(s, p));
    if granted {
        sections.push(form::section(p, "permissions", Some(tr("Permissions")), vec![permission_row(p, true)], None));
    }
    sections.push(welcome_section(p));
    sections.push(advanced_row(s, p));
    if s.settings_window.advanced {
        sections.extend(capture::sections(s, p));
        sections.extend(privacy_section(s, p, cx));
    }
    form::form(sections)
}
