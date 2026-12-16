//! Software updates (the Swift `UpdaterController`, without Sparkle): "Check for Updates…" at the
//! end of More Tools, and automatic daily checks (Settings ▸ General ▸ Updates). A check asks
//! GitHub for the latest release (`clicke_core::update`); nothing installs in place: a newer
//! version opens its release page in the browser.
//!
//! As Sparkle did: automatic checks stay off until the user agrees, in a question on the second
//! launch or in Settings; a scheduled check that finds an update doesn't take the focus (a toast,
//! and "Update Available…" in the menu bar item until the user opens it); a manual check reports
//! what it found. Headless runs and tests never check.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clicke_core::update::{self, CheckError, Outcome, Release};
use clicke_mac::http::{Request, Response, TransportError};
use clicke_mac::prefs;
use rune::{El, MessageButton, TrayItem, Tx};

use crate::app::Clicke;
use crate::i18n::tr;
use crate::settings::form::{self, Paint};
use crate::toast::{self, Toast};
use crate::{alert, tray};

/// Menu item ids.
const CHECK_ITEM: &str = "updates.check";
const AVAILABLE_ITEM: &str = "updates.available";
/// GitHub answers in well under a second; a check never waits long.
const TIMEOUT: Duration = Duration::from_secs(15);
/// How often the automatic schedule looks at the wall clock (a timer alone stalls while the Mac
/// sleeps).
const TICK: Duration = Duration::from_secs(3_600);

#[derive(Default)]
pub struct Updates {
    /// Checks for updates once a day (`SUEnableAutomaticChecks`).
    pub automatic: bool,
    /// A check is running: "Check for Updates…" waits for it.
    pub checking: bool,
    /// A newer release a scheduled check found, until the user opens it ("Update Available…").
    pub available: Option<Release>,
}

impl Updates {
    /// The stored choice.
    pub fn load() -> Updates {
        Updates { automatic: prefs::bool(update::AUTOMATIC_CHECKS_KEY).unwrap_or(false), ..Updates::default() }
    }
}

/// The running version: the bundle's, else the crate's (`cargo run`).
pub fn current_version() -> String {
    clicke_mac::system::short_version().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// Asks GitHub through `send` (`clicke_mac::http::send`; a fake in tests) whether a version newer
/// than `current` is out. Blocking.
pub fn fetch(send: impl Fn(&Request) -> Result<Response, TransportError>, current: &str) -> Result<Outcome, CheckError> {
    let request = Request {
        method: "GET".into(),
        url: update::LATEST_RELEASE_URL.into(),
        headers: update::REQUEST_HEADERS.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect(),
        body: None,
        timeout: TIMEOUT,
    };
    let response = send(&request).map_err(|e| CheckError::Network(e.0))?;
    update::interpret(response.status, &response.body, current)
}

fn now() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()) }

/// At launch (`app::start`): asks about automatic checks on the second launch, checks if a day
/// went by since the last check, then keeps the daily schedule.
pub fn start(s: &mut Clicke, tx: &mut Tx) {
    if rune::is_headless() || cfg!(test) {
        return;
    }
    ask_permission_if_needed(s, tx);
    tick(s, tx);
}

/// Sparkle's permission prompt: never on the first launch, once afterwards, until answered.
fn ask_permission_if_needed(s: &mut Clicke, tx: &mut Tx) {
    if prefs::bool(update::AUTOMATIC_CHECKS_KEY).is_some() {
        return;
    }
    if prefs::bool(update::HAS_LAUNCHED_BEFORE_KEY) != Some(true) {
        prefs::set_bool(update::HAS_LAUNCHED_BEFORE_KEY, true);
        return;
    }
    let dialog = alert::dialog(
        tr("Check for updates automatically?"),
        tr("Should Clické automatically check for updates? You can always check for updates manually from the Clické menu."),
        vec![MessageButton::default_action(tr("Check Automatically")), MessageButton::cancel(tr("Don’t Check"))],
    );
    alert::present(s, tx, dialog, |s, clicked, _| {
        // Dismissed without an answer (no alerts in this run): asked again next time.
        let Some(index) = clicked else { return };
        set_automatic(s, index == 0);
    });
}

/// Checks when one is due, then looks again in an hour.
fn tick(s: &mut Clicke, _tx: &mut Tx) {
    if s.updates.automatic && update::is_check_due(prefs::number(update::LAST_CHECK_KEY), now()) {
        check(s, false);
    }
    let Some(handle) = s.handle.clone() else { return };
    let _ = rune::task::spawn_after("clicke update schedule", TICK, move || handle.update(tick));
}

