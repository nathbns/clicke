//! Activities in the island (ports `IslandActivityViews` and the pieces of
//! `IslandAnimatedGlyphs` this build uses): a message hanging under the notch, the compact
//! presentation in the menu bar (a glyph on the left, a value on the right) and the expanded
//! one. Recording activities (the pulsing dot, the clock, the level meter) aren't in this build.

use clicke_core::island::{
    ActionRole, ActivityAction, ActivityMetrics, ActivityStyle, CompactTrailing, IslandActivity, IslandButtonSize, IslandLayout,
    IslandShapeKind,
};
use clicke_core::selection::Size;
use rune::{Color, El, LineCap, LoopSpec, Path, Shape, TextStyle, Tx, col, el, icon, row, text};

use super::glyphs::glyph as symbol;
use super::overlay::{IslandView, measure};
use super::style::{self, ButtonRole, IslandButton, Palette};
use crate::i18n::tr;

/// OpenCode's medium weight, for the island's titles.
const MEDIUM: f32 = 530.0;

/// The activity's symbol in its style's color.
pub(super) fn glyph(activity: &IslandActivity, size: f64) -> El {
    let color = style::tint(activity.style);
    let image = icon(symbol(&activity.symbol_name), (size * 0.8 * 1.2) as f32).color(color);
    let mut symbol_el = el().size(size as f32, size as f32).center().child(image).a11y_hidden();
    if activity.style == ActivityStyle::Intelligence && activity.is_indeterminate {
        // Breathing sparkles while AI works.
        symbol_el = symbol_el.looping(LoopSpec::opacity(1.6, 0.0, 0.55, 1.0));
    }
    symbol_el
}

/// An activity's button: plain, prominent in the activity's color for its primary action.
pub(super) fn action_button(activity: &IslandActivity, action: &ActivityAction, size: IslandButtonSize, diameter: Option<f64>) -> El {
    let tint = if activity.is_banner() { Color::WHITE } else { style::tint(activity.style) };
    let role = match action.role {
        ActionRole::Normal => ButtonRole::Normal,
        ActionRole::Primary => ButtonRole::Prominent(tint),
        ActionRole::Destructive => ButtonRole::Destructive,
    };
    let mut button = IslandButton::new(&action.symbol_name, action.title.clone()).role(role);
    if size == IslandButtonSize::Small {
        button = button.small();
    }
    if let Some(diameter) = diameter {
        button = button.diameter(diameter);
    }
    let (activity_id, action_id) = (activity.id, action.id.clone());
    button.build(&format!("action-{}", action.id), move |v: &mut IslandView, _: &mut Tx| {
        let action_id = action_id.clone();
        v.app_do(move |s, tx| super::activity_action(s, activity_id, &action_id, tx));
    })
}

// MARK: - Banner

/// A flash message hanging under the notch: "Copied to Clipboard", or "Moved to Trash" with Undo.
pub(super) fn banner(activity: &IslandActivity, notch: Size) -> El {
    let width = ActivityMetrics::banner_width(activity, &measure);
    let body = IslandLayout::body_size(IslandShapeKind::Banner { width }, notch);
    let tint = style::tint(activity.style);
    let mut line = row()
        .key("banner-line")
        .h((IslandLayout::BANNER_HEIGHT - 4.0) as f32)
        .px(IslandLayout::BANNER_PADDING as f32)
        .gap(ActivityMetrics::BANNER_SPACING as f32)
        .items_center()
        .child(
            row()
                .gap(ActivityMetrics::BANNER_SPACING as f32)
                .items_center()
                .shrink()
                .role("status")
                .label(activity.title.clone())
                .child(
                    el().w(ActivityMetrics::BANNER_ICON_WIDTH as f32)
                        .center()
                        .child(icon(symbol(&activity.symbol_name), 17.0).color(tint))
                        .a11y_hidden(),
                )
                .child(
                    text(activity.title.clone())
                        .font(TextStyle::new(ActivityMetrics::BANNER_FONT.size as f32, MEDIUM))
                        .color(style::Palette { increased_contrast: false }.primary())
                        .truncate()
                        .a11y_hidden(),
                ),
        );
    if let Some(action) = activity.actions.first() {
        line = line.child(action_button(activity, action, IslandButtonSize::Small, None));
    }
    col()
        .key("banner")
        .size(body.width as f32, body.height as f32)
        .items_center()
        .child(el().h(notch.height as f32))
        .child(line)
}

