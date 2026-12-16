//! The island's small pieces of plain logic: hiding around overlapping captures, telling drags
//! of images from other presses, one vocabulary for actions, the caption line, the order glass
//! appears in, and the shelf's faded edges. Ports of `IslandCaptureHiding` and
//! `IslandDragDetector` (`IslandController.swift`), `IslandActionStyle` (`IslandActions.swift`),
//! `IslandCaption` and `IslandReveal` (`IslandStyle.swift`) and `IslandShelfEdges`
//! (`IslandHomeView.swift`).

use crate::island::geometry::IslandLayout;
use crate::selection::Point;

// MARK: - Capture Hiding

/// Counts captures in progress: the island hides during the first and shows after the last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureHiding {
    count: u32,
}

impl CaptureHiding {
    pub fn count(&self) -> u32 {
        self.count
    }

    pub fn is_hidden(&self) -> bool {
        self.count > 0
    }

    /// A capture begins. `true` when the island must hide now.
    pub fn begin(&mut self) -> bool {
        self.count += 1;
        self.count == 1
    }

    /// A capture ended. `true` when the island may show again; an end without a beginning is
    /// ignored.
    pub fn end(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }
        self.count -= 1;
        self.count == 0
    }
}

// MARK: - Drag Detection

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DragState {
    #[default]
    Idle,
    Undecided,
    Images,
    Other,
}

/// Tells, while the mouse button is down in another app, whether images are being dragged: the
/// drag pasteboard changes when a drag starts. Reading it is an IPC call, so it's read every few
/// events, and not at all once the press clearly isn't a drag (moving a window, selecting text,
/// drawing).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DragDetector {
    state: DragState,
    change_count: i64,
    origin: Point,
    events: u32,
    checks: u32,
}

impl DragDetector {
    /// Events between two reads of the pasteboard.
    pub const CHECK_INTERVAL: u32 = 3;
    /// Reads after which a press that started no drag is left alone…
    pub const MAXIMUM_CHECKS: u32 = 20;
    /// …or travel (points) after a few reads: a drag starts within the first points.
    pub const MAXIMUM_TRAVEL: f64 = 60.0;
    pub const MINIMUM_CHECKS_BEFORE_TRAVEL: u32 = 4;

    pub fn state(&self) -> DragState {
        self.state
    }

    /// The button went down at `point`; `change_count` is the drag pasteboard's now.
    pub fn mouse_down(&mut self, point: Point, change_count: i64) {
        *self = DragDetector { state: DragState::Undecided, change_count, origin: point, events: 0, checks: 0 };
    }

    /// The pointer moved with the button down. `true` while images are dragged.
    pub fn mouse_dragged(&mut self, point: Point, change_count: impl FnOnce() -> i64, has_images: impl FnOnce() -> bool) -> bool {
        if self.state != DragState::Undecided {
            return self.state == DragState::Images;
        }
        self.events += 1;
        if self.events % Self::CHECK_INTERVAL != 1 {
            return false;
        }
        self.checks += 1;
        if change_count() != self.change_count {
            self.state = if has_images() { DragState::Images } else { DragState::Other };
        } else if self.checks >= Self::MAXIMUM_CHECKS
            || (self.checks >= Self::MINIMUM_CHECKS_BEFORE_TRAVEL && point.distance(self.origin) >= Self::MAXIMUM_TRAVEL)
        {
            self.state = DragState::Other;
        }
        self.state == DragState::Images
    }

    /// The button went up. `true` if images were being dragged.
    pub fn mouse_up(&mut self) -> bool {
        let was = self.state == DragState::Images;
        self.state = DragState::Idle;
        was
    }
}

// MARK: - Action Vocabulary

/// One title and one symbol per action on every island surface (capture card, shelf, drop
/// targets, menus), always in this order: Copy · Save… · Edit · Annotate · Pin · Post, then
/// Delete or Close. `xmark` only ever closes; the Trash is `trash`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionStyle {
    Copy,
    Save,
    Edit,
    Annotate,
    Pin,
    Post,
    QuickLook,
    MoveToTrash,
    Close,
}

impl ActionStyle {
    pub const ALL: [ActionStyle; 9] = [
        ActionStyle::Copy,
        ActionStyle::Save,
        ActionStyle::Edit,
        ActionStyle::Annotate,
        ActionStyle::Pin,
        ActionStyle::Post,
        ActionStyle::QuickLook,
        ActionStyle::MoveToTrash,
        ActionStyle::Close,
    ];

    /// The English title (a key of the French translations).
    pub fn title(self) -> &'static str {
        match self {
            ActionStyle::Copy => "Copy",
            ActionStyle::Save => "Save…",
            ActionStyle::Edit => "Edit",
            ActionStyle::Annotate => "Annotate",
            ActionStyle::Pin => "Pin",
            ActionStyle::Post => "Post",
            ActionStyle::QuickLook => "Quick Look",
            ActionStyle::MoveToTrash => "Move to Trash",
            ActionStyle::Close => "Close",
        }
    }

    /// The SF Symbol.
    pub fn symbol_name(self) -> &'static str {
        match self {
            ActionStyle::Copy => "doc.on.doc",
            ActionStyle::Save => "square.and.arrow.down",
            ActionStyle::Edit => "slider.horizontal.3",
            ActionStyle::Annotate => "pencil.tip.crop.circle",
            ActionStyle::Pin => "pin",
            ActionStyle::Post => "paperplane",
            ActionStyle::QuickLook => "eye",
            ActionStyle::MoveToTrash => "trash",
            ActionStyle::Close => "xmark",
        }
    }
}

