//! The island (ports `IslandRootView` and `NotchShape`): a black shape hanging from the top of
//! the screen that morphs between the notch, activities, the home panel, a capture card and
//! drop targets, with its content inside. Bouncier when opening, tighter when closing.

use clicke_core::island::geometry::{PathStep, notch_path};
use clicke_core::island::{IslandLayout, IslandPhase, IslandShapeKind, Radii};
use clicke_core::selection::{Rect, Size};
use rune::{Anim, Color, Curve, Cx, Easing, El, LineCap, Path, Shape, Spring, Tx, WheelEvent, el, row};

use super::activity_view;
use super::card;
use super::home;
use super::overlay::IslandView;
use super::style::{self, Palette};

pub(super) fn view(v: &IslandView, cx: &mut Cx<IslandView>) -> El {
    let reduce_motion = cx.is_reduced_motion();
    let palette = Palette { increased_contrast: cx.system_increased_contrast() };
    let notch = v.geometry.notch_size();
    let canvas = IslandLayout::canvas_size(notch);
    let mut root = el().key("island-canvas").w_full().h_full();
    if v.backdrop {
        root = root.child(super::scenes::backdrop(v, cx.system_dark()));
    }

    let kind = v.shape_kind();
    let body = IslandLayout::body_size(kind, notch);
    let radii = IslandLayout::fitted_radii(IslandLayout::radii(kind), body);
    let shape_size = Size::new(body.width + 2.0 * radii.top, body.height);
    let motion = animation(kind, reduce_motion);
    let casts_shadow = kind.casts_shadow();
    let (from, to) = (v.shape_from, v.shape_to);
    let contrast = palette.increased_contrast;

    let mut shape = el()
        .key("island-shape")
        .absolute(((canvas.width - shape_size.width) / 2.0) as f32, 0.0)
        .size(shape_size.width as f32, shape_size.height as f32)
        .frame_motion(motion)
        .shape_with(move |[width, height], _| outline(from, to, width, height, contrast && casts_shadow))
        .a11y_hidden();
    if casts_shadow {
        shape = shape.drop_shadow(0.0, 8.0, 36.0, Color::BLACK.alpha(0.5));
    }

    let content = content(v, palette, reduce_motion);
    let body_el = row()
        .key("island-body")
        .absolute(((canvas.width - body.width) / 2.0) as f32, 0.0)
        .size(body.width as f32, body.height as f32)
        .frame_motion(motion)
        .clip_corners([0.0, 0.0, radii.bottom as f32, radii.bottom as f32])
        .justify_center()
        .items_start()
        .hit()
        .on_press(|v: &mut IslandView, tx: &mut Tx| v.clicked(tx))
        .on_wheel(|v: &mut IslandView, event: WheelEvent, tx: &mut Tx| v.wheel(&event, tx))
        .children(content);

    // At rest the canvas draws nothing (as an invisible window), but keeps its shape so the
    // first opening grows out of the notch.
    let island = el()
        .key("island")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .opacity(if v.canvas_shown || v.backdrop { 1.0 } else { 0.0 })
        .opacity_motion(Anim::INSTANT)
        .child(shape)
        .child(body_el);
    root.child(island)
}

/// Bouncier when opening, tighter when closing (open ≈ (0.42, 0.8), close ≈ (0.45, 1.0)).
/// Reduce Motion: a short ease.
fn animation(kind: IslandShapeKind, reduce_motion: bool) -> Anim {
    if reduce_motion {
        return Curve::tween(0.2, Easing::EASE_IN_OUT).into();
    }
    let spring: Spring = match kind {
        IslandShapeKind::Hidden | IslandShapeKind::Notch => style::spring(0.45, 1.0),
        IslandShapeKind::Peek => style::spring(0.38, 0.8),
        IslandShapeKind::Compact { .. } | IslandShapeKind::Banner { .. } => style::spring(0.4, 0.82),
        IslandShapeKind::Activity { .. } | IslandShapeKind::Home | IslandShapeKind::Capture { .. } | IslandShapeKind::Drop { .. } => {
            style::spring(0.42, 0.8)
        }
    };
    spring.into()
}

