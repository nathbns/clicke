//! What a capture is called and how its floating preview is laid out (the pure parts of
//! `ScreenCapture`, `CaptureExporter`, `CaptureTemporaryStorage` and `CapturePreviewView`).

/// The day and time parts of a capture's default name, macOS style: `("2026-10-14",
/// "11.32.05")`, to fill the localized "Clické %@ at %@".
pub fn name_parts(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> (String, String) {
    (format!("{year:04}-{month:02}-{day:02}"), format!("{hour:02}.{minute:02}.{second:02}"))
}

/// The `attempt`th file name tried when saving `base` without overwriting: `base.png`, then
/// `base (2).png`, `base (3).png`…
pub fn numbered_file_name(base: &str, extension: &str, attempt: u32) -> String {
    if attempt <= 1 { format!("{base}.{extension}") } else { format!("{base} ({attempt}).{extension}") }
}

/// How many names are tried before saving gives up.
pub const MAX_FILE_NAME_ATTEMPTS: u32 = 10_000;

/// A file name that's safe to hand out (dragged out of the preview): no folders, no colons, not
/// hidden, never empty.
pub fn safe_file_name(name: &str) -> String {
    let cleaned = name.replace(['/', ':'], "-");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return "Screenshot.png".into();
    }
    if cleaned.starts_with('.') {
        return format!("Screenshot{cleaned}");
    }
    cleaned.to_string()
}

/// The floating preview's measurements, in points.
pub mod preview {
    /// The thumbnail is at most this big.
    pub const MAX_IMAGE_SIZE: [f64; 2] = [224.0, 150.0];
    /// The card is at least this big (room for its buttons).
    pub const MIN_CARD_SIZE: [f64; 2] = [184.0, 136.0];
    /// Between the card's edge and the thumbnail.
    pub const PADDING: f64 = 8.0;
    pub const CORNER_RADIUS: f64 = 18.0;
    pub const THUMBNAIL_CORNER_RADIUS: f64 = 10.0;
    /// From the edges of the screen's visible area.
    pub const MARGIN: f64 = 16.0;
    /// Between stacked previews.
    pub const SPACING: f64 = 12.0;
    /// Previews on one screen at most (the oldest go first).
    pub const MAX_PER_SCREEN: usize = 3;
    /// How long a preview stays, and at least how long once the pointer leaves it.
    pub const DISPLAY_SECONDS: f64 = 6.0;
    pub const MIN_REMAINING_SECONDS: f64 = 2.0;
    /// Pointer travel before a press on the thumbnail becomes a drag.
    pub const DRAG_THRESHOLD: f64 = 4.0;
    /// The largest side of the in-memory thumbnail, in pixels.
    pub const THUMBNAIL_MAX_PIXELS: u32 = 640;

    /// `size` scaled down to fit `bounds`, never up.
    pub fn fit(size: [f64; 2], bounds: [f64; 2]) -> [f64; 2] {
        if size[0] <= 0.0 || size[1] <= 0.0 {
            return bounds;
        }
        let scale = (bounds[0] / size[0]).min(bounds[1] / size[1]).min(1.0);
        [(size[0] * scale).round().max(1.0), (size[1] * scale).round().max(1.0)]
    }

    /// The thumbnail of a capture `point_size` big.
    pub fn thumbnail_size(point_size: [f64; 2]) -> [f64; 2] {
        fit(point_size, MAX_IMAGE_SIZE)
    }

    /// The card around a thumbnail.
    pub fn card_size(thumbnail: [f64; 2]) -> [f64; 2] {
        [(thumbnail[0] + 2.0 * PADDING).max(MIN_CARD_SIZE[0]), (thumbnail[1] + 2.0 * PADDING).max(MIN_CARD_SIZE[1])]
    }

    /// The size of a stack of cards (oldest on top), as wide as the widest.
    pub fn stack_size(cards: &[[f64; 2]]) -> [f64; 2] {
        let width = cards.iter().map(|c| c[0]).fold(0.0, f64::max);
        let height = cards.iter().map(|c| c[1]).sum::<f64>() + SPACING * cards.len().saturating_sub(1) as f64;
        [width, height]
    }

    /// Seconds left before a preview goes, once the pointer leaves it (or a drag or a save
    /// panel ends): what was left, but never less than [`MIN_REMAINING_SECONDS`].
    pub fn remaining_after_pause(remaining: f64) -> f64 {
        remaining.max(MIN_REMAINING_SECONDS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_are_named_like_the_swift_app() {
        assert_eq!(name_parts(2026, 10, 4, 9, 2, 5), ("2026-10-04".into(), "09.02.05".into()));
        assert_eq!(numbered_file_name("Clické 2026-10-04 at 09.02.05", "png", 1), "Clické 2026-10-04 at 09.02.05.png");
        assert_eq!(numbered_file_name("Shot", "png", 2), "Shot (2).png");
    }

    #[test]
    fn handed_out_files_have_safe_names() {
        assert_eq!(safe_file_name("a/b:c.png"), "a-b-c.png");
        assert_eq!(safe_file_name("  \n"), "Screenshot.png");
        assert_eq!(safe_file_name(".hidden.png"), "Screenshot.hidden.png");
        assert_eq!(safe_file_name(" Clické.png "), "Clické.png");
    }

    #[test]
    fn preview_cards_fit_their_thumbnail() {
        // A Retina laptop's whole screen, in points.
        let thumbnail = preview::thumbnail_size([1512.0, 982.0]);
        assert_eq!(thumbnail, [224.0, 145.0]);
        assert_eq!(preview::card_size(thumbnail), [240.0, 161.0]);
        // Small captures are never upscaled, and the card keeps room for its buttons.
        let small = preview::thumbnail_size([40.0, 20.0]);
        assert_eq!(small, [40.0, 20.0]);
        assert_eq!(preview::card_size(small), preview::MIN_CARD_SIZE);
        // A tall capture.
        assert_eq!(preview::thumbnail_size([300.0, 3000.0]), [15.0, 150.0]);
        assert_eq!(preview::stack_size(&[[240.0, 161.0], [184.0, 136.0]]), [240.0, 309.0]);
        assert_eq!(preview::stack_size(&[]), [0.0, 0.0]);
        assert_eq!(preview::remaining_after_pause(0.5), 2.0);
        assert_eq!(preview::remaining_after_pause(4.0), 4.0);
    }
}