// MARK: - Compact

/// An activity in the menu bar, like the Dynamic Island's compact presentation: one glyph on
/// the left of the notch; one value on the right (a ring, a short title) and at most one
/// button. A click expands it.
pub(super) fn compact(v: &IslandView, activity: &IslandActivity, notch: Size, palette: Palette) -> El {
    let now = super::now();
    let wing = ActivityMetrics::compact_wing(activity, now, &measure) as f32;
    let fitted = |size: f64| ActivityMetrics::compact_control_size(size, notch.height);
    let mut trailing = row().gap(ActivityMetrics::COMPACT_SPACING as f32).items_center();
    let title = || {
        text(ActivityMetrics::compact_title(activity, &measure))
            .font(TextStyle::new(ActivityMetrics::COMPACT_TITLE_FONT.size as f32, MEDIUM))
            .color(palette.primary())
            .truncate()
    };
    trailing = match ActivityMetrics::compact_trailing(activity) {
        // Not in this build: the recording's clock.
        CompactTrailing::Timer => trailing,
        CompactTrailing::Progress => trailing.child(progress_ring(activity, fitted(ActivityMetrics::PROGRESS_RING_SIZE))),
        CompactTrailing::Spinner => {
            let mut t = trailing.child(title());
            if ActivityMetrics::compact_shows_spinner(activity, &measure) {
                t = t.child(spinner(fitted(ActivityMetrics::SPINNER_SIZE)));
            }
            t
        }
        CompactTrailing::Title => trailing.child(title()),
    };
    for action in ActivityMetrics::compact_actions(activity, now, &measure) {
        trailing = trailing.child(action_button(activity, action, IslandButtonSize::Small, Some(fitted(ActivityMetrics::compact_button_size()))));
    }
    let _ = v;
    row()
        .key("compact")
        .h(notch.height as f32)
        .items_center()
        .child(
            row()
                .w(wing)
                .h_full()
                .pl(IslandLayout::WING_PADDING as f32)
                .items_center()
                .child(glyph(activity, fitted(ActivityMetrics::COMPACT_ICON_SIZE))),
        )
        .child(el().w(notch.width as f32))
        .child(row().w(wing).h_full().pr(IslandLayout::WING_PADDING as f32).items_center().justify_end().child(trailing))
        .role("group")
        .label(activity.title.clone())
}

// MARK: - Expanded

/// An activity, open: the compact presentation enlarged. The glyph keeps its place beside the
/// notch; under it, the title (or the name of the button under the pointer) and a row of
/// buttons; a progress bar when there is progress.
pub(super) fn expanded(v: &IslandView, activity: &IslandActivity, notch: Size, palette: Palette, reduce_motion: bool) -> El {
    let size = IslandLayout::body_size(IslandShapeKind::Activity { size: ActivityMetrics::expanded_size(activity, &measure) }, notch);
    let strip = style::top_strip(
        size.width,
        notch,
        IslandLayout::CONTENT_INSET,
        glyph(activity, ActivityMetrics::EXPANDED_GLYPH_SIZE),
        el(),
    );
    let detail = match activity.detail.as_ref().filter(|d| !d.is_empty()) {
        Some(detail) => text(detail.clone()).font(style::kit().ty.small).color(palette.secondary()).truncate(),
        None => el(),
    };
    let texts = col()
        .gap(2.0)
        .grow(1.0)
        .shrink()
        .child(text(activity.title.clone()).font(style::kit().ty.ui_medium).color(palette.primary()).truncate())
        .child(style::caption_line(v, palette, style::kit().ty.small_medium, detail));
    let has_buttons = !activity.actions.is_empty();
    let mut line = row()
        .key("expanded-row")
        .w_full()
        .gap(ActivityMetrics::EXPANDED_GAP as f32)
        .items_center()
        .h(if has_buttons { ActivityMetrics::expanded_button_size() } else { ActivityMetrics::EXPANDED_TEXT_HEIGHT } as f32)
        .child(texts);
    if has_buttons {
        let side = ActivityMetrics::expanded_button_size() as f32;
        let count = activity.actions.len();
        let buttons = row().gap(ActivityMetrics::EXPANDED_BUTTON_SPACING as f32).children(activity.actions.iter().enumerate().map(|(index, action)| {
            // From the clock outward: the last button first.
            let button = action_button(activity, action, IslandButtonSize::Large, None);
            el().size(side, side).child(style::reveal(button, count - 1 - index, 0.09, clicke_core::island::REVEAL_INTERVAL, reduce_motion))
        }));
        line = line.child(buttons);
    }
    let mut body = col()
        .w_full()
        .px(IslandLayout::CONTENT_INSET as f32)
        .pt(ActivityMetrics::EXPANDED_TOP as f32)
        .child(line);
    if activity.progress.is_some() || activity.is_indeterminate {
        body = body.child(progress_bar(activity, palette, size.width - 2.0 * IslandLayout::CONTENT_INSET).mt(ActivityMetrics::EXPANDED_PROGRESS_TOP as f32));
    }
    col()
        .key("expanded")
        .size(size.width as f32, size.height as f32)
        .child(strip)
        .child(body)
        .role("group")
        .label(activity.title.clone())
}

