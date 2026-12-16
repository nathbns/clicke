//! Port of `IslandActivityLayoutTests.swift` (measured with [`approximate_width`]) and of the
//! center's behaviour.

use super::*;

const M: Measure = &approximate_width;

fn action(id: &str) -> ActivityAction {
    ActivityAction::new(id, id, "circle")
}

fn recording() -> IslandActivity {
    let mut activity = IslandActivity::new("recording", "Recording", "record.circle");
    activity.style = ActivityStyle::Recording;
    activity.priority = ActivityPriority::High;
    activity.shows_timer = true;
    activity.timer_start = Some(0.0);
    activity.actions = vec![action("stop"), action("pause"), action("cancel")];
    activity
}

fn ids(actions: Vec<&ActivityAction>) -> Vec<String> {
    actions.into_iter().map(|a| a.id.clone()).collect()
}

#[test]
fn a_clock_shows_with_one_button() {
    let activity = recording();
    assert_eq!(ActivityMetrics::compact_trailing(&activity), CompactTrailing::Timer);
    assert_eq!(ids(ActivityMetrics::compact_actions(&activity, 0.0, M)), vec!["stop"]);
    let wing = ActivityMetrics::compact_wing(&activity, 0.0, M);
    assert!((IslandLayout::MINIMUM_WING..=IslandLayout::MAXIMUM_WING).contains(&wing));
}

#[test]
fn the_wing_does_not_move_with_the_clock() {
    let mut activity = recording();
    let early = ActivityMetrics::compact_wing(&activity, 0.0, M);
    activity.accumulated_time = 25.0 * 60.0;
    assert_eq!(ActivityMetrics::compact_wing(&activity, 0.0, M), early);
}

#[test]
fn the_clock_keeps_its_button_until_the_first_hour() {
    let mut activity = recording();
    activity.accumulated_time = 59.0 * 60.0;
    assert_eq!(ids(ActivityMetrics::compact_actions(&activity, 0.0, M)), vec!["stop"]);
    assert!(ActivityMetrics::compact_wing(&activity, 0.0, M) <= IslandLayout::MAXIMUM_WING);
    const { assert!(ActivityMetrics::TIMER_FONT.size >= 13.0 && ActivityMetrics::COMPACT_TITLE_FONT.size >= 13.0) };
}

#[test]
fn a_long_title_takes_the_whole_wing_without_buttons() {
    let mut activity = IslandActivity::new("posts", "Writing three thoughtful drafts for LinkedIn", "sparkles");
    activity.actions = vec![action("show"), action("cancel")];
    assert_eq!(ActivityMetrics::compact_trailing(&activity), CompactTrailing::Title);
    assert!(ActivityMetrics::compact_actions(&activity, 0.0, M).is_empty());
    assert_eq!(ActivityMetrics::compact_wing(&activity, 0.0, M), IslandLayout::MAXIMUM_WING);
}

#[test]
fn a_short_title_keeps_its_button() {
    let mut activity = IslandActivity::new("flash", "Done", "checkmark");
    activity.actions = vec![action("open"), action("close")];
    assert_eq!(ids(ActivityMetrics::compact_actions(&activity, 0.0, M)), vec!["open"]);
}

#[test]
fn progress_shows_no_buttons() {
    let mut activity = IslandActivity::new("posts", "Writing Posts…", "sparkles");
    activity.style = ActivityStyle::Intelligence;
    activity.is_indeterminate = true;
    activity.actions = vec![action("show")];
    assert_eq!(ActivityMetrics::compact_trailing(&activity), CompactTrailing::Spinner);
    assert!(ActivityMetrics::compact_actions(&activity, 0.0, M).is_empty());
    assert!(ActivityMetrics::compact_wing(&activity, 0.0, M) <= IslandLayout::MAXIMUM_WING);
    activity.is_indeterminate = false;
    activity.progress = Some(0.5);
    assert!(ActivityMetrics::compact_actions(&activity, 0.0, M).is_empty());
}

