//! Port of `IslandGeometryTests.swift`.

use super::*;
use crate::island::activity::ActivityMetrics;

/// A 14-inch MacBook Pro at its default resolution (values read from `NSScreen`).
fn mac_book_pro() -> IslandScreen {
    IslandScreen {
        display_id: 1,
        frame: Rect::new(0.0, 0.0, 1512.0, 982.0),
        visible_frame: Rect::new(0.0, 0.0, 1512.0, 949.0),
        safe_area_top: 32.0,
        auxiliary_top_left_width: Some(663.0),
        auxiliary_top_right_width: Some(664.0),
        is_built_in: true,
        is_main: true,
    }
}

/// A 1440p display on the right of the MacBook, menu bar 25 points high.
fn external() -> IslandScreen {
    IslandScreen {
        display_id: 2,
        frame: Rect::new(1512.0, -200.0, 2560.0, 1440.0),
        visible_frame: Rect::new(1512.0, -200.0, 2560.0, 1415.0),
        safe_area_top: 0.0,
        auxiliary_top_left_width: None,
        auxiliary_top_right_width: None,
        is_built_in: false,
        is_main: false,
    }
}

fn contains_rect(outer: Rect, inner: Rect) -> bool {
    inner.min_x() >= outer.min_x() && inner.max_x() <= outer.max_x() && inner.min_y() >= outer.min_y() && inner.max_y() <= outer.max_y()
}

// MARK: Notch

#[test]
fn reads_the_hardware_notch() {
    let geometry = IslandGeometry::new(&mac_book_pro());
    assert!(geometry.has_notch);
    assert_eq!(geometry.notch_rect, Rect::new(663.0, 950.0, 185.0, 32.0));
    assert_eq!(geometry.sensor_rect(), geometry.notch_rect);
}

#[test]
fn a_screen_without_a_notch_gets_a_virtual_one_at_the_top_center() {
    let screen = external();
    let geometry = IslandGeometry::new(&screen);
    assert!(!geometry.has_notch);
    assert_eq!(geometry.notch_rect.height, 25.0);
    assert_eq!(geometry.notch_rect.width, IslandGeometry::VIRTUAL_NOTCH_WIDTH);
    assert_eq!(geometry.notch_rect.mid_x(), screen.frame.mid_x());
    assert_eq!(geometry.notch_rect.max_y(), screen.frame.max_y());
    assert!(geometry.hot_zone().contains(Point::new(screen.frame.mid_x(), screen.frame.max_y())));
    assert!(!geometry.hot_zone().contains(Point::new(screen.frame.mid_x(), screen.frame.max_y() - 10.0)));
}

#[test]
fn an_auto_hidden_menu_bar_falls_back_to_the_usual_height() {
    let mut screen = external();
    screen.visible_frame = screen.frame;
    assert_eq!(IslandGeometry::new(&screen).notch_rect.height, IslandGeometry::FALLBACK_MENU_BAR_HEIGHT);
}

#[test]
fn a_safe_area_without_auxiliary_areas_is_no_notch() {
    let mut screen = mac_book_pro();
    screen.auxiliary_top_left_width = None;
    assert!(!IslandGeometry::new(&screen).has_notch);
}

#[test]
fn bodies_hang_from_the_top_centered_on_the_notch() {
    let geometry = IslandGeometry::new(&mac_book_pro());
    let body = geometry.body_rect(IslandLayout::body_size(IslandShapeKind::Home, geometry.notch_size()));
    assert_eq!(body.mid_x(), geometry.notch_rect.mid_x());
    assert_eq!(body.max_y(), mac_book_pro().frame.max_y());
    assert!(geometry.interactive_rect(body.size()).contains(Point::new(body.mid_x(), mac_book_pro().frame.max_y())));
}