/// The tools the island offers, by id (other areas are reached through the tool registry).
pub mod tool_ids {
    pub const CAPTURE_TEXT: &str = "text.capture";
    pub const RECORD_SCREEN: &str = "recording.video";
    pub const SCROLLING_CAPTURE: &str = "capture.scrolling";
    pub const ANNOTATE: &str = "annotate.image";
    pub const PIN: &str = "pin.image";
    pub const POST: &str = "posts.captureAndPost";
    pub const HISTORY: &str = "library.history";
    /// "Open Notch": shows the home panel.
    pub const OPEN_NOTCH: &str = "island.open";
}

// MARK: - Caption

/// One line naming what's under the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptionEntry {
    pub id: String,
    pub text: String,
    pub detail: Option<String>,
}

/// The caption line: the hovered control's name, else the card's (the last shown wins).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Caption {
    entries: Vec<CaptionEntry>,
}

impl Caption {
    pub fn current(&self) -> Option<&CaptionEntry> {
        self.entries.last()
    }

    pub fn show(&mut self, id: &str, text: &str, detail: Option<&str>) {
        self.entries.retain(|e| e.id != id);
        self.entries.push(CaptionEntry { id: id.to_string(), text: text.to_string(), detail: detail.map(str::to_string) });
    }

    pub fn hide(&mut self, id: &str) {
        self.entries.retain(|e| e.id != id);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

// MARK: - Reveal

/// When the `index`th of `count` glass slots appears: the middle first, then its neighbors,
/// left first.
pub fn center_out_order(index: usize, count: usize) -> usize {
    if count <= 1 {
        return 0;
    }
    let middle = (count - 1) as f64 / 2.0;
    let mut ranked: Vec<usize> = (0..count).collect();
    ranked.sort_by(|&a, &b| {
        let (da, db) = ((a as f64 - middle).abs(), (b as f64 - middle).abs());
        da.total_cmp(&db).then(a.cmp(&b))
    });
    ranked.iter().position(|&i| i == index).unwrap_or(index)
}

/// Seconds before the first glass slot of a row appears, then between two slots.
pub const REVEAL_DELAY: f64 = 0.07;
pub const REVEAL_INTERVAL: f64 = 0.028;

// MARK: - Shelf Edges

/// Whether the shelf fades on either side (there are more cards that way).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShelfEdges {
    pub has_more_leading: bool,
    pub has_more_trailing: bool,
}

impl ShelfEdges {
    /// The shelf shows `items` from `leading` (the first when `None` or gone),
    /// `IslandLayout::SHELF_VISIBLE_CARDS` at a time.
    pub fn new<T: PartialEq>(items: &[T], leading: Option<&T>) -> ShelfEdges {
        let first = leading.and_then(|l| items.iter().position(|i| i == l)).unwrap_or(0);
        ShelfEdges { has_more_leading: first > 0, has_more_trailing: first + IslandLayout::SHELF_VISIBLE_CARDS < items.len() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_island_comes_back_with_the_last_capture() {
        let mut hiding = CaptureHiding::default();
        let hides = hiding.begin();
        let hides_again = hiding.begin();
        let shows_early = hiding.end();
        assert!(hides && !hides_again && !shows_early);
        assert!(hiding.is_hidden());
        assert!(hiding.end());
        assert!(!hiding.is_hidden());
    }

    #[test]
    fn an_end_without_a_beginning_changes_nothing() {
        let mut hiding = CaptureHiding::default();
        assert!(!hiding.end());
        assert_eq!(hiding.count(), 0);
        assert!(hiding.begin() && hiding.is_hidden());
    }

    /// Runs `moves` drags along x and counts the pasteboard reads.
    fn drag(detector: &mut DragDetector, moves: usize, step: f64, change_at: Option<usize>, has_images: bool) -> (bool, usize) {
        let reads = std::cell::Cell::new(0);
        let mut dragging = false;
        for index in 1..=moves {
            dragging = detector.mouse_dragged(
                Point::new(index as f64 * step, 0.0),
                || {
                    reads.set(reads.get() + 1);
                    change_at.map(|at| i64::from(index >= at)).unwrap_or(0)
                },
                || has_images,
            );
        }
        (dragging, reads.get())
    }

    #[test]
    fn images_dragged_from_another_app_are_noticed() {
        let mut detector = DragDetector::default();
        detector.mouse_down(Point::default(), 0);
        let (dragging, _) = drag(&mut detector, 10, 1.0, Some(4), true);
        assert!(dragging);
        assert_eq!(detector.state(), DragState::Images);
        assert!(detector.mouse_up());
        assert_eq!(detector.state(), DragState::Idle);
    }

    #[test]
    fn other_drags_are_left_alone() {
        let mut detector = DragDetector::default();
        detector.mouse_down(Point::default(), 0);
        let (dragging, _) = drag(&mut detector, 10, 1.0, Some(4), false);
        assert!(!dragging);
        assert_eq!(detector.state(), DragState::Other);
        assert!(!detector.mouse_up());
    }

    #[test]
    fn a_long_press_that_is_no_drag_stops_reading_the_pasteboard() {
        let mut detector = DragDetector::default();
        detector.mouse_down(Point::default(), 0);
        let (_, reads) = drag(&mut detector, 500, 0.01, None, true);
        assert_eq!(detector.state(), DragState::Other);
        assert_eq!(reads, DragDetector::MAXIMUM_CHECKS as usize);
    }

    #[test]
    fn moving_far_without_a_drag_decides_early() {
        let mut detector = DragDetector::default();
        detector.mouse_down(Point::default(), 0);
        let (_, reads) = drag(&mut detector, 60, 20.0, None, true);
        assert_eq!(detector.state(), DragState::Other);
        assert_eq!(reads, DragDetector::MINIMUM_CHECKS_BEFORE_TRAVEL as usize);
    }

    #[test]
    fn a_drag_that_starts_late_in_a_fast_move_is_still_seen() {
        let mut detector = DragDetector::default();
        detector.mouse_down(Point::default(), 0);
        let (dragging, _) = drag(&mut detector, 9, 30.0, Some(7), true);
        assert!(dragging);
    }

    #[test]
    fn actions_keep_one_order() {
        let order = [ActionStyle::Copy, ActionStyle::Save, ActionStyle::Edit, ActionStyle::Annotate, ActionStyle::Pin, ActionStyle::Post];
        let mut sorted = order;
        sorted.sort();
        assert_eq!(order, sorted);
        assert_eq!(ActionStyle::ALL.iter().max(), Some(&ActionStyle::Close));
    }

    #[test]
    fn only_close_uses_the_cross_and_edit_is_not_ai() {
        for style in ActionStyle::ALL.into_iter().filter(|s| *s != ActionStyle::Close) {
            assert_ne!(style.symbol_name(), "xmark");
        }
        assert_eq!(ActionStyle::Close.symbol_name(), "xmark");
        assert_eq!(ActionStyle::MoveToTrash.symbol_name(), "trash");
        assert!(!ActionStyle::Edit.symbol_name().contains("sparkles"));
        assert!(ActionStyle::Save.title().ends_with('…'));
        let symbols: std::collections::HashSet<_> = ActionStyle::ALL.iter().map(|s| s.symbol_name()).collect();
        assert_eq!(symbols.len(), ActionStyle::ALL.len());
    }

    #[test]
    fn the_caption_names_the_last_control_hovered() {
        let mut caption = Caption::default();
        assert!(caption.current().is_none());
        caption.show("card", "Screenshot, 9:41", Some("1600 × 1000"));
        caption.show("edit", "Edit", None);
        assert_eq!(caption.current().unwrap().text, "Edit");
        caption.hide("edit");
        let current = caption.current().unwrap();
        assert_eq!((current.text.as_str(), current.detail.as_deref()), ("Screenshot, 9:41", Some("1600 × 1000")));
        caption.show("card", "Screenshot, 9:41", None);
        caption.hide("card");
        assert!(caption.current().is_none());
    }

    #[test]
    fn glass_spills_from_the_middle_outward() {
        assert_eq!((0..7).map(|i| center_out_order(i, 7)).collect::<Vec<_>>(), vec![5, 3, 1, 0, 2, 4, 6]);
        assert_eq!((0..6).map(|i| center_out_order(i, 6)).collect::<Vec<_>>(), vec![4, 2, 0, 1, 3, 5]);
        assert_eq!(center_out_order(0, 1), 0);
        for count in 1..=9 {
            let mut order: Vec<usize> = (0..count).map(|i| center_out_order(i, count)).collect();
            order.sort();
            assert_eq!(order, (0..count).collect::<Vec<_>>());
        }
    }

    #[test]
    fn the_shelf_fades_where_there_are_more_cards() {
        let ids: Vec<u32> = (0..6).collect();
        let start = ShelfEdges::new(&ids, None);
        assert!(!start.has_more_leading && start.has_more_trailing);
        let middle = ShelfEdges::new(&ids, Some(&ids[1]));
        assert!(middle.has_more_leading && middle.has_more_trailing);
        let visible = IslandLayout::SHELF_VISIBLE_CARDS;
        let end = ShelfEdges::new(&ids, Some(&ids[ids.len() - visible]));
        assert!(end.has_more_leading && !end.has_more_trailing);
        let few = ShelfEdges::new(&ids[..visible], None);
        assert!(!few.has_more_leading && !few.has_more_trailing);
        assert_eq!(ShelfEdges::new(&ids, Some(&99)), start);
    }
}
