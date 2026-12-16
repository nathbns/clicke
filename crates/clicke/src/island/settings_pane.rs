//! Settings ▸ Notch (ports `IslandSettingsView`): show Clické in the notch, how it opens, on
//! which displays, over full-screen apps, haptics, and how many captures the shelf holds.
//! The Swift pane's animated illustration isn't ported (no decorative mini-previews).

use clicke_core::island::{IslandDisplays, IslandOpenTrigger, IslandSettings};
use rune::{El, Tx};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::form::{self, Paint};

/// The pane's form.
pub(crate) fn pane(s: &Clicke, p: &Paint) -> El {
    let settings = *super::settings(s);
    let on = settings.is_enabled;
    let has_notch = clicke_mac::notch::screens().iter().any(|screen| clicke_core::island::IslandGeometry::new(screen).has_notch);
    let subtitle = if has_notch {
        tr("Live activities, your recent captures and a place to drop images, around the camera.")
    } else {
        tr("Live activities, your recent captures and a place to drop images, at the top center of the screen.")
    };
    let enable = form::section(
        p,
        "island",
        None,
        vec![form::toggle_row(p, "island-enabled", &tr("Show Clické in the notch"), Some(subtitle), on, true, |s, tx| {
            change(s, tx, |settings| settings.is_enabled = !settings.is_enabled)
        })],
        None,
    );

    let triggers = vec![
        (IslandOpenTrigger::Hover.raw().to_string(), tr("Hover")),
        (IslandOpenTrigger::Click.raw().to_string(), tr("Click")),
    ];
    let trigger = form::popup(p, "island-open-on", triggers, settings.open_trigger.raw(), on, |s, id, tx| {
        if let Some(trigger) = IslandOpenTrigger::from_raw(id) {
            change(s, tx, |settings| settings.open_trigger = trigger);
        }
    });
    let displays = vec![
        (IslandDisplays::BuiltIn.raw().to_string(), tr("Built-in Display")),
        (IslandDisplays::Main.raw().to_string(), tr("Main Display")),
        (IslandDisplays::All.raw().to_string(), tr("All Displays")),
    ];
    let display = form::popup(p, "island-displays", displays, settings.displays.raw(), on, |s, id, tx| {
        if let Some(displays) = IslandDisplays::from_raw(id) {
            change(s, tx, |settings| settings.displays = displays);
        }
    });
    let mut open_on = form::row_el(p, "island-open-on-row", &tr("Open on"), Some(tr("You can also swipe down on the notch with two fingers.")), trigger);
    let mut displays_row = form::row_el(
        p,
        "island-displays-row",
        &tr("Displays"),
        Some(tr("On a screen without a notch, Clické appears when the pointer reaches the top center.")),
        display,
    );
    if !on {
        open_on = open_on.opacity(0.45);
        displays_row = displays_row.opacity(0.45);
    }
    let behavior = form::section(
        p,
        "island-behavior",
        Some(tr("Behavior")),
        vec![
            open_on,
            displays_row,
            // Recording isn't offered in this build: Swift's other subtitle.
            form::toggle_row(
                p,
                "island-full-screen",
                &tr("Open over full-screen apps"),
                Some(tr("Activities in progress show in any case.")),
                settings.shows_in_full_screen,
                on,
                |s, tx| change(s, tx, |settings| settings.shows_in_full_screen = !settings.shows_in_full_screen),
            ),
            form::toggle_row(
                p,
                "island-haptics",
                &tr("Haptic feedback"),
                Some(tr("A light tap on the trackpad when the notch opens.")),
                settings.haptic_feedback,
                on,
                |s, tx| change(s, tx, |settings| settings.haptic_feedback = !settings.haptic_feedback),
            ),
        ],
        None,
    );

    let count = settings.shelf_item_count();
    let choices = shelf_choices(count).into_iter().map(|n| (n.to_string(), n.to_string())).collect();
    let shelf = form::popup(p, "island-shelf-count", choices, &count.to_string(), on, |s, id, tx| {
        if let Ok(count) = id.parse::<i64>() {
            change(s, tx, |settings| settings.set_shelf_item_count(count));
        }
    });
    let mut shelf_row = form::row_el(p, "island-shelf-row", &tr("Recent captures in the shelf"), None, shelf);
    if !on {
        shelf_row = shelf_row.opacity(0.45);
    }
    let content = form::section(p, "island-content", Some(tr("Content")), vec![shelf_row], None);

    form::form([enable, behavior, content])
}

/// The shelf sizes offered, with the current one if it's another.
fn shelf_choices(current: i64) -> Vec<i64> {
    let mut choices = IslandSettings::SHELF_ITEM_COUNT_CHOICES.to_vec();
    if !choices.contains(&current) {
        choices.push(current);
        choices.sort_unstable();
    }
    choices
}

fn change(s: &mut Clicke, tx: &mut Tx, edit: impl FnOnce(&mut IslandSettings)) {
    let mut settings = *super::settings(s);
    edit(&mut settings);
    super::set_settings(s, settings, tx);
}

#[cfg(test)]
mod tests {
    use super::shelf_choices;

    #[test]
    fn the_shelf_offers_the_current_size() {
        assert_eq!(shelf_choices(8), vec![4, 6, 8, 12, 16]);
        assert_eq!(shelf_choices(10), vec![4, 6, 8, 10, 12, 16]);
    }
}