#[test]
fn the_canvas_holds_every_shape_with_its_shoulders_and_shadow() {
    for screen in [mac_book_pro(), external()] {
        let geometry = IslandGeometry::new(&screen);
        let canvas = geometry.canvas_rect();
        assert_eq!(canvas.max_y(), screen.frame.max_y());
        assert!((canvas.mid_x() - geometry.notch_rect.mid_x()).abs() < 0.001);
        // Whole points, so the shape lands exactly on the hardware notch.
        assert_eq!(canvas.min_x(), canvas.min_x().round());
        let kinds = [
            IslandShapeKind::Home,
            IslandShapeKind::Peek,
            IslandShapeKind::Notch,
            IslandShapeKind::Compact { wing: IslandLayout::MAXIMUM_WING },
            IslandShapeKind::Capture { thumbnail: IslandLayout::CAPTURE_THUMBNAIL_BOUNDS },
            IslandShapeKind::Drop { targets: 4 },
            IslandShapeKind::Banner { width: 2000.0 },
            IslandShapeKind::Activity { size: Size::new(IslandLayout::ACTIVITY_WIDTH, 150.0) },
        ];
        for kind in kinds {
            let body = IslandLayout::body_size(kind, geometry.notch_size());
            let top = IslandLayout::radii(kind).top;
            let shape = geometry.body_rect(body).inset(-top, 0.0);
            assert!(contains_rect(canvas.inset(IslandLayout::SHADOW_MARGIN - 1.0, 0.0), shape), "{kind:?}");
        }
    }
}

#[test]
fn local_rects_are_from_the_top_left_of_the_screen() {
    let screen = external();
    let geometry = IslandGeometry::new(&screen);
    let canvas = geometry.local_top_left(geometry.canvas_rect());
    assert_eq!(canvas.y, 0.0);
    assert!((canvas.x + canvas.width / 2.0 - screen.frame.width / 2.0).abs() < 0.001);
    let notch = geometry.local_top_left(geometry.notch_rect);
    assert_eq!((notch.y, notch.height), (0.0, 25.0));
}

// MARK: Displays

#[test]
fn built_in_display_only() {
    let screens = screens_for(IslandDisplays::BuiltIn, &[mac_book_pro(), external()]);
    assert_eq!(screens.iter().map(|s| s.display_id).collect::<Vec<_>>(), vec![1]);
}

#[test]
fn a_closed_mac_book_falls_back_to_the_main_display() {
    let mut ext = external();
    ext.is_main = true;
    let screens = screens_for(IslandDisplays::BuiltIn, &[ext]);
    assert_eq!(screens.iter().map(|s| s.display_id).collect::<Vec<_>>(), vec![2]);
}

#[test]
fn main_and_all_displays() {
    let mut ext = external();
    ext.is_main = true;
    let mut built_in = mac_book_pro();
    built_in.is_main = false;
    let ids = |v: Vec<IslandScreen>| v.iter().map(|s| s.display_id).collect::<Vec<_>>();
    assert_eq!(ids(screens_for(IslandDisplays::Main, &[built_in, ext])), vec![2]);
    assert_eq!(ids(screens_for(IslandDisplays::All, &[built_in, ext])), vec![1, 2]);
    assert!(screens_for(IslandDisplays::All, &[]).is_empty());
}

// MARK: Layout

#[test]
fn at_rest_the_shape_is_exactly_the_notch() {
    let notch = Size::new(185.0, 32.0);
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Notch, notch), notch);
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Hidden, notch).height, 0.0);
    assert_eq!(IslandLayout::radii(IslandShapeKind::Notch), IslandLayout::CLOSED_RADII);
    assert_eq!(IslandLayout::radii(IslandShapeKind::Home), IslandLayout::OPEN_RADII);
    let peek = IslandLayout::body_size(IslandShapeKind::Peek, notch);
    assert!(peek.width > notch.width && peek.height > notch.height);
}

#[test]
fn compact_wings_stay_in_bounds() {
    assert_eq!(IslandLayout::compact_wing(0.0, 0.0), IslandLayout::MINIMUM_WING);
    assert_eq!(IslandLayout::compact_wing(18.0, 60.0), 60.0 + IslandLayout::WING_PADDING + IslandLayout::WING_INNER_GAP);
    assert_eq!(IslandLayout::compact_wing(18.0, 500.0), IslandLayout::MAXIMUM_WING);
    const { assert!(IslandLayout::MAXIMUM_WING <= 84.0) };
}

#[test]
fn the_shelf_shows_three_thumbnails_across_the_panel() {
    let card = IslandLayout::SHELF_CARD_SIZE;
    let count = IslandLayout::SHELF_VISIBLE_CARDS as f64;
    let row = count * card.width + (count - 1.0) * IslandLayout::SHELF_SPACING;
    assert_eq!(IslandLayout::SHELF_VISIBLE_CARDS, 3);
    assert_eq!(IslandLayout::shelf_width(), row);
    let notch = IslandGeometry::new(&mac_book_pro()).notch_size();
    assert_eq!(IslandLayout::home_width(notch) - 2.0 * IslandLayout::CONTENT_INSET, row);
    assert!(card.width == 125.0 && card.height == 78.0);
    assert!((card.width / card.height - 1.6).abs() < 0.05);
    assert_eq!(IslandLayout::SHELF_CORNER_RADIUS, IslandLayout::OPEN_RADII.bottom - IslandLayout::CONTENT_INSET);
}

