//! Where the island lives on a screen, and its sizes. Port of `IslandGeometry.swift` (screens,
//! display choice, geometry, shape kinds, layout, full-screen detection) and `NotchShape.swift`.
//!
//! Rects are in global AppKit coordinates (points, origin at the bottom left of the main
//! display, y up) unless a function says otherwise.

use crate::island::settings::IslandDisplays;
use crate::selection::{Point, Rect, Size};

// MARK: - Screen

/// A screen as the island sees it. Plain values, so the geometry is tested without `NSScreen`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandScreen {
    pub display_id: u32,
    /// In global AppKit coordinates.
    pub frame: Rect,
    pub visible_frame: Rect,
    /// `NSScreen.safeAreaInsets.top`: the notch's height, 0 without a notch.
    pub safe_area_top: f64,
    /// Widths of `auxiliaryTopLeftArea` and `auxiliaryTopRightArea`, the menu bar on each side of
    /// the notch. `None` without a notch.
    pub auxiliary_top_left_width: Option<f64>,
    pub auxiliary_top_right_width: Option<f64>,
    pub is_built_in: bool,
    /// The display with the menu bar (`NSScreen.screens.first`).
    pub is_main: bool,
}

/// The screens that get an island for the user's choice.
pub fn screens_for(choice: IslandDisplays, screens: &[IslandScreen]) -> Vec<IslandScreen> {
    let main = screens.iter().find(|s| s.is_main).or_else(|| screens.first()).copied();
    match choice {
        IslandDisplays::BuiltIn => {
            let built_in: Vec<IslandScreen> = screens.iter().filter(|s| s.is_built_in).copied().collect();
            // A closed MacBook or a desktop Mac: the main display instead.
            if built_in.is_empty() { main.into_iter().collect() } else { built_in }
        }
        IslandDisplays::Main => main.into_iter().collect(),
        IslandDisplays::All => screens.to_vec(),
    }
}

// MARK: - Geometry

/// Where the island lives on one screen: the hardware notch, or a virtual one hanging from the
/// top center of a screen without a notch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandGeometry {
    pub display_id: u32,
    pub screen_frame: Rect,
    /// Whether the screen has a camera housing (otherwise the island is virtual: hidden at rest).
    pub has_notch: bool,
    /// The hardware notch, or where the virtual one hangs (menu bar height).
    pub notch_rect: Rect,
}

impl IslandGeometry {
    /// Width of the virtual notch on screens without one.
    pub const VIRTUAL_NOTCH_WIDTH: f64 = 160.0;
    /// Menu bar height when it can't be read (it auto-hides).
    pub const FALLBACK_MENU_BAR_HEIGHT: f64 = 24.0;
    /// Width of the strip at the top center of a screen without a notch where the pointer
    /// reveals the island. No wider than the peek, which then stays under the pointer.
    pub const HOT_ZONE_WIDTH: f64 = Self::VIRTUAL_NOTCH_WIDTH;

    pub fn new(screen: &IslandScreen) -> IslandGeometry {
        let frame = screen.frame;
        let notch = match (screen.auxiliary_top_left_width, screen.auxiliary_top_right_width) {
            (Some(left), Some(right)) if screen.safe_area_top > 0.0 && frame.width - left - right > 0.0 => {
                Some(Rect::new(frame.min_x() + left, frame.max_y() - screen.safe_area_top, frame.width - left - right, screen.safe_area_top))
            }
            _ => None,
        };
        let notch_rect = notch.unwrap_or_else(|| {
            let menu_bar_height = frame.max_y() - screen.visible_frame.max_y();
            let height = if menu_bar_height > 0.0 { menu_bar_height } else { Self::FALLBACK_MENU_BAR_HEIGHT };
            Rect::new((frame.mid_x() - Self::VIRTUAL_NOTCH_WIDTH / 2.0).round(), frame.max_y() - height, Self::VIRTUAL_NOTCH_WIDTH, height)
        });
        IslandGeometry { display_id: screen.display_id, screen_frame: frame, has_notch: notch.is_some(), notch_rect }
    }

