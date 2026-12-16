//! Settings ▸ General ▸ the history's options (`HistorySettingsView`): keep a history, for how
//! long, text search, the disk usage, Show History and Clear History….
//!
//! Not ported: the locked section ("History is included with Clické Pro…"): the paid app has
//! every feature once it's unlocked.

use clicke_core::library::Retention;
use clicke_mac::library_store::StoreKind;
use rune::{Cx, El, MessageButton, Tx, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize, Spinner};

use super::{format, store};
use crate::alert;
use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::form::{self, Paint};

/// Both sections, one under the other.
pub fn section(s: &Clicke, p: &Paint, _cx: &mut Cx<Clicke>) -> El {
    col().key("history-settings").w_full().gap(22.0).child(history_section(s, p)).child(storage_section(s, p))
}

fn history_section(s: &Clicke, p: &Paint) -> El {
    let settings = s.history.settings;
    let keeps = form::toggle_row(
        p,
        "keeps-history",
        &tr("Keep a history of captures"),
        Some(tr("Screenshots stay on this Mac so you can find them again. When this is off, they’re kept until Clické quits.")),
        settings.keeps_history,
        true,
        |s, tx| {
            let mut settings = s.history.settings;
            settings.keeps_history = !settings.keeps_history;
            super::set_settings(s, settings, tx);
        },
    );
    let options = Retention::ALL.into_iter().map(|r| (r.raw().to_string(), tr(r.title()))).collect();
    let popup = form::popup(p, "retention-popup", options, settings.retention.raw(), settings.keeps_history, pick_retention);
    let mut retention = form::row_el(p, "retention", &tr("Keep captures for"), Some(tr("Favorites are always kept.")), popup);
    if !settings.keeps_history {
        retention = retention.opacity(0.45);
    }
    let searchable = form::toggle_row(
        p,
        "text-searchable",
        &tr("Make text searchable"),
        Some(tr("Clické recognizes the text in your screenshots so you can search for it. The text never leaves this Mac.")),
        settings.makes_text_searchable,
        true,
        |s, tx| {
            let mut settings = s.history.settings;
            settings.makes_text_searchable = !settings.makes_text_searchable;
            super::set_settings(s, settings, tx);
        },
    );
    let footer = (!settings.keeps_history && s.history.disk_usage.unwrap_or(0) > 0).then(|| {
        form::footnote(p, "earlier-history", tr("Your earlier history is still on this Mac. Turn History back on to see it, or clear it below.")).w_full()
    });
    form::section(p, "history", None, vec![keeps, retention, searchable], footer)
}

/// A shorter retention deletes older captures now: it's confirmed first.
fn pick_retention(s: &mut Clicke, raw: &str, tx: &mut Tx) {
    let Some(retention) = Retention::from_raw(raw) else { return };
    let current = s.history.settings;
    if retention == current.retention {
        return;
    }
    let count = store::expired_count(s, retention);
    if !retention.is_shorter_than(current.retention) || count == 0 {
        apply_retention(s, retention, tx);
        return;
    }
    let message = retention_message(count, retention);
    let buttons = vec![MessageButton::destructive(tr("Delete")), MessageButton::cancel(tr("Cancel"))];
    alert::present(s, tx, alert::dialog(tr("Delete Older Captures?"), message, buttons), move |s, clicked, tx| {
        if clicked == Some(0) {
            apply_retention(s, retention, tx);
        }
    });
}

/// "12 captures older than 1 week will be deleted from this Mac now. Favorites are kept."
pub(crate) fn retention_message(count: usize, retention: Retention) -> String {
    let period = tr(retention.title()).to_lowercase();
    format::inflect(
        "^[%lld capture](inflect: true) older than %@ will be deleted from this Mac now. Favorites are kept.",
        count,
        &[&count, &period],
    )
}

fn apply_retention(s: &mut Clicke, retention: Retention, tx: &mut Tx) {
    let mut settings = s.history.settings;
    settings.retention = retention;
    super::set_settings(s, settings, tx);
}

fn storage_section(s: &Clicke, p: &Paint) -> El {
    let usage: El = match s.history.disk_usage {
        Some(bytes) => {
            let count = (s.history.storage == StoreKind::Persistent).then(|| s.history.library.items().len());
            form::mono_value(p, "usage", usage_text(bytes, count))
        }
        None => Spinner::new().size(16.0).build(&p.k).key("measuring"),
    };
    let usage_row = form::row_el(p, "disk-usage", &tr("Disk usage"), None, usage);
    let show = form::button(p, "show-history", &tr("Show History"), true, super::show);
    let can_clear = !s.history.is_clearing && s.history.disk_usage != Some(0);
    let clear = Button::new(tr("Clear History…"))
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .disabled(!can_clear)
        .on_press(confirm_clear)
        .build(&p.k)
        .key("clear-history");
    let buttons = row().key("history-buttons").w_full().min_h(48.0).px(14.0).py(10.0).center_y().justify_between().child(show).child(clear);
    let footer = form::footnote(
        p,
        "storage-footer",
        tr("Your history is stored in your Library folder, readable only by you, and kept out of Time Machine backups and Spotlight."),
    )
    .w_full();
    form::section(p, "history-storage", None, vec![usage_row, buttons], Some(footer))
}

/// "1.2 GB · 532 captures", "Nothing stored".
pub(crate) fn usage_text(bytes: u64, count: Option<usize>) -> String {
    if bytes == 0 {
        return tr("Nothing stored");
    }
    let size = format::bytes(bytes);
    match count {
        Some(count) => format!("{size} · {}", format::captures(count)),
        None => size,
    }
}

fn confirm_clear(s: &mut Clicke, tx: &mut Tx) {
    let buttons = vec![MessageButton::destructive(tr("Clear History")), MessageButton::cancel(tr("Cancel"))];
    let dialog = alert::dialog(
        tr("Clear Your History?"),
        tr("Every capture in your history will be deleted from this Mac, favorites included. This can’t be undone."),
        buttons,
    );
    alert::present(s, tx, dialog, |s, clicked, tx| {
        if clicked == Some(0) {
            store::clear_history(s, tx);
        }
    });
}