#[test]
fn the_home_panel_stacks_its_rows_on_the_grid() {
    let rows = IslandLayout::QUICK_CAPTURES_TOP
        + IslandLayout::quick_captures_height()
        + IslandLayout::SHELF_TOP
        + IslandLayout::SHELF_CARD_HEIGHT;
    assert_eq!(IslandLayout::home_height() - rows, IslandLayout::CONTENT_INSET);
    let notch = IslandGeometry::new(&mac_book_pro()).notch_size();
    let width = IslandLayout::home_width(notch);
    assert!(width == 423.0 && IslandLayout::home_height() == 154.0);
    assert!(width < 640.0 * 0.7 && IslandLayout::home_height() < 167.0);
    let wide = Size::new(300.0, 32.0);
    assert_eq!(IslandLayout::home_width(wide), wide.width + 2.0 * IslandLayout::STRIP_MINIMUM_WING);
    let wing = (width - notch.width) / 2.0;
    assert!(wing - IslandLayout::CONTENT_INSET >= 2.0 * IslandButtonSize::Small.diameter() + IslandLayout::GRID);
    assert!(wing - IslandLayout::CONTENT_INSET >= 100.0);
    let spaces = [
        IslandLayout::CONTENT_INSET,
        IslandLayout::QUICK_CAPTURES_TOP,
        IslandLayout::QUICK_SPACING,
        IslandLayout::QUICK_GROUP_SPACING,
        IslandLayout::SHELF_TOP,
        IslandLayout::SHELF_SPACING,
        IslandLayout::SHELF_ACTION_SPACING,
        IslandLayout::SHELF_ACTION_MARGIN,
        IslandLayout::CAPTURE_THUMBNAIL_TOP,
        IslandLayout::CAPTURE_SPACING,
        IslandLayout::CAPTURE_BUTTON_SPACING,
        IslandLayout::CAPTURE_GROUP_SPACING,
        IslandLayout::DROP_TARGET_TOP,
        IslandLayout::DROP_TARGET_SPACING,
        IslandLayout::BANNER_PADDING,
        IslandLayout::WING_PADDING,
    ];
    for space in spaces {
        assert_eq!(space % IslandLayout::GRID, 0.0, "{space}");
    }
    let row = IslandLayout::quick_captures_width(4, 3);
    assert_eq!(row, 7.0 * 36.0 + 5.0 * 8.0 + 24.0);
    assert!(row <= IslandLayout::shelf_width());
    assert!(IslandLayout::shelf_width() - row < 2.0 * (IslandLayout::quick_capture_diameter() + IslandLayout::QUICK_SPACING));
    assert_eq!(IslandLayout::quick_captures_width(3, 0), 3.0 * 36.0 + 2.0 * 8.0);
    assert_eq!(IslandLayout::quick_capture_diameter(), IslandButtonSize::Large.diameter());
}

#[test]
fn a_hovered_thumbnail_holds_its_buttons() {
    let card = IslandLayout::SHELF_CARD_SIZE;
    assert!(IslandLayout::shelf_actions_width() + 2.0 * IslandLayout::SHELF_ACTION_MARGIN <= card.width);
    assert_eq!(IslandLayout::shelf_actions_width(), 3.0 * IslandLayout::shelf_action_size() + 2.0 * IslandLayout::SHELF_ACTION_SPACING);
    assert!(IslandLayout::shelf_action_size() + IslandLayout::SHELF_ACTION_MARGIN < card.height / 2.0);
    assert_eq!(IslandLayout::shelf_action_size(), IslandButtonSize::Small.diameter());
}