#[test]
fn ongoing_titles_shorten_to_their_first_word() {
    assert_eq!(ActivityMetrics::compact_title_in("Writing Posts…", 40.0, M), "Writing…");
    assert_eq!(ActivityMetrics::compact_title_in("Writing Posts…", 500.0, M), "Writing Posts…");
    // Only ongoing work (an ellipsis) is shortened; a single word can't be.
    assert_eq!(ActivityMetrics::compact_title_in("Recording Ready", 40.0, M), "Recording Ready");
    assert_eq!(ActivityMetrics::compact_title_in("Stitching…", 10.0, M), "Stitching…");
}

#[test]
fn progress_shows_a_ring() {
    let mut activity = IslandActivity::new("scrolling", "Stitching", "arrow.down");
    activity.progress = Some(0.4);
    assert_eq!(ActivityMetrics::compact_trailing(&activity), CompactTrailing::Progress);
    activity.progress = None;
    activity.is_indeterminate = true;
    assert_eq!(ActivityMetrics::compact_trailing(&activity), CompactTrailing::Spinner);
}

#[test]
fn flashes_are_banners_sized_to_their_text() {
    let short = IslandActivity::new("flash", "Copied", "checkmark");
    let long = IslandActivity::new("flash", "Copied and Saved to “Desktop”", "checkmark");
    assert!(short.is_banner());
    assert!(!recording().is_banner());
    assert!(ActivityMetrics::banner_width(&long, M) > ActivityMetrics::banner_width(&short, M));
}

#[test]
fn a_banner_makes_room_for_its_button() {
    let mut banner = IslandActivity::new("flash", "Moved to Trash", "trash");
    let plain = ActivityMetrics::banner_width(&banner, M);
    banner.actions = vec![action("undo")];
    assert_eq!(
        ActivityMetrics::banner_width(&banner, M),
        plain + ActivityMetrics::BANNER_SPACING + ActivityMetrics::banner_button_size()
    );
}

#[test]
fn an_expanded_activity_fits_the_island() {
    let mut activity = recording();
    let size = ActivityMetrics::expanded_size(&activity, M);
    assert_eq!(size.width, IslandLayout::ACTIVITY_WIDTH);
    assert!(size.height <= IslandLayout::ACTIVITY_MAXIMUM_BODY_HEIGHT);
    activity.progress = Some(0.5);
    assert!(ActivityMetrics::expanded_size(&activity, M).height <= IslandLayout::ACTIVITY_MAXIMUM_BODY_HEIGHT);
    activity.actions = (0..8).map(|i| action(&format!("action number {i}"))).collect();
    let wide = ActivityMetrics::expanded_size(&activity, M).width;
    assert!(wide > IslandLayout::ACTIVITY_WIDTH && wide <= IslandLayout::ACTIVITY_MAXIMUM_WIDTH);
    activity.actions = (0..20).map(|i| action(&format!("action number {i}"))).collect();
    assert_eq!(ActivityMetrics::expanded_size(&activity, M).width, IslandLayout::ACTIVITY_MAXIMUM_WIDTH);
}

#[test]
fn banners_are_compact_and_readable() {
    let banner = IslandActivity::new("flash", "Copied to Clipboard", "doc.on.clipboard.fill");
    let width = ActivityMetrics::banner_width(&banner, M);
    let text = approximate_width(&banner.title, ActivityMetrics::BANNER_FONT);
    assert!(width >= text + ActivityMetrics::BANNER_ICON_WIDTH + 2.0 * IslandLayout::BANNER_PADDING);
    let notch = Size::new(185.0, 32.0);
    let body = IslandLayout::body_size(crate::island::IslandShapeKind::Banner { width }, notch);
    assert_eq!(body.height, notch.height + IslandLayout::BANNER_HEIGHT);
    const { assert!(IslandLayout::BANNER_HEIGHT >= 30.0 && IslandLayout::BANNER_HEIGHT < 38.0) };
    assert!(ActivityMetrics::banner_button_size() < IslandLayout::BANNER_HEIGHT);
}

