//! Headless scenes of the island (`--window island --scene …`, `--window island-virtual` for a
//! screen without a notch), over a made-up menu bar, with demo captures and activities.

use clicke_core::island::{
    ActionRole, ActivityAction, ActivityStyle, IslandActivity, IslandCenter, IslandEvent, IslandGeometry, IslandLayout, IslandScreen,
    IslandSettings, IslandTimer,
};
use clicke_core::selection::{Rect, Size};
use rune::{App, Color, El, OverlaySpec, Pixels, el, row};

use super::overlay::{CaptureCard, DropAction, DropTarget, IslandView, QuickAction, QuickItem, ShelfItem};
use super::{OVERLAY, view};
use crate::app::Clicke;
use crate::capture::{Shot, demo};
use crate::i18n::tr;
use clicke_core::settings::CaptureMode;

type Scene = (&'static str, fn(&mut IslandView));

const SCENES: &[Scene] = &[
    ("rest", rest),
    ("peek", peek),
    ("home", home),
    ("home-shelf", home_shelf),
    ("capture", capture),
    ("capture-hover", capture_hover),
    ("banner", banner),
    ("banner-error", banner_error),
    ("banner-undo", banner_undo),
    ("compact", compact),
    ("expanded", expanded),
    ("drop", drop),
    ("drop-highlight", drop_highlight),
];

const VIRTUAL_SCENES: &[Scene] = &[("rest", rest), ("home", home), ("capture", capture), ("banner", banner), ("drop", drop)];

/// A 14-inch MacBook Pro: 1512 × 982 points, a 185-point notch.
fn notched_screen() -> IslandScreen {
    IslandScreen {
        display_id: 1,
        frame: Rect::new(0.0, 0.0, 1512.0, 982.0),
        visible_frame: Rect::new(0.0, 0.0, 1512.0, 950.0),
        safe_area_top: 32.0,
        auxiliary_top_left_width: Some(663.5),
        auxiliary_top_right_width: Some(663.5),
        is_built_in: true,
        is_main: true,
    }
}

/// An external display without a notch.
fn plain_screen() -> IslandScreen {
    IslandScreen {
        display_id: 2,
        frame: Rect::new(0.0, 0.0, 1920.0, 1080.0),
        visible_frame: Rect::new(0.0, 0.0, 1920.0, 1056.0),
        safe_area_top: 0.0,
        auxiliary_top_left_width: None,
        auxiliary_top_right_width: None,
        is_built_in: false,
        is_main: true,
    }
}

/// The island scenes, with and without a notch.
pub(crate) fn register_scenes(app: &mut App<Clicke>) {
    if !rune::is_headless() {
        return;
    }
    for (name, screen, scenes) in [(OVERLAY, notched_screen(), SCENES), ("island-virtual", plain_screen(), VIRTUAL_SCENES)] {
        let geometry = IslandGeometry::new(&screen);
        let size = geometry.canvas_rect().size();
        let mut state = IslandView::new(geometry, IslandSettings::default().configuration(false), None);
        rest(&mut state);
        let spec = OverlaySpec::new(name, (size.width as f32, size.height as f32), view::view).scenes(scenes).max_native_materials(8);
        app.overlay(spec, state);
    }
}

/// A desktop and a menu bar behind the island, with the camera housing on notched screens.
pub(super) fn backdrop(v: &IslandView, dark: bool) -> El {
    let notch = v.geometry.notch_size();
    let canvas = IslandLayout::canvas_size(notch);
    let bar = if v.geometry.has_notch { notch.height } else { 24.0 };
    let desktop = if dark { [Color::srgb_u8(28, 44, 78), Color::srgb_u8(66, 40, 92)] } else { [Color::srgb_u8(150, 190, 235), Color::srgb_u8(214, 180, 226)] };
    let mut root = el()
        .key("backdrop")
        .absolute(0.0, 0.0)
        .size(canvas.width as f32, canvas.height as f32)
        .linear_gradient(180.0, [(0.0, desktop[0]), (1.0, desktop[1])])
        .child(
            row()
                .key("menu-bar")
                .absolute(0.0, 0.0)
                .size(canvas.width as f32, bar as f32)
                .fill(if dark { Color::BLACK.alpha(0.35) } else { Color::WHITE.alpha(0.45) }),
        )
        .a11y_hidden();
    if v.geometry.has_notch {
        root = root.child(
            el().key("camera-housing")
                .absolute(((canvas.width - notch.width) / 2.0) as f32, 0.0)
                .size(notch.width as f32, notch.height as f32)
                .clip_corners([0.0, 0.0, 10.0, 10.0])
                .fill(Color::BLACK),
        );
    }
    root
}

// MARK: - States

fn reset(v: &mut IslandView) {
    let geometry = v.geometry;
    let mut fresh = IslandView::new(geometry, IslandSettings::default().configuration(false), None);
    fresh.backdrop = true;
    fresh.home = demo_home(false);
    fresh.folder_name = "Desktop".into();
    *v = fresh;
}

/// Feeds the state machine without timers (no `Tx` in scenes) and settles the shape.
fn send(v: &mut IslandView, event: IslandEvent) {
    let _ = v.machine.handle(event, 0.0);
    v.canvas_shown = true;
    v.settle_shape();
}

/// At rest: the notch alone (nothing on a screen without one).
fn rest(v: &mut IslandView) {
    reset(v);
    v.settle_shape();
}

/// The pointer rests on the notch: it grows a little before opening.
fn peek(v: &mut IslandView) {
    reset(v);
    send(v, IslandEvent::PointerEntered);
    send(v, IslandEvent::TimerFired(IslandTimer::Peek));
}

/// Open, the shelf empty (the library isn't ported).
fn home(v: &mut IslandView) {
    reset(v);
    send(v, IslandEvent::OpenHome);
}

/// Open, with recent captures in the shelf.
fn home_shelf(v: &mut IslandView) {
    reset(v);
    v.home = demo_home(true);
    send(v, IslandEvent::OpenHome);
}

fn demo_card() -> Option<CaptureCard> {
    let shot = Shot::make(demo::capture(), None)?;
    let [width, height] = shot.bitmap.point_size();
    Some(CaptureCard {
        id: 1,
        thumbnail: Pixels::from_shared(shot.thumbnail.width, shot.thumbnail.height, shot.thumbnail.rgba.clone()),
        thumbnail_size: IslandLayout::capture_thumbnail_size(Size::new(width, height)),
        pixel_size: (shot.bitmap.width, shot.bitmap.height),
        png: shot.png.clone(),
        drag_file: None,
        hovered: false,
    })
}

/// A capture just landed.
fn capture(v: &mut IslandView) {
    reset(v);
    v.card = demo_card();
    send(v, IslandEvent::CaptureArrived);
}

/// The pointer over the capture: its caption.
fn capture_hover(v: &mut IslandView) {
    capture(v);
    if let Some(card) = v.card.as_mut() {
        card.hovered = true;
    }
    v.caption.show("thumbnail", &tr("Click to edit, drag to drop anywhere"), None);
}

fn show_activity(v: &mut IslandView, mut activity: IslandActivity, expanded: bool) {
    activity.id = 7;
    v.activity = Some(activity);
    send(v, IslandEvent::ActivityChanged { is_present: true, is_new: true, presents_expanded: expanded });
}

fn flash(title: &str, symbol: &str, style: ActivityStyle) -> IslandActivity {
    let mut activity = IslandActivity::new(IslandCenter::FLASH_SOURCE, title, symbol);
    activity.style = style;
    activity
}

/// "Copied to Clipboard", under the notch.
fn banner(v: &mut IslandView) {
    reset(v);
    show_activity(v, flash(&tr("Copied to Clipboard"), "doc.on.clipboard.fill", ActivityStyle::Success), false);
}

fn banner_error(v: &mut IslandView) {
    reset(v);
    show_activity(v, flash(&tr("Couldn’t Copy"), "exclamationmark.triangle.fill", ActivityStyle::Error), false);
}

/// A message with a button ("Moved to Trash" · Undo).
fn banner_undo(v: &mut IslandView) {
    reset(v);
    let mut activity = flash(&tr("Moved to Trash"), "trash", ActivityStyle::Neutral);
    activity.actions = vec![ActivityAction::new("undo", &tr("Undo"), "arrow.uturn.backward")];
    show_activity(v, activity, false);
}

/// A tool at work (Scrolling Capture's activity: Done · Cancel).
fn tool_activity() -> IslandActivity {
    let mut activity = IslandActivity::new("scrolling", &tr("Scrolling Capture"), "rectangle.expand.vertical");
    activity.detail = Some(tr("Scroll down slowly"));
    let mut done = ActivityAction::new("done", &tr("Done"), "checkmark");
    done.role = ActionRole::Primary;
    let mut cancel = ActivityAction::new("cancel", &tr("Cancel"), "xmark");
    cancel.role = ActionRole::Destructive;
    activity.actions = vec![done, cancel];
    activity
}

fn compact(v: &mut IslandView) {
    reset(v);
    show_activity(v, tool_activity(), false);
}

fn expanded(v: &mut IslandView) {
    reset(v);
    show_activity(v, tool_activity(), true);
}

fn demo_targets() -> Vec<DropTarget> {
    vec![
        DropTarget { action: DropAction::Shelf, title: tr("Shelf"), symbol: "tray.and.arrow.down" },
        DropTarget { action: DropAction::Edit, title: tr("Edit"), symbol: "pencil" },
    ]
}

/// Images dragged toward the notch from another app.
fn drop(v: &mut IslandView) {
    reset(v);
    v.drop_targets = demo_targets();
    send(v, IslandEvent::DragEntered);
}

fn drop_highlight(v: &mut IslandView) {
    drop(v);
    v.highlighted = Some(1);
}

// MARK: - Demo Content

fn demo_home(with_shelf: bool) -> super::overlay::HomeModel {
    let item = |id: &str, mode: CaptureMode, symbol: &str, shortcut: &str| QuickItem {
        id: id.into(),
        title: tr(mode.title()),
        symbol: symbol.into(),
        shortcut: Some(shortcut.into()),
        action: QuickAction::Capture(mode),
    };
    let captures = vec![
        item("area", CaptureMode::Area, "rectangle.dashed", "⇧⌘4"),
        item("window", CaptureMode::Window, "macwindow", "⇧⌘5"),
        item("screen", CaptureMode::FullScreen, "display", "⇧⌘3"),
        QuickItem {
            id: "text.capture".into(),
            title: tr("Capture Text"),
            symbol: "text.viewfinder".into(),
            shortcut: Some("⇧⌘2".into()),
            action: QuickAction::Tool("text.capture".into()),
        },
    ];
    let shelf = if with_shelf { demo_shelf() } else { Vec::new() };
    super::overlay::HomeModel { captures, tools: Vec::new(), history: with_shelf.then_some(None), area_shortcut: Some("⌥⇧4".into()), shelf }
}

fn demo_shelf() -> Vec<ShelfItem> {
    let thumbnail = |bitmap: clicke_core::image::Bitmap| {
        Shot::make(bitmap, None).map(|shot| Pixels::from_shared(shot.thumbnail.width, shot.thumbnail.height, shot.thumbnail.rgba.clone()))
    };
    [(demo::capture(), "Safari", "10:41"), (demo::desktop(), "Desktop", "10:38"), (demo::capture(), "Safari", "Yesterday")]
        .into_iter()
        .enumerate()
        .map(|(index, (bitmap, title, detail))| ShelfItem {
            id: format!("demo-{index}"),
            thumbnail: thumbnail(bitmap),
            title: title.into(),
            detail: Some(detail.into()),
            badge: None,
            file: None,
        })
        .collect()
}

/// The phase scene `name` leaves the island in (tests).
#[cfg(test)]
pub(super) fn phase_of(name: &str) -> Option<clicke_core::island::IslandPhase> {
    let (_, scene) = SCENES.iter().find(|(n, _)| *n == name)?;
    let mut view = IslandView::new(IslandGeometry::new(&notched_screen()), IslandSettings::default().configuration(false), None);
    scene(&mut view);
    Some(view.phase())
}