#[test]
fn the_capture_card_holds_its_row_of_buttons() {
    let notch = Size::new(185.0, 32.0);
    let thumbnail = IslandLayout::capture_thumbnail_size(Size::new(1600.0, 1000.0));
    let card = IslandLayout::body_size(IslandShapeKind::Capture { thumbnail }, notch);
    let row = IslandLayout::capture_actions_width(IslandLayout::CAPTURE_MAXIMUM_ACTIONS);
    assert_eq!(row, 6.0 * 36.0 + 4.0 * 8.0 + 24.0);
    assert!(row + 2.0 * IslandLayout::CONTENT_INSET <= card.width);
    assert_eq!(IslandLayout::capture_actions_width(3), 3.0 * 36.0 + 2.0 * 8.0);
    assert_eq!(IslandLayout::capture_actions_width(0), 0.0);
    assert_eq!(
        card.height,
        notch.height
            + IslandLayout::CAPTURE_THUMBNAIL_TOP
            + thumbnail.height
            + IslandLayout::CAPTURE_SPACING
            + IslandLayout::capture_button_size()
            + IslandLayout::CAPTURE_BOTTOM
    );
    assert_eq!(IslandLayout::CAPTURE_THUMBNAIL_BOUNDS, Size::new(328.0, 192.0));
    assert!(thumbnail.width >= 300.0);
    assert_eq!(card.width, notch.width + 2.0 * IslandLayout::STRIP_MINIMUM_WING);
    assert!(card.width == 377.0 && card.width < 392.0);
    assert!(card.width - thumbnail.width <= 2.0 * IslandLayout::STRIP_MINIMUM_WING);
    let narrow = IslandLayout::body_size(
        IslandShapeKind::Capture { thumbnail: IslandLayout::CAPTURE_THUMBNAIL_BOUNDS },
        Size::new(120.0, 24.0),
    );
    assert_eq!(narrow.width, IslandLayout::CAPTURE_THUMBNAIL_BOUNDS.width + 2.0 * IslandLayout::CONTENT_INSET);
}

#[test]
fn the_island_fits_the_smallest_screens() {
    for screen in [mac_book_pro(), external()] {
        let canvas = IslandLayout::canvas_size(IslandGeometry::new(&screen).notch_size());
        assert!(canvas.width <= 1024.0 && canvas.height <= 640.0 * 2.0 / 3.0, "{canvas:?}");
    }
}

#[test]
fn a_virtual_notch_keeps_compact_controls_inside_its_strip() {
    assert_eq!(ActivityMetrics::compact_control_size(22.0, 32.0), 22.0);
    let virtual_notch = IslandGeometry::new(&external()).notch_size();
    let notched = IslandGeometry::new(&mac_book_pro()).notch_size();
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Home, virtual_notch).width, IslandLayout::home_width(notched));
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Home, virtual_notch).height, virtual_notch.height + IslandLayout::home_height());
}

#[test]
fn banners_are_wide_enough_but_not_too_wide() {
    let notch = Size::new(185.0, 32.0);
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Banner { width: 10.0 }, notch).width, 185.0 + IslandLayout::BANNER_MINIMUM_EXTRA_WIDTH);
    assert_eq!(IslandLayout::body_size(IslandShapeKind::Banner { width: 5000.0 }, notch).width, IslandLayout::BANNER_MAXIMUM_WIDTH);
}

#[test]
fn capture_thumbnails_fit_the_card_and_keep_their_shape() {
    let bounds = IslandLayout::CAPTURE_THUMBNAIL_BOUNDS;
    let wide = IslandLayout::capture_thumbnail_size(Size::new(1600.0, 1000.0));
    assert!(wide.width <= bounds.width && wide.height <= bounds.height);
    assert!((wide.width / wide.height - 1.6).abs() < 0.02);
    let tall = IslandLayout::capture_thumbnail_size(Size::new(400.0, 2000.0));
    assert_eq!(tall.height, bounds.height);
    assert!(tall.width >= 150.0);
    let tiny = IslandLayout::capture_thumbnail_size(Size::new(20.0, 10.0));
    assert!(tiny.width <= bounds.width && tiny.height <= bounds.height);
    let empty = IslandLayout::capture_thumbnail_size(Size::new(0.0, 10.0));
    assert_eq!(empty, Size::new(bounds.width, bounds.height * 0.6));
    let card = IslandLayout::body_size(IslandShapeKind::Capture { thumbnail: wide }, Size::new(185.0, 32.0));
    assert!(card.width >= wide.width + 2.0 * 16.0);
}

#[test]
fn fitted_radii_never_fold_the_shape() {
    let none = IslandLayout::fitted_radii(IslandLayout::OPEN_RADII, Size::new(185.0, 0.0));
    assert_eq!(none, Radii { top: 0.0, bottom: 0.0 });
    let small = IslandLayout::fitted_radii(IslandLayout::OPEN_RADII, Size::new(30.0, 20.0));
    assert!(small.bottom <= 10.0 && small.top + small.bottom <= 20.0);
    assert_eq!(IslandLayout::fitted_radii(IslandLayout::CLOSED_RADII, Size::new(185.0, 32.0)), IslandLayout::CLOSED_RADII);
}