#[test]
fn the_expanded_view_grows_for_progress_and_buttons() {
    let mut plain = IslandActivity::new("timer", "Capturing in 5 s", "timer");
    let base = ActivityMetrics::expanded_size(&plain, M);
    plain.progress = Some(0.2);
    let with_progress = ActivityMetrics::expanded_size(&plain, M);
    plain.actions = vec![action("cancel")];
    let with_buttons = ActivityMetrics::expanded_size(&plain, M);
    assert!(with_progress.height > base.height);
    assert!(with_buttons.height > with_progress.height);
    assert!(base.width >= IslandLayout::ACTIVITY_WIDTH && with_buttons.width <= IslandLayout::ACTIVITY_MAXIMUM_WIDTH);
}

#[test]
fn formats_the_clock() {
    assert_eq!(ActivityMetrics::formatted_time(0.0), "0:00");
    assert_eq!(ActivityMetrics::formatted_time(12.9), "0:12");
    assert_eq!(ActivityMetrics::formatted_time(754.0), "12:34");
    assert_eq!(ActivityMetrics::formatted_time(3723.0), "1:02:03");
    assert_eq!(ActivityMetrics::formatted_time(-5.0), "0:00");
}

#[test]
fn compact_controls_stay_inside_a_virtual_strip() {
    assert_eq!(ActivityMetrics::compact_control_size(22.0, 32.0), 22.0);
    for height in [24.0, 25.0] {
        let size = ActivityMetrics::compact_control_size(ActivityMetrics::compact_button_size(), height);
        assert!(size <= height - 2.0 * ActivityMetrics::COMPACT_CONTROL_MARGIN);
        assert!(size >= 18.0);
    }
}

// MARK: Center

#[test]
fn the_center_shows_the_most_important_then_the_newest() {
    let mut center = IslandCenter { is_showing: true, ..IslandCenter::default() };
    assert!(center.current().is_none());
    let low = center.flash("Copied", "checkmark", ActivityStyle::Success, 0.0).unwrap();
    let scrolling = center.show(IslandActivity::new("scrolling", "Stitching", "arrow.down"), None);
    assert_eq!(center.current().map(|a| a.id), Some(scrolling));
    center.dismiss(scrolling);
    assert_eq!(center.current().map(|a| a.id), Some(low));
    // A newer one of the same priority wins.
    let posts = center.show(IslandActivity::new("posts", "Writing…", "sparkles"), None);
    let other = center.show(IslandActivity::new("timer", "Capturing in 5 s", "timer"), None);
    assert_eq!(center.current().map(|a| a.id), Some(other));
    center.dismiss_source("timer");
    assert_eq!(center.current().map(|a| a.id), Some(posts));
}

#[test]
fn one_activity_per_source() {
    let mut center = IslandCenter { is_showing: true, ..IslandCenter::default() };
    center.flash("Copied", "checkmark", ActivityStyle::Success, 0.0);
    let second = center.flash("Saved", "checkmark", ActivityStyle::Success, 0.5).unwrap();
    assert_eq!(center.activities().count(), 1);
    assert_eq!(center.activity_from("flash").map(|a| a.id), Some(second));
    // Updating an activity keeps its id.
    let mut updated = center.activity_from("flash").unwrap().clone();
    updated.title = "Saved to “Desktop”".into();
    assert_eq!(center.show(updated, Some(3.0)), second);
    assert_eq!(center.current().unwrap().title, "Saved to “Desktop”");
}

#[test]
fn flashes_go_away_by_themselves() {
    let mut center = IslandCenter::default();
    // No island on screen: the caller shows its own toast.
    assert!(center.flash("Copied", "checkmark", ActivityStyle::Success, 0.0).is_none());
    center.is_showing = true;
    center.flash("Copied", "checkmark", ActivityStyle::Success, 0.0);
    assert_eq!(center.next_expiry(), Some(IslandCenter::FLASH_DURATION));
    assert!(!center.expire(1.0));
    assert!(center.expire(1.8));
    assert!(center.current().is_none());
    center.flash("Couldn’t Copy", "exclamationmark.triangle.fill", ActivityStyle::Error, 10.0);
    assert_eq!(center.next_expiry(), Some(10.0 + IslandCenter::FLASH_ERROR_DURATION));
}