    pub fn notch_size(&self) -> Size {
        self.notch_rect.size()
    }

    pub fn top(&self) -> f64 {
        self.screen_frame.max_y()
    }

    /// The body of a shape of `size`, hanging from the top of the screen, centered on the notch.
    pub fn body_rect(&self, size: Size) -> Rect {
        Rect::new(self.notch_rect.mid_x() - size.width / 2.0, self.top() - size.height, size.width, size.height)
    }

    /// Where the pointer counts as over the island showing a body of `size`. It reaches a little
    /// above the screen, so the topmost row of pixels is inside.
    pub fn interactive_rect(&self, size: Size) -> Rect {
        let body = self.body_rect(size);
        Rect::new(body.min_x(), body.min_y(), body.width, body.height + 2.0)
    }

    /// Where the pointer reveals a virtual island at rest: the top edge, around the center.
    pub fn hot_zone(&self) -> Rect {
        Rect::new(self.notch_rect.mid_x() - Self::HOT_ZONE_WIDTH / 2.0, self.top() - 3.0, Self::HOT_ZONE_WIDTH, 5.0)
    }

    /// Where dragging an image toward the notch opens the drop targets.
    pub fn drop_zone(&self) -> Rect {
        let width = 660.0;
        let height = self.notch_rect.height + 160.0;
        Rect::new(self.notch_rect.mid_x() - width / 2.0, self.top() - height, width, height + 2.0)
    }

    /// The panel's frame while the island is open or moving: room for the largest shape, its
    /// shoulders and its shadow. Centered on the notch, flush with the top of the screen.
    pub fn canvas_rect(&self) -> Rect {
        let size = IslandLayout::canvas_size(self.notch_size());
        Rect::new(self.notch_rect.mid_x() - size.width / 2.0, self.top() - size.height, size.width, size.height)
    }

    /// The panel's frame at rest on a notched screen: exactly the notch, so it notices the
    /// pointer without covering anything of the menu bar.
    pub fn sensor_rect(&self) -> Rect {
        self.notch_rect
    }

    /// `rect` in points from the top left of this screen (where an overlay is placed).
    pub fn local_top_left(&self, rect: Rect) -> Rect {
        Rect::new(rect.min_x() - self.screen_frame.min_x(), self.screen_frame.max_y() - rect.max_y(), rect.width, rect.height)
    }
}

// MARK: - Layout

/// What the island draws, and so its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IslandShapeKind {
    /// A virtual notch at rest: nothing.
    Hidden,
    /// At rest on a notched screen: exactly the hardware notch.
    Notch,
    /// The pointer is over it: a little larger.
    Peek,
    /// An activity, compact: wings on both sides of the notch.
    Compact { wing: f64 },
    /// A short message under the notch.
    Banner { width: f64 },
    /// An activity, expanded.
    Activity { size: Size },
    Home,
    /// A new capture: its thumbnail fitted in `thumbnail`.
    Capture { thumbnail: Size },
    Drop { targets: usize },
}

impl IslandShapeKind {
    /// Whether it's open enough to cast a shadow.
    pub fn casts_shadow(self) -> bool {
        !matches!(self, IslandShapeKind::Hidden | IslandShapeKind::Notch | IslandShapeKind::Peek | IslandShapeKind::Compact { .. })
    }
}

/// The concave shoulders where the shape meets the top of the screen, and its rounded bottom
/// corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    pub top: f64,
    pub bottom: f64,
}

/// The island's buttons: small (24 pt) and large (36 pt) glass circles. Port of
/// `IslandButtonSize`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandButtonSize {
    Small,
    Large,
}

impl IslandButtonSize {
    pub fn diameter(self) -> f64 {
        match self {
            IslandButtonSize::Small => 24.0,
            IslandButtonSize::Large => 36.0,
        }
    }