/// Turns automatic checks on or off (Settings, the launch question); a check due runs now.
pub fn set_automatic(s: &mut Clicke, on: bool) {
    prefs::set_bool(update::AUTOMATIC_CHECKS_KEY, on);
    s.updates.automatic = on;
    if on && update::is_check_due(prefs::number(update::LAST_CHECK_KEY), now()) {
        check(s, false);
    }
}

/// "Check for Updates…": checks now and says what it found.
pub fn check_now(s: &mut Clicke) {
    check(s, true);
}

/// Asks GitHub off the UI thread. Never without an app handle (tests, headless runs).
fn check(s: &mut Clicke, user_initiated: bool) {
    if s.updates.checking || rune::is_headless() {
        return;
    }
    let Some(handle) = s.handle.clone() else { return };
    s.updates.checking = true;
    tray::refresh(s);
    let spawned = rune::task::spawn("clicke update check", move || {
        let current = current_version();
        let result = fetch(clicke_mac::http::send, &current);
        handle.update(move |s, tx| finish(s, result, &current, user_initiated, tx));
    });
    if spawned.is_err() {
        s.updates.checking = false;
        tray::refresh(s);
    }
}

fn finish(s: &mut Clicke, result: Result<Outcome, CheckError>, current: &str, user_initiated: bool, tx: &mut Tx) {
    s.updates.checking = false;
    if result.is_ok() {
        prefs::set_number(update::LAST_CHECK_KEY, now());
    }
    match result {
        Ok(Outcome::Available(release)) if user_initiated => {
            s.updates.available = None;
            offer(s, release, current, tx);
        }
        Ok(Outcome::Available(release)) => {
            // Once per version: a daily reminder of the same release would nag.
            if s.updates.available.as_ref().map(|r| &r.version) != Some(&release.version) {
                toast::show(s, tx, Toast::success(available_title(&release), "arrow.down.to.line"));
            }
            s.updates.available = Some(release);
        }
        Ok(Outcome::UpToDate) => {
            s.updates.available = None;
            if user_initiated {
                toast::show(s, tx, Toast::success(tr("You’re up to date"), "checkmark.circle.fill"));
            }
        }
        Err(error) if user_initiated => toast::show(s, tx, Toast::error(crate::i18n::trf("Couldn’t check for updates. %@", &[&error]))),
        Err(error) => eprintln!("clické: update check failed: {error}"),
    }
    tray::refresh(s);
}

fn available_title(release: &Release) -> String { crate::i18n::trf("Clické %@ is available", &[&release.version]) }

/// The alert of a manual check that found a newer version.
fn offer(s: &mut Clicke, release: Release, current: &str, tx: &mut Tx) {
    let dialog = alert::dialog(
        available_title(&release),
        crate::i18n::trf("You have Clické %@. Its release page has what’s new and the download.", &[&current]),
        vec![MessageButton::default_action(tr("Open Release Page")), MessageButton::cancel(tr("Later"))],
    );
    alert::present(s, tx, dialog, move |_, clicked, _| {
        if clicked == Some(0) {
            clicke_mac::workspace::open_url(&release.page_url);
        }
    });
}

/// The release page of the update waiting, in the browser ("Update Available…").
fn open_available(s: &mut Clicke) {
    if let Some(release) = s.updates.available.take() {
        clicke_mac::workspace::open_url(&release.page_url);
    }
    tray::refresh(s);
}

/// "Check for Updates…", at the end of More Tools (Swift's place, after About).
pub fn menu_item(s: &Clicke) -> TrayItem {
    TrayItem::Action { id: CHECK_ITEM.into(), label: tr("Check for Updates…"), enabled: !s.updates.checking }
}

/// "Update Available…" before Settings… while a scheduled check's update waits for the user.
pub fn footer_item(s: &Clicke) -> Option<TrayItem> {
    s.updates.available.as_ref()?;
    Some(TrayItem::action(AVAILABLE_ITEM, tr("Update Available…")))
}

/// Handles this module's menu items; `false` for any other.
pub fn handle_menu_item(s: &mut Clicke, id: &str) -> bool {
    match id {
        CHECK_ITEM => check_now(s),
        AVAILABLE_ITEM => open_available(s),
        _ => return false,
    }
    true
}

/// Settings ▸ General ▸ Updates.
pub fn settings_section(s: &Clicke, p: &Paint) -> El {
    let row = form::toggle_row(p, "automatic-updates", &tr("Check for updates automatically"), None, s.updates.automatic, true, |s, _| {
        let on = !s.updates.automatic;
        set_automatic(s, on);
    });
    form::section(p, "updates", Some(tr("Updates")), vec![row], None)
}

#[cfg(test)]
mod tests;