// MARK: - Pieces

/// Progress as a ring, in the activity's color.
fn progress_ring(activity: &IslandActivity, diameter: f64) -> El {
    let progress = activity.progress.unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    let tint = style::tint(activity.style);
    let d = diameter as f32;
    el().size(d, d)
        .shape_with(move |[w, h], _| {
            let center = [w / 2.0, h / 2.0];
            let radius = (w.min(h) - 2.5) / 2.0;
            let start = -std::f32::consts::FRAC_PI_2;
            let mut shape = Shape::new().stroke_path(&Path::arc(center, radius, start, start + std::f32::consts::TAU - 0.001), 2.5, LineCap::Round, style::kit().c.border_strong);
            if progress > 0.0 {
                shape = shape.stroke_path(&Path::arc(center, radius, start, start + std::f32::consts::TAU * progress), 2.5, LineCap::Round, tint);
            }
            shape
        })
        .role("progressbar")
        .label(format!("{}%", (progress * 100.0).round()))
}

/// Work without a known end: a ring that turns.
fn spinner(diameter: f64) -> El {
    let d = diameter as f32;
    el().size(d, d)
        .shape_with(|[w, h], _| {
            let radius = (w.min(h) - 2.0) / 2.0 - 1.0;
            Shape::new().stroke_path(&Path::arc([w / 2.0, h / 2.0], radius, 0.0, std::f32::consts::TAU * 0.7), 2.0, LineCap::Round, style::kit().c.text_base)
        })
        .looping(LoopSpec::rotation(1.0).essential(true))
        .role("progressbar")
        .label(tr("In progress"))
}

/// The expanded activity's bar: its progress, or a quiet track while it's indeterminate.
fn progress_bar(activity: &IslandActivity, palette: Palette, width: f64) -> El {
    let height = ActivityMetrics::EXPANDED_PROGRESS_HEIGHT as f32;
    let width = width as f32;
    let mut bar = el().w(width).h(height).radius(height / 2.0).clip_rounded(height / 2.0).fill(palette.separator());
    match activity.progress {
        Some(progress) => {
            let fraction = progress.clamp(0.0, 1.0) as f32;
            bar = bar
                .child(el().h_full().w_frac(fraction).min_w(4.0).radius(height / 2.0).fill(style::tint(activity.style)).motion(style::spring(0.25, 1.0)))
                .role("progressbar")
                .label(format!("{}%", (fraction * 100.0).round()));
        }
        None => {
            bar = bar
                .child(el().h_full().w_frac(0.3).radius(height / 2.0).fill(style::tint(activity.style).alpha(0.8)).looping(LoopSpec::slide(1.4, [-0.3 * width, 0.0], [width, 0.0]).essential(true)))
                .role("progressbar")
                .label(tr("In progress"));
        }
    }
    bar
}