    /// The symbol's point size.
    pub fn symbol_size(self) -> f64 {
        match self {
            IslandButtonSize::Small => 11.0,
            IslandButtonSize::Large => 15.0,
        }
    }
}

/// Sizes of the island. Bodies are the black area under the top edge, without the shoulders that
/// flare into the menu bar (`Radii::top` on each side).
pub struct IslandLayout;

impl IslandLayout {
    // Shape radii (research: closed 6/14, open ≈19/24).
    pub const CLOSED_RADII: Radii = Radii { top: 6.0, bottom: 14.0 };
    pub const PEEK_RADII: Radii = Radii { top: 7.0, bottom: 15.0 };
    pub const BANNER_RADII: Radii = Radii { top: 10.0, bottom: 19.0 };
    pub const ACTIVITY_RADII: Radii = Radii { top: 15.0, bottom: 22.0 };
    pub const OPEN_RADII: Radii = Radii { top: 19.0, bottom: 24.0 };

    /// How much the island grows under the pointer.
    pub const PEEK_GROWTH: Size = Size::new(14.0, 4.0);

    // Compact wings: one glyph, one value, at most one button, never hiding much of the menu bar.
    pub const MINIMUM_WING: f64 = 40.0;
    pub const MAXIMUM_WING: f64 = 84.0;
    /// Between a wing's content and its outer end.
    pub const WING_PADDING: f64 = 8.0;
    /// Between a wing's content and the notch.
    pub const WING_INNER_GAP: f64 = 6.0;

    /// The grid: every space is a multiple of 8 points (4 inside a control).
    pub const GRID: f64 = 8.0;

    // Banner: one line under the notch.
    pub const BANNER_HEIGHT: f64 = 32.0;
    pub const BANNER_MINIMUM_EXTRA_WIDTH: f64 = 64.0;
    pub const BANNER_MAXIMUM_WIDTH: f64 = 520.0;
    /// Between the banner's content and its sides.
    pub const BANNER_PADDING: f64 = 16.0;

    // Expanded activity.
    pub const ACTIVITY_WIDTH: f64 = 400.0;
    pub const ACTIVITY_MAXIMUM_WIDTH: f64 = 520.0;
    pub const ACTIVITY_MINIMUM_BODY_HEIGHT: f64 = 56.0;
    /// Room for the tallest expanded activity (its row, a progress bar).
    pub const ACTIVITY_MAXIMUM_BODY_HEIGHT: f64 = 80.0;

    /// Panels: the same inset on every side, concentric with the open shape (24 − 16 = 8).
    pub const CONTENT_INSET: f64 = 16.0;
    /// Panels hug their rows, but their strip reaches at least this far on each side of the
    /// notch: room for a capture's size (or Close, or history · settings) beside the camera.
    pub const STRIP_MINIMUM_WING: f64 = 96.0;

    /// The width of a panel holding rows of `content` points under a notch of `notch`.
    pub fn panel_width(content: f64, notch: Size) -> f64 {
        (content + 2.0 * Self::CONTENT_INSET).max(notch.width + 2.0 * Self::STRIP_MINIMUM_WING)
    }

    // Home: the strip (caption · history · settings), one row of quick captures, the shelf.
    /// The home panel hugs its widest row (the shelf, then the quick captures).
    pub fn home_width(notch: Size) -> f64 {
        Self::panel_width(Self::shelf_width().max(Self::quick_captures_width(4, 3)), notch)
    }
    /// Between the strip and the quick captures.
    pub const QUICK_CAPTURES_TOP: f64 = 8.0;
    /// A quick capture: a large glass button.
    pub fn quick_capture_diameter() -> f64 {
        IslandButtonSize::Large.diameter()
    }
    pub fn quick_captures_height() -> f64 {
        Self::quick_capture_diameter()
    }
    /// Between two buttons of a group, and between the captures and the tools.
    pub const QUICK_SPACING: f64 = 8.0;
    pub const QUICK_GROUP_SPACING: f64 = 24.0;
    /// Between the quick captures and the shelf.
    pub const SHELF_TOP: f64 = 16.0;
    /// The home panel under the top strip; the shelf ends `CONTENT_INSET` above its bottom.
    pub fn home_height() -> f64 {
        Self::QUICK_CAPTURES_TOP + Self::quick_captures_height() + Self::SHELF_TOP + Self::SHELF_CARD_HEIGHT + Self::CONTENT_INSET
    }