/// The content of the current phase. Each enters blurred and smaller from the top, and leaves
/// quickly, while the shape morphs around it.
fn content(v: &IslandView, palette: Palette, reduce_motion: bool) -> Option<El> {
    let notch = v.geometry.notch_size();
    match v.phase() {
        IslandPhase::Idle | IslandPhase::Peek => None,
        IslandPhase::Home => Some(style::content_in(home::view(v, palette, reduce_motion).key("content-home"), reduce_motion)),
        IslandPhase::Capture => {
            let card = v.card.as_ref()?;
            let view = card::capture_view(v, card, palette, reduce_motion).key(format!("content-card-{}", card.id));
            Some(style::content_in(view, reduce_motion))
        }
        IslandPhase::Drop => Some(style::content_in(card::drop_view(v, palette, reduce_motion).key("content-drop"), reduce_motion)),
        IslandPhase::ActivityCompact | IslandPhase::ActivityExpanded => {
            let activity = v.activity.as_ref()?;
            if activity.is_banner() {
                let view = activity_view::banner(activity, notch).key(format!("content-banner-{}", activity.id));
                Some(style::content_in(view, reduce_motion))
            } else if v.phase() == IslandPhase::ActivityCompact {
                let view = activity_view::compact(v, activity, notch, palette).key(format!("content-compact-{}", activity.id));
                Some(style::compact_in(view, reduce_motion))
            } else {
                let view = activity_view::expanded(v, activity, notch, palette, reduce_motion).key(format!("content-expanded-{}", activity.id));
                Some(style::content_in(view, reduce_motion))
            }
        }
    }
}

// MARK: - Shape

/// The outline at its laid-out size `width` × `height` mid-animation: the corners move from
/// the previous shape's to the new one's as the frame does (`NotchShape`'s animatable radii).
fn outline(from: (Size, Radii), to: (Size, Radii), width: f32, height: f32, stroke: bool) -> Shape {
    let (width, height) = (f64::from(width), f64::from(height));
    let radii = morph_radii(from, to, width, height);
    let path = rune_path(&notch_path(Rect::new(0.0, 0.0, width, height), radii.top, radii.bottom));
    let mut shape = Shape::new().fill_path(&path, Color::BLACK);
    if height > 0.0 {
        // The seam where the shape meets the top of the screen.
        let body = (width - 2.0 * radii.top).max(0.0);
        shape = shape.rect([radii.top as f32, 0.0, body as f32, 1.0], Color::BLACK);
    }
    if stroke {
        shape = shape.stroke_path(&path, 1.0, LineCap::Round, Color::WHITE.alpha(0.4));
    }
    shape
}

/// The corners for a frame of `width` × `height` between the shapes `from` and `to`.
pub(super) fn morph_radii(from: (Size, Radii), to: (Size, Radii), width: f64, height: f64) -> Radii {
    let (from_size, to_size) = (from.0, to.0);
    let dw = to_size.width - from_size.width;
    let dh = to_size.height - from_size.height;
    let progress = if dh.abs() >= dw.abs() && dh.abs() > 0.5 {
        (height - from_size.height) / dh
    } else if dw.abs() > 0.5 {
        (width - from_size.width) / dw
    } else {
        1.0
    };
    // Springs overshoot a little.
    let t = progress.clamp(-0.25, 1.25);
    let lerp = |a: f64, b: f64| (a + (b - a) * t).max(0.0);
    IslandLayout::fitted_radii(Radii { top: lerp(from.1.top, to.1.top), bottom: lerp(from.1.bottom, to.1.bottom) }, Size::new((width - 2.0 * lerp(from.1.top, to.1.top)).max(0.0), height))
}

fn rune_path(steps: &[PathStep]) -> Path {
    let point = |p: clicke_core::selection::Point| [p.x as f32, p.y as f32];
    steps.iter().fold(Path::new(), |path, step| match *step {
        PathStep::MoveTo(p) => path.move_to(point(p)),
        PathStep::LineTo(p) => path.line_to(point(p)),
        PathStep::QuadTo { control, to } => path.quad_to(point(control), point(to)),
        PathStep::Close => path.close(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_follow_the_frame() {
        let closed = (Size::new(197.0, 32.0), IslandLayout::CLOSED_RADII);
        let open = (Size::new(461.0, 186.0), IslandLayout::OPEN_RADII);
        assert_eq!(morph_radii(closed, open, 197.0, 32.0), IslandLayout::fitted_radii(IslandLayout::CLOSED_RADII, Size::new(185.0, 32.0)));
        assert_eq!(morph_radii(closed, open, 461.0, 186.0), IslandLayout::OPEN_RADII);
        let halfway = morph_radii(closed, open, 329.0, 109.0);
        assert!(halfway.top > 6.0 && halfway.top < 19.0);
        // Closing: from open back to the notch.
        assert_eq!(morph_radii(open, closed, 197.0, 32.0).top, 6.0);
    }
}
