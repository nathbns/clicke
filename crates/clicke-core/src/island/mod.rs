//! The notch island: a Dynamic-Island-style panel hanging from the MacBook's notch (or from the
//! top center of a screen without one) that receives captures, shows messages and activities,
//! keeps recent captures and takes dropped images. This module is its plain model: the state
//! machine, the geometry, the settings, the activities and their metrics, and small pieces of
//! logic. Ports of `clické/Pro/Island/*` and `Pro/Studio/IslandCenter.swift`.

pub mod activity;
pub mod geometry;
pub mod logic;
pub mod settings;
pub mod state_machine;

pub use activity::{
    ActionRole, ActivityAction, ActivityMetrics, ActivityPriority, ActivityStyle, CompactTrailing, IslandActivity, IslandCenter, Measure,
    MetricsFont,
};
pub use geometry::{IslandButtonSize, IslandGeometry, IslandLayout, IslandScreen, IslandShapeKind, Radii};
pub use logic::{ActionStyle, Caption, CaptionEntry, REVEAL_DELAY, REVEAL_INTERVAL, center_out_order};
pub use settings::{IslandDisplays, IslandOpenTrigger, IslandSettings};
pub use state_machine::{IslandConfiguration, IslandEffect, IslandEvent, IslandPhase, IslandStateMachine, IslandSwipeTracker, IslandTimer};

use crate::selection::Size;

/// What the island draws in `phase`, which sets its size. Port of `IslandModel.shapeKind`.
///
/// - `capture_thumbnail`: the capture card's thumbnail size, while there's a card.
/// - `drop_targets`: how many targets the drop panel offers.
/// - `activity`: the activity the island shows, if any (`now` runs its clock).
pub fn shape_kind(
    phase: IslandPhase,
    has_notch: bool,
    capture_thumbnail: Option<Size>,
    drop_targets: usize,
    activity: Option<&IslandActivity>,
    now: f64,
    measure: Measure,
) -> IslandShapeKind {
    let resting = if has_notch { IslandShapeKind::Notch } else { IslandShapeKind::Hidden };
    match phase {
        IslandPhase::Idle => resting,
        IslandPhase::Peek => IslandShapeKind::Peek,
        IslandPhase::Home => IslandShapeKind::Home,
        IslandPhase::Capture => capture_thumbnail.map_or(resting, |thumbnail| IslandShapeKind::Capture { thumbnail }),
        IslandPhase::Drop => IslandShapeKind::Drop { targets: drop_targets },
        IslandPhase::ActivityCompact | IslandPhase::ActivityExpanded => match activity {
            None => resting,
            Some(activity) if activity.is_banner() => IslandShapeKind::Banner { width: ActivityMetrics::banner_width(activity, measure) },
            Some(activity) if phase == IslandPhase::ActivityCompact => {
                IslandShapeKind::Compact { wing: ActivityMetrics::compact_wing(activity, now, measure) }
            }
            Some(activity) => IslandShapeKind::Activity { size: ActivityMetrics::expanded_size(activity, measure) },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::activity::approximate_width;

    #[test]
    fn each_phase_draws_its_shape() {
        let m: Measure = &approximate_width;
        let thumb = Size::new(300.0, 188.0);
        assert_eq!(shape_kind(IslandPhase::Idle, true, None, 0, None, 0.0, m), IslandShapeKind::Notch);
        assert_eq!(shape_kind(IslandPhase::Idle, false, None, 0, None, 0.0, m), IslandShapeKind::Hidden);
        assert_eq!(shape_kind(IslandPhase::Capture, true, Some(thumb), 0, None, 0.0, m), IslandShapeKind::Capture { thumbnail: thumb });
        // The card is gone (it animated away): the resting shape.
        assert_eq!(shape_kind(IslandPhase::Capture, true, None, 0, None, 0.0, m), IslandShapeKind::Notch);
        assert_eq!(shape_kind(IslandPhase::Drop, true, None, 3, None, 0.0, m), IslandShapeKind::Drop { targets: 3 });
        let flash = IslandActivity::new("flash", "Copied to Clipboard", "doc.on.clipboard.fill");
        assert!(matches!(shape_kind(IslandPhase::ActivityCompact, true, None, 0, Some(&flash), 0.0, m), IslandShapeKind::Banner { .. }));
        let posts = IslandActivity::new("posts", "Writing Posts…", "sparkles");
        assert!(matches!(shape_kind(IslandPhase::ActivityCompact, true, None, 0, Some(&posts), 0.0, m), IslandShapeKind::Compact { .. }));
        assert!(matches!(shape_kind(IslandPhase::ActivityExpanded, true, None, 0, Some(&posts), 0.0, m), IslandShapeKind::Activity { .. }));
        assert_eq!(shape_kind(IslandPhase::ActivityExpanded, false, None, 0, None, 0.0, m), IslandShapeKind::Hidden);
    }
}