    /// The width of a row of quick captures: `captures` buttons, then `tools` after a wider gap.
    pub fn quick_captures_width(captures: usize, tools: usize) -> f64 {
        let group = |count: usize| {
            if count > 0 { count as f64 * Self::quick_capture_diameter() + (count - 1) as f64 * Self::QUICK_SPACING } else { 0.0 }
        };
        group(captures) + group(tools) + if captures > 0 && tools > 0 { Self::QUICK_GROUP_SPACING } else { 0.0 }
    }

    // Shelf: three thumbnails in view, with the shape of a capture (16:10).
    pub const SHELF_VISIBLE_CARDS: usize = 3;
    pub const SHELF_SPACING: f64 = 8.0;
    pub const SHELF_CARD_HEIGHT: f64 = 78.0;
    /// Concentric with the panel's bottom corners (24 − 16).
    pub const SHELF_CORNER_RADIUS: f64 = 8.0;
    pub const SHELF_CARD_SIZE: Size = Size::new(125.0, Self::SHELF_CARD_HEIGHT);
    /// The shelf in view: `SHELF_VISIBLE_CARDS` thumbnails and the spaces between them.
    pub fn shelf_width() -> f64 {
        let count = Self::SHELF_VISIBLE_CARDS as f64;
        count * Self::SHELF_CARD_SIZE.width + (count - 1.0) * Self::SHELF_SPACING
    }

    /// A hovered thumbnail's buttons (Copy · Edit · More), small glass buttons at its bottom.
    pub const SHELF_ACTION_COUNT: usize = 3;
    pub fn shelf_action_size() -> f64 {
        IslandButtonSize::Small.diameter()
    }
    pub const SHELF_ACTION_SPACING: f64 = 8.0;
    /// Between the buttons and the thumbnail's bottom edge.
    pub const SHELF_ACTION_MARGIN: f64 = 8.0;
    pub fn shelf_actions_width() -> f64 {
        let n = Self::SHELF_ACTION_COUNT as f64;
        n * Self::shelf_action_size() + (n - 1.0) * Self::SHELF_ACTION_SPACING
    }

    // Capture card: the strip (size · close), the thumbnail, one row of actions.
    pub const CAPTURE_THUMBNAIL_BOUNDS: Size = Size::new(328.0, 192.0);
    pub const CAPTURE_CORNER_RADIUS: f64 = 12.0;
    /// Between the top strip and the thumbnail.
    pub const CAPTURE_THUMBNAIL_TOP: f64 = 8.0;
    /// Copy · Save… · Edit, then Annotate · Pin · Post, as large glass buttons.
    pub const CAPTURE_MAXIMUM_ACTIONS: usize = 6;
    pub fn capture_button_size() -> f64 {
        IslandButtonSize::Large.diameter()
    }
    pub const CAPTURE_BUTTON_SPACING: f64 = 8.0;
    pub const CAPTURE_GROUP_SPACING: f64 = 24.0;
    pub const CAPTURE_SPACING: f64 = 16.0;
    pub const CAPTURE_BOTTOM: f64 = Self::CONTENT_INSET;

    /// The width of the capture card's row: `actions` buttons, in two groups of three.
    pub fn capture_actions_width(actions: usize) -> f64 {
        if actions == 0 {
            return 0.0;
        }
        let n = actions as f64;
        n * Self::capture_button_size()
            + (n - 1.0) * Self::CAPTURE_BUTTON_SPACING
            + if actions > 3 { Self::CAPTURE_GROUP_SPACING - Self::CAPTURE_BUTTON_SPACING } else { 0.0 }
    }

