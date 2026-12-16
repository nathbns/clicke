//! Update checks: the request, a fake transport's answers, what a result changes. Never the
//! network.

use std::cell::RefCell;

use clicke_core::update::{CheckError, Outcome, Version};
use clicke_mac::http::{Request, Response, TransportError};
use rune::{TrayItem, Tx};

use super::*;
use crate::app::Clicke;

const LATEST: &str = r#"{"html_url":"https://github.com/nathbns/clicke/releases/tag/v4.1.0","tag_name":"v4.1.0","draft":false,"prerelease":false}"#;

fn answer(status: i64, body: &str) -> impl Fn(&Request) -> Result<Response, TransportError> {
    let body = body.as_bytes().to_vec();
    move |_| Ok(Response { status, body: body.clone() })
}

fn release(version: &str) -> Release {
    Release { version: Version::parse(version).unwrap(), page_url: "https://github.com/nathbns/clicke/releases/tag/v4.1.0".into() }
}

#[test]
fn asks_github_for_the_latest_release() {
    let seen = RefCell::new(None);
    let send = |request: &Request| {
        seen.replace(Some(request.clone()));
        Ok(Response { status: 200, body: LATEST.as_bytes().to_vec() })
    };
    let _ = fetch(send, "4.0");
    let request = seen.take().unwrap();
    assert_eq!(request.method, "GET");
    assert_eq!(request.url, "https://api.github.com/repos/nathbns/clicke/releases/latest");
    assert!(request.headers.contains(&("User-Agent".into(), "Clicke".into())));
    assert!(request.headers.contains(&("Accept".into(), "application/vnd.github+json".into())));
    assert!(request.body.is_none());
    assert!(request.timeout <= std::time::Duration::from_secs(30));
}

#[test]
fn reads_the_answer_against_the_running_version() {
    assert!(matches!(fetch(answer(200, LATEST), "4.0.0"), Ok(Outcome::Available(r)) if r.version == Version::parse("4.1").unwrap()));
    assert_eq!(fetch(answer(200, LATEST), "4.1"), Ok(Outcome::UpToDate));
    assert_eq!(fetch(answer(403, "{}"), "4.0"), Err(CheckError::Status(403)));
    assert_eq!(fetch(answer(200, "not json"), "4.0"), Err(CheckError::BadResponse));
    let offline = |_: &Request| Err(TransportError("The Internet connection appears to be offline.".into()));
    assert_eq!(fetch(offline, "4.0"), Err(CheckError::Network("The Internet connection appears to be offline.".into())));
}

#[test]
fn a_scheduled_find_waits_in_the_menu() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    assert!(footer_item(&s).is_none());
    s.updates.checking = true;
    finish(&mut s, Ok(Outcome::Available(release("4.1"))), "4.0", false, &mut tx);
    assert!(!s.updates.checking);
    assert_eq!(s.updates.available.as_ref().map(|r| r.version.to_string()), Some("4.1".into()));
    assert!(matches!(footer_item(&s), Some(TrayItem::Action { id, .. }) if id == "updates.available"));
    // Up to date again (the release was pulled): nothing waits.
    finish(&mut s, Ok(Outcome::UpToDate), "4.0", false, &mut tx);
    assert!(s.updates.available.is_none());
    // A failed scheduled check is quiet and changes nothing.
    s.updates.available = Some(release("4.1"));
    finish(&mut s, Err(CheckError::BadResponse), "4.0", false, &mut tx);
    assert!(s.updates.available.is_some());
}

#[test]
fn a_manual_check_reports_what_it_found() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    finish(&mut s, Ok(Outcome::UpToDate), "4.1", true, &mut tx);
    assert_eq!(s.toasts.current.as_ref().map(|t| (t.message.as_str(), t.success)), Some(("You’re up to date", true)));
    finish(&mut s, Err(CheckError::Status(404)), "4.1", true, &mut tx);
    let toast = s.toasts.current.clone().unwrap();
    assert!(!toast.success);
    assert_eq!(toast.message, "Couldn’t check for updates. No release has been published yet.");
    // A newer version: an alert (none in tests), and nothing left waiting in the menu.
    s.updates.available = Some(release("4.1"));
    finish(&mut s, Ok(Outcome::Available(release("4.2"))), "4.1", true, &mut tx);
    assert!(s.updates.available.is_none());
}

#[test]
fn the_menu_items() {
    let mut s = Clicke::new();
    assert!(matches!(menu_item(&s), TrayItem::Action { enabled: true, ref label, .. } if *label == crate::i18n::tr("Check for Updates…")));
    s.updates.checking = true;
    assert!(matches!(menu_item(&s), TrayItem::Action { enabled: false, .. }));
    assert!(!handle_menu_item(&mut s, "settings"));
    // No app handle in tests: the check doesn't start, the item stays handled.
    s.updates.checking = false;
    assert!(handle_menu_item(&mut s, "updates.check"));
    assert!(!s.updates.checking);
}