#[test]
fn drop_targets_are_a_centered_row_under_the_notch() {
    let canvas = IslandLayout::canvas_size(Size::new(185.0, 32.0));
    let rects = IslandLayout::drop_target_rects(3, canvas, 32.0);
    assert_eq!(rects.len(), 3);
    assert!(rects.iter().all(|r| r.size() == IslandLayout::DROP_TARGET_SIZE && r.min_y() == 32.0 + IslandLayout::DROP_TARGET_TOP));
    assert!(((rects[0].min_x() + rects[2].max_x()) / 2.0 - canvas.width / 2.0).abs() < 0.001);
    assert_eq!(rects[1].min_x() - rects[0].max_x(), IslandLayout::DROP_TARGET_SPACING);
    assert_eq!(IslandLayout::drop_target_rects(9, canvas, 32.0).len(), IslandLayout::MAXIMUM_DROP_TARGETS);
    assert!(IslandLayout::drop_target_rects(0, canvas, 32.0).is_empty());

    let body = IslandLayout::body_size(IslandShapeKind::Drop { targets: 4 }, Size::new(185.0, 32.0));
    assert!(body.width >= IslandLayout::drop_row_width(4) + 2.0 * IslandLayout::CONTENT_INSET);
    assert_eq!(body.height, 32.0 + IslandLayout::DROP_TARGET_TOP + IslandLayout::DROP_TARGET_SIZE.height + IslandLayout::CONTENT_INSET);
    const { assert!(IslandLayout::DROP_TARGET_SIZE.width >= 110.0 && IslandLayout::DROP_TARGET_SIZE.height >= 84.0) };
    assert!(IslandLayout::drop_target_circle() + IslandLayout::GRID + 16.0 <= IslandLayout::DROP_TARGET_SIZE.height);
    let geometry = IslandGeometry::new(&mac_book_pro());
    assert!(geometry.drop_zone().width >= body.width);
    assert!(geometry.drop_zone().height >= body.height);
}

// MARK: Full Screen

#[test]
fn tells_full_screen_apps_from_zoomed_windows() {
    let display = Rect::new(0.0, 0.0, 1512.0, 982.0);
    assert!(is_full_screen_window(Rect::new(0.0, 32.0, 1512.0, 950.0), display, 32.0));
    assert!(is_full_screen_window(display, display, 32.0));
    assert!(!is_full_screen_window(Rect::new(0.0, 33.0, 1512.0, 949.0), display, 32.0));
    assert!(!is_full_screen_window(Rect::new(0.0, 0.0, 1500.0, 982.0), display, 32.0));
    let ext = Rect::new(1512.0, 0.0, 2560.0, 1440.0);
    assert!(is_full_screen_window(ext, ext, 0.0));
    assert!(!is_full_screen_window(Rect::new(1512.0, 25.0, 2560.0, 1415.0), ext, 0.0));
}

// MARK: Shape

#[test]
fn the_shape_has_a_flat_top_shoulders_and_rounded_bottom() {
    let rect = Rect::new(0.0, 0.0, 197.0, 32.0);
    let r = IslandLayout::CLOSED_RADII;
    let polygon = flatten(&notch_path(rect, r.top, r.bottom), 24);
    let (min_x, max_x) = polygon.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.x), hi.max(p.x)));
    let (min_y, max_y) = polygon.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    assert!(min_x <= 0.01 && max_x >= 196.99 && min_y <= 0.01 && max_y >= 31.99);
    // The body is inset by the shoulders below the top edge…
    assert!(polygon_contains(&polygon, Point::new(rect.mid_x(), rect.mid_y())));
    assert!(!polygon_contains(&polygon, Point::new(1.0, rect.max_y() - 1.0)));
    // …but the top edge spans the whole width.
    assert!(polygon_contains(&polygon, Point::new(3.0, 0.2)));
    // The bottom corners are rounded.
    assert!(!polygon_contains(&polygon, Point::new(6.5, rect.max_y() - 0.5)));
    assert!(polygon_contains(&polygon, Point::new(rect.mid_x(), rect.max_y() - 0.5)));
}

#[test]
fn an_empty_shape_draws_nothing() {
    let r = IslandLayout::OPEN_RADII;
    assert!(notch_path(Rect::new(0.0, 0.0, 185.0, 0.0), r.top, r.bottom).is_empty());
}