    // Drop targets: a glass button and its name per target.
    pub const DROP_TARGET_SIZE: Size = Size::new(112.0, 84.0);
    pub const DROP_TARGET_SPACING: f64 = 8.0;
    pub const DROP_TARGET_CORNER_RADIUS: f64 = 16.0;
    pub fn drop_target_circle() -> f64 {
        IslandButtonSize::Large.diameter()
    }
    /// Space between the top strip and the drop targets.
    pub const DROP_TARGET_TOP: f64 = 8.0;
    /// The drop panel under the top strip.
    pub fn drop_height() -> f64 {
        Self::DROP_TARGET_TOP + Self::DROP_TARGET_SIZE.height + Self::CONTENT_INSET
    }
    /// The drop panel reaches at least this far on each side of the notch.
    pub const DROP_MINIMUM_WING: f64 = 112.0;
    pub const MAXIMUM_DROP_TARGETS: usize = 4;

    // Canvas.
    pub const SHADOW_MARGIN: f64 = 34.0;

    /// The body for `kind` under a notch of `notch`.
    pub fn body_size(kind: IslandShapeKind, notch: Size) -> Size {
        match kind {
            IslandShapeKind::Hidden => Size::new(notch.width, 0.0),
            IslandShapeKind::Notch => notch,
            IslandShapeKind::Peek => Size::new(notch.width + Self::PEEK_GROWTH.width, notch.height + Self::PEEK_GROWTH.height),
            IslandShapeKind::Compact { wing } => Size::new(notch.width + 2.0 * wing, notch.height),
            IslandShapeKind::Banner { width } => Size::new(
                width.max(notch.width + Self::BANNER_MINIMUM_EXTRA_WIDTH).min(Self::BANNER_MAXIMUM_WIDTH),
                notch.height + Self::BANNER_HEIGHT,
            ),
            IslandShapeKind::Activity { size } => Size::new(
                size.width.max(notch.width + 2.0 * Self::MINIMUM_WING),
                notch.height + size.height.max(Self::ACTIVITY_MINIMUM_BODY_HEIGHT),
            ),
            IslandShapeKind::Home => Size::new(Self::home_width(notch), notch.height + Self::home_height()),
            IslandShapeKind::Capture { thumbnail } => Size::new(
                Self::panel_width(thumbnail.width.max(Self::capture_actions_width(Self::CAPTURE_MAXIMUM_ACTIONS)), notch),
                notch.height
                    + Self::CAPTURE_THUMBNAIL_TOP
                    + thumbnail.height
                    + Self::CAPTURE_SPACING
                    + Self::capture_button_size()
                    + Self::CAPTURE_BOTTOM,
            ),
            IslandShapeKind::Drop { targets } => Size::new(
                (notch.width + 2.0 * Self::DROP_MINIMUM_WING).max(Self::drop_row_width(targets) + 2.0 * Self::CONTENT_INSET),
                notch.height + Self::drop_height(),
            ),
        }
    }

    pub fn radii(kind: IslandShapeKind) -> Radii {
        match kind {
            IslandShapeKind::Hidden | IslandShapeKind::Notch | IslandShapeKind::Compact { .. } => Self::CLOSED_RADII,
            IslandShapeKind::Peek => Self::PEEK_RADII,
            IslandShapeKind::Banner { .. } => Self::BANNER_RADII,
            IslandShapeKind::Activity { .. } => Self::ACTIVITY_RADII,
            IslandShapeKind::Home | IslandShapeKind::Capture { .. } | IslandShapeKind::Drop { .. } => Self::OPEN_RADII,
        }
    }

