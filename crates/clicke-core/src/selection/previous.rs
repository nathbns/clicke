//! The last confirmed selection, kept across launches for Capture Previous Area (port of
//! `PreviousAreaStore`): JSON `{"x","y","width","height","displayID"}` under
//! `Pro.Capture.PreviousArea`, like the Swift app.

use serde_json::{Value, json};

use super::geometry::Rect;
use super::model::AreaSelection;

pub const STORAGE_KEY: &str = "Pro.Capture.PreviousArea";

/// The stored selection, if it decodes and isn't empty. Only the geometry is kept: a window or
/// a whole display picked last time comes back as an area.
pub fn decode(bytes: &[u8]) -> Option<AreaSelection> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let number = |key: &str| value.get(key).and_then(Value::as_f64);
    let rect = Rect::new(number("x")?, number("y")?, number("width")?, number("height")?);
    let display_id = u32::try_from(value.get("displayID")?.as_u64()?).ok()?;
    (rect.width > 0.0 && rect.height > 0.0).then_some(AreaSelection { rect, display_id, window_id: None, is_full_screen: false })
}

pub fn encode(selection: &AreaSelection) -> Vec<u8> {
    let r = selection.rect;
    json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height, "displayID": selection.display_id })
        .to_string()
        .into_bytes()
}
