//! The selection, scrolling capture and pin options in Settings ▸ General's advanced options,
//! saved under `Pro.Capture` (`ProCaptureSettingsSection.swift`). Clické is bought before
//! Settings opens, so the sections have no lock badge.

use clicke_core::capture_settings::{AutoScrollSpeed, CaptureSettings, STORAGE_KEY};
use rune::{El, Tx};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::form::{self, Paint};

fn change(s: &mut Clicke, edit: impl FnOnce(&mut CaptureSettings)) {
    let mut settings = s.settings_window.capture.clone();
    edit(&mut settings);
    if settings != s.settings_window.capture {
        clicke_mac::prefs::set_data(STORAGE_KEY, &settings.encode());
        // Open pins follow the shadow and Spaces options right away.
        crate::pin::settings_changed(s, &settings);
        s.settings_window.capture = settings;
    }
}

fn speed_id(speed: AutoScrollSpeed) -> &'static str {
    match speed {
        AutoScrollSpeed::Slow => "slow",
        AutoScrollSpeed::Medium => "medium",
        AutoScrollSpeed::Fast => "fast",
    }
}

pub fn sections(s: &Clicke, p: &Paint) -> Vec<El> {
    let c = &s.settings_window.capture;
    let selection = form::section(
        p,
        "selection",
        Some(tr("Selection")),
        vec![
            form::toggle_row(
                p,
                "clicke-selection",
                &tr("Use Clické’s area selection"),
                Some(tr("Sizes, window picking and Capture Previous Area.")),
                c.uses_clicke_selection,
                true,
                |s: &mut Clicke, _tx: &mut Tx| change(s, |c| c.uses_clicke_selection = !c.uses_clicke_selection),
            ),
            form::toggle_row(
                p,
                "freeze",
                &tr("Freeze the screen while selecting"),
                Some(tr("Open menus and hover effects stay in the capture.")),
                c.freezes_screen,
                c.uses_clicke_selection,
                |s: &mut Clicke, _tx: &mut Tx| change(s, |c| c.freezes_screen = !c.freezes_screen),
            ),
        ],
        None,
    );
    let speeds = vec![("slow".to_string(), tr("Slow")), ("medium".to_string(), tr("Medium")), ("fast".to_string(), tr("Fast"))];
    let speed = form::popup(p, "auto-scroll-speed", speeds, speed_id(c.auto_scroll_speed), true, |s, id, _tx| {
        let speed = match id {
            "slow" => AutoScrollSpeed::Slow,
            "fast" => AutoScrollSpeed::Fast,
            _ => AutoScrollSpeed::Medium,
        };
        change(s, |c| c.auto_scroll_speed = speed);
    });
    let scrolling = form::section(
        p,
        "scrolling",
        Some(tr("Scrolling Capture")),
        vec![
            form::row_el(p, "auto-scroll", &tr("Auto-Scroll speed"), Some(tr("Auto-Scroll needs the Accessibility permission.")), speed),
            form::toggle_row(
                p,
                "finish-idle",
                &tr("Finish when scrolling stops"),
                Some(tr("A few seconds after the content stops moving.")),
                c.scrolling_finishes_when_idle,
                true,
                |s: &mut Clicke, _tx: &mut Tx| change(s, |c| c.scrolling_finishes_when_idle = !c.scrolling_finishes_when_idle),
            ),
        ],
        None,
    );
    let pins = form::section(
        p,
        "pins",
        Some(tr("Pinned Screenshots")),
        vec![
            form::toggle_row(p, "pin-shadow", &tr("Show a shadow"), None, c.pin_shows_shadow, true, |s: &mut Clicke, _tx: &mut Tx| {
                change(s, |c| c.pin_shows_shadow = !c.pin_shows_shadow)
            }),
            form::toggle_row(p, "pin-spaces", &tr("Show on every Space"), None, c.pins_show_on_all_spaces, true, |s: &mut Clicke, _tx: &mut Tx| {
                change(s, |c| c.pins_show_on_all_spaces = !c.pins_show_on_all_spaces)
            }),
        ],
        None,
    );
    vec![selection, scrolling, pins]
}