    /// Radii that fit a body of `size` (a body shorter than its corners would fold over).
    pub fn fitted_radii(radii: Radii, size: Size) -> Radii {
        let bottom = radii.bottom.min(size.height / 2.0).min(size.width / 2.0).max(0.0);
        let top = radii.top.min(size.height - bottom).max(0.0);
        Radii { top, bottom }
    }

    /// The width of a compact wing holding content of `leading` and `trailing` points.
    pub fn compact_wing(leading: f64, trailing: f64) -> f64 {
        (leading.max(trailing) + Self::WING_PADDING + Self::WING_INNER_GAP).clamp(Self::MINIMUM_WING, Self::MAXIMUM_WING).ceil()
    }

    /// Room for content in a compact wing at its widest.
    pub fn compact_wing_room() -> f64 {
        Self::MAXIMUM_WING - Self::WING_PADDING - Self::WING_INNER_GAP
    }

    /// The capture's thumbnail, fitted in the card (never upscaled beyond the bounds' height).
    pub fn capture_thumbnail_size(point_size: Size) -> Size {
        let bounds = Self::CAPTURE_THUMBNAIL_BOUNDS;
        if point_size.width <= 0.0 || point_size.height <= 0.0 {
            return Size::new(bounds.width, bounds.height * 0.6);
        }
        let scale = (bounds.width / point_size.width).min(bounds.height / point_size.height);
        // Very wide or very tall captures keep a usable card.
        let width = (point_size.width * scale).round().max(150.0);
        let height = (point_size.height * scale).round().max(68.0);
        Size::new(width.min(bounds.width), height.min(bounds.height))
    }

    pub fn drop_row_width(targets: usize) -> f64 {
        let count = targets.clamp(1, Self::MAXIMUM_DROP_TARGETS) as f64;
        count * Self::DROP_TARGET_SIZE.width + (count - 1.0) * Self::DROP_TARGET_SPACING
    }

    /// Room for every shape (with shoulders and shadow) under a notch of `notch`.
    pub fn canvas_size(notch: Size) -> Size {
        let kinds = [
            IslandShapeKind::Home,
            IslandShapeKind::Capture { thumbnail: Self::CAPTURE_THUMBNAIL_BOUNDS },
            IslandShapeKind::Drop { targets: Self::MAXIMUM_DROP_TARGETS },
            IslandShapeKind::Activity { size: Size::new(Self::ACTIVITY_MAXIMUM_WIDTH, Self::ACTIVITY_MAXIMUM_BODY_HEIGHT) },
            IslandShapeKind::Banner { width: Self::BANNER_MAXIMUM_WIDTH },
            IslandShapeKind::Compact { wing: Self::MAXIMUM_WING },
        ];
        let (mut width, mut height) = (0.0_f64, 0.0_f64);
        for kind in kinds {
            let body = Self::body_size(kind, notch);
            width = width.max(body.width + 2.0 * Self::radii(kind).top);
            height = height.max(body.height);
        }
        let mut canvas_width = (width + 2.0 * Self::SHADOW_MARGIN).ceil();
        // Same parity as the notch: the canvas starts on a whole point and the shape lands
        // exactly on the hardware notch.
        if (canvas_width - notch.width.round()) % 2.0 != 0.0 {
            canvas_width += 1.0;
        }
        Size::new(canvas_width, (height + Self::SHADOW_MARGIN + 8.0).ceil())
    }

    /// Where each drop target sits in a canvas of `canvas` (origin at the top left): a centered
    /// row under the notch, as the drop view lays them out.
    pub fn drop_target_rects(count: usize, canvas: Size, notch_height: f64) -> Vec<Rect> {
        let count = count.min(Self::MAXIMUM_DROP_TARGETS);
        if count == 0 {
            return Vec::new();
        }
        let row_width = Self::drop_row_width(count);
        let origin_x = (canvas.width - row_width) / 2.0;
        let origin_y = notch_height + Self::DROP_TARGET_TOP;
        (0..count)
            .map(|i| {
                Rect::new(
                    origin_x + i as f64 * (Self::DROP_TARGET_SIZE.width + Self::DROP_TARGET_SPACING),
                    origin_y,
                    Self::DROP_TARGET_SIZE.width,
                    Self::DROP_TARGET_SIZE.height,
                )
            })
            .collect()
    }
}

