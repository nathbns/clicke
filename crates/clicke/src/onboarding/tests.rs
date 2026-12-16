//! The guide's pages, moving between them, the intro's timing and the first capture.

use rune::Tx;

use super::*;
use crate::app::Clicke;

fn ids(s: &Clicke) -> Vec<&'static str> {
    pages::pages(s).iter().map(|p| p.id).collect()
}

fn guide(asks_permission: bool) -> Clicke {
    let mut s = Clicke::new();
    s.onboarding.is_open = true;
    s.onboarding.preview = true;
    s.onboarding.asks_permission = asks_permission;
    s.onboarding.granted = !asks_permission;
    s
}

#[test]
fn pages_follow_the_swift_order() {
    let s = guide(true);
    assert_eq!(ids(&s), ["welcome", "permission", "capture", "pro.island", "style", "pro.editorTabs", "firstCapture"]);
    // Allowed already when the guide opened: no page about it.
    let s = guide(false);
    assert_eq!(ids(&s), ["welcome", "capture", "pro.island", "style", "pro.editorTabs", "firstCapture"]);
}

#[test]
fn pages_have_their_buttons_and_scenes() {
    let mut s = guide(true);
    let all = pages::pages(&s);
    assert_eq!(all[0].primary, Action::GetStarted);
    assert_eq!(all[0].points.len(), 3);
    assert_eq!(all[1].primary, Action::OpenSystemSettings);
    assert_eq!(all[1].secondary, Some(Action::NotNow));
    assert_eq!(all[2].secondary, Some(Action::ChangeShortcuts));
    assert_eq!(all[3].points.len(), 6);
    assert_eq!(all[4].layout, pages::Layout::Window(1230.0 / 818.0));
    assert_eq!(all[6].primary, Action::CaptureArea);
    assert_eq!(all[6].secondary, Some(Action::Later));

    // Once allowed, the permission page only says so.
    s.onboarding.granted = true;
    let permission = &pages::pages(&s)[1];
    assert_eq!(permission.title, crate::i18n::tr("You’re All Set"));
    assert_eq!(permission.primary, Action::Continue);
    assert_eq!(permission.secondary, None);

    // No shortcut: the menu bar instead.
    s.settings.area_hotkey = None;
    let capture = &pages::pages(&s)[2];
    assert_eq!(
        capture.message,
        crate::i18n::tr("Choose Capture Area in the menu bar and select an area. The capture goes straight to the top of your screen.")
    );
}

#[test]
fn the_island_page_says_where_the_island_is() {
    let mut s = guide(false);
    s.onboarding.has_notch = true;
    assert_eq!(pages::pages(&s)[2].title, crate::i18n::tr("Everything in the Notch"));
    s.onboarding.has_notch = false;
    assert_eq!(pages::pages(&s)[2].title, crate::i18n::tr("Everything at the Top of the Screen"));
}

#[test]
fn moving_stays_inside_and_the_last_page_waits_for_a_capture() {
    let mut s = guide(false);
    let mut tx = Tx::default();
    go(&mut s, -1, &mut tx);
    assert_eq!(s.onboarding.index, 0);
    perform(&mut s, Action::GetStarted, &mut tx);
    assert_eq!(s.onboarding.index, 1);
    assert!(!s.onboarding.waiting_for_first_capture);
    go(&mut s, 10, &mut tx);
    assert_eq!(s.onboarding.index, 5);
    assert!(s.onboarding.waiting_for_first_capture);
    go(&mut s, -1, &mut tx);
    assert!(!s.onboarding.waiting_for_first_capture);

    // Later closes the guide: it won't come back by itself.
    perform(&mut s, Action::Later, &mut tx);
    assert!(!s.onboarding.is_open);
    assert!(!s.onboarding.waiting_for_first_capture);
}

#[test]
fn a_capture_goes_on_as_usual_unless_the_guide_waits_for_one() {
    let mut s = guide(false);
    let mut tx = Tx::default();
    let image = clicke_core::image::Bitmap::new(1, 1, 1.0, vec![0u8; 4]).expect("bitmap");
    assert!(!take_first_capture(&mut s, image, &mut tx));
    assert!(s.onboarding.is_open);
}

#[test]
fn the_intro_runs_in_three_seconds() {
    assert_eq!(Intro::at(0.0), Intro::Dark);
    assert_eq!(Intro::at(0.3), Intro::Risen);
    assert_eq!(Intro::at(0.99), Intro::Risen);
    assert_eq!(Intro::at(1.0), Intro::Title);
    assert_eq!(Intro::at(3.0), Intro::Over);
    assert_eq!(Intro::Dark.next_due(), Some(0.3));
    assert_eq!(Intro::Over.next_due(), None);
}

#[test]
fn the_intro_advances_on_poll_and_skips_on_return() {
    let mut s = guide(false);
    s.onboarding.intro = Intro::Dark;
    let mut tx = Tx::default();
    assert!(!poll(&mut s, 10.0, &mut tx), "the clock starts");
    assert!(poll(&mut s, 10.4, &mut tx));
    assert_eq!(s.onboarding.intro, Intro::Risen);
    assert!(poll(&mut s, 11.2, &mut tx));
    assert_eq!(s.onboarding.intro, Intro::Title);
    let enter = rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() };
    assert!(on_key(&mut s, &enter, &mut tx));
    assert_eq!(s.onboarding.intro, Intro::Over);
    // Then Return presses the main button.
    assert!(on_key(&mut s, &enter, &mut tx));
    assert_eq!(s.onboarding.index, 1);
}

#[test]
fn the_tour_runs_its_steps_then_ends() {
    let mut s = Clicke::new();
    let mut tx = Tx::default();
    tour::start(&mut s, &mut tx);
    assert_eq!(s.onboarding.tour.step, Some(tour::Step::Modes));
    tour::next(&mut s, &mut tx);
    tour::next(&mut s, &mut tx);
    assert_eq!(s.onboarding.tour.step, Some(tour::Step::Export));
    tour::next(&mut s, &mut tx);
    assert!(!tour::is_running(&s));
    tour::start(&mut s, &mut tx);
    let escape = rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() };
    assert!(tour::handle_key(&mut s, &escape, &mut tx));
    assert!(!tour::is_running(&s));
    assert!(!tour::handle_key(&mut s, &escape, &mut tx));
}

#[test]
fn the_films_ship_with_the_sources() {
    for name in ["onboarding-capture", "onboarding-editor", "onboarding-notch", "onboarding-tabs"] {
        assert!(video_path(name).is_some(), "{name}.mov");
    }
}