// MARK: - Full Screen

/// Whether a window of `bounds` fills `display` the way a full-screen app does (Core Graphics
/// coordinates, origin at the top left). A zoomed window starts under the menu bar, a
/// full-screen one at the top of the screen or right under the notch.
pub fn is_full_screen_window(bounds: Rect, display: Rect, notch_height: f64) -> bool {
    (bounds.min_x() - display.min_x()).abs() < 1.0
        && (bounds.width - display.width).abs() < 1.0
        && (bounds.max_y() - display.max_y()).abs() < 1.0
        && bounds.min_y() <= display.min_y() + notch_height + 0.5
}

// MARK: - Shape

/// One step of the island's outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathStep {
    MoveTo(Point),
    LineTo(Point),
    /// A quadratic curve to `to` through `control`.
    QuadTo { control: Point, to: Point },
    Close,
}

/// The island's outline in `rect` (y down, origin at the top left): a flat top as wide as the
/// rect, concave shoulders of `top_radius` meeting the top edge, the body hanging between them,
/// its bottom corners rounded by `bottom_radius`. Empty when the rect has no area. Port of
/// `NotchShape.path(in:)`.
pub fn notch_path(rect: Rect, top_radius: f64, bottom_radius: f64) -> Vec<PathStep> {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return Vec::new();
    }
    let top = top_radius.min(rect.width / 4.0).min(rect.height).max(0.0);
    let bottom = bottom_radius.min((rect.width - 2.0 * top) / 2.0).min(rect.height - top).max(0.0);
    let (min_x, min_y, max_x, max_y) = (rect.min_x(), rect.min_y(), rect.max_x(), rect.max_y());
    let p = Point::new;
    vec![
        PathStep::MoveTo(p(min_x, min_y)),
        PathStep::QuadTo { control: p(min_x + top, min_y), to: p(min_x + top, min_y + top) },
        PathStep::LineTo(p(min_x + top, max_y - bottom)),
        PathStep::QuadTo { control: p(min_x + top, max_y), to: p(min_x + top + bottom, max_y) },
        PathStep::LineTo(p(max_x - top - bottom, max_y)),
        PathStep::QuadTo { control: p(max_x - top, max_y), to: p(max_x - top, max_y - bottom) },
        PathStep::LineTo(p(max_x - top, min_y + top)),
        PathStep::QuadTo { control: p(max_x - top, min_y), to: p(max_x, min_y) },
        PathStep::Close,
    ]
}

/// `steps` as a polygon, each curve cut into `segments` lines (hit tests and tests).
pub fn flatten(steps: &[PathStep], segments: usize) -> Vec<Point> {
    let mut points = Vec::new();
    let mut current = Point::default();
    for step in steps {
        match *step {
            PathStep::MoveTo(p) | PathStep::LineTo(p) => {
                points.push(p);
                current = p;
            }
            PathStep::QuadTo { control, to } => {
                for i in 1..=segments.max(1) {
                    let t = i as f64 / segments.max(1) as f64;
                    let u = 1.0 - t;
                    points.push(Point::new(
                        u * u * current.x + 2.0 * u * t * control.x + t * t * to.x,
                        u * u * current.y + 2.0 * u * t * control.y + t * t * to.y,
                    ));
                }
                current = to;
            }
            PathStep::Close => {}
        }
    }
    points
}

/// Whether `point` is inside the polygon `polygon` (even-odd).
pub fn polygon_contains(polygon: &[Point], point: Point) -> bool {
    let mut inside = false;
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + n - 1) % n]);
        if (a.y > point.y) != (b.y > point.y) && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
