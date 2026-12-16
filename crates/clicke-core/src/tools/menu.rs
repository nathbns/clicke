//! Where tools show in the status menu (ToolMenuBuilder's layout, without AppKit):
//! - **top level**: the pinned tools that start with a capture, capture tools first (they sit
//!   under the captures), then privacy tools (they guard what the user shares), then the rest in
//!   menu order;
//! - **More Tools ▸**: the other tools that start with a capture, by category, then **On
//!   Clipboard Image ▸** and **On Last Screenshot ▸**, which run any shown tool on that image.

use super::{ToolCaptureMode, ToolCategory, ToolDescriptor, ToolSurfaces};
use crate::tool_settings::{MenuPlacement, ToolSettings};

/// SF Symbol of the Tools buttons and menus (`sparkles` is reserved for AI-generated content).
pub const TOOLS_SYMBOL: &str = "wand.and.rays";

/// Tools of one category; `header` is set when the list has more than one category.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<'a> {
    pub header: Option<ToolCategory>,
    pub tools: Vec<&'a ToolDescriptor>,
}

/// The status menu's tools section.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusMenu<'a> {
    pub top_level: Vec<&'a ToolDescriptor>,
    /// Tools under More Tools that start with a capture.
    pub more_tools: Vec<Group<'a>>,
    /// Tools offered in On Clipboard Image and On Last Screenshot (every shown tool that takes an
    /// image).
    pub image_tools: Vec<Group<'a>>,
}

/// Where `descriptor` shows, by the user's settings and its defaults.
pub fn placement(settings: &ToolSettings, descriptor: &ToolDescriptor) -> MenuPlacement {
    settings.menu_placement(descriptor.id, descriptor.pinned_by_default, descriptor.starts_with_capture())
}

/// The places offered for a tool in Settings: only tools that start with a capture can be at the
/// top level.
pub fn placement_options(descriptor: &ToolDescriptor) -> &'static [MenuPlacement] {
    if descriptor.capture_mode == ToolCaptureMode::None {
        &[MenuPlacement::MoreTools, MenuPlacement::Hidden]
    } else {
        &[MenuPlacement::TopLevel, MenuPlacement::MoreTools, MenuPlacement::Hidden]
    }
}

/// The ids of the tools pinned by default, for `ToolSettings::set_menu_placement`.
pub fn default_pins(descriptors: &[ToolDescriptor]) -> Vec<&'static str> {
    descriptors.iter().filter(|d| d.pinned_by_default).map(|d| d.id).collect()
}

/// The status menu's tools section (`descriptors` in menu order), `None` when no tool shows.
pub fn status_menu<'a>(descriptors: &'a [ToolDescriptor], settings: &ToolSettings) -> Option<StatusMenu<'a>> {
    let shown: Vec<&ToolDescriptor> =
        descriptors.iter().filter(|d| d.surfaces.contains(ToolSurfaces::MENU_BAR) && placement(settings, d) != MenuPlacement::Hidden).collect();
    if shown.is_empty() {
        return None;
    }
    let pinned: Vec<&ToolDescriptor> = shown.iter().copied().filter(|d| placement(settings, d) == MenuPlacement::TopLevel).collect();
    let leading = [ToolCategory::Capture, ToolCategory::Privacy];
    let mut top_level: Vec<&ToolDescriptor> = leading.iter().flat_map(|c| pinned.iter().copied().filter(move |d| d.category == *c)).collect();
    top_level.extend(pinned.iter().copied().filter(|d| !leading.contains(&d.category)));
    let more: Vec<&ToolDescriptor> =
        shown.iter().copied().filter(|d| placement(settings, d) != MenuPlacement::TopLevel && d.capture_mode != ToolCaptureMode::None).collect();
    // Standalone tools take no image.
    let images: Vec<&ToolDescriptor> = shown.iter().copied().filter(|d| d.capture_mode != ToolCaptureMode::Standalone).collect();
    Some(StatusMenu { top_level, more_tools: grouped(&more), image_tools: grouped(&images) })
}

/// `tools` grouped by category in category order, with headers when there's more than one.
pub fn grouped<'a>(tools: &[&'a ToolDescriptor]) -> Vec<Group<'a>> {
    let categories: Vec<ToolCategory> = ToolCategory::ALL.into_iter().filter(|c| tools.iter().any(|d| d.category == *c)).collect();
    let headers = categories.len() > 1;
    categories
        .into_iter()
        .map(|c| Group { header: headers.then_some(c), tools: tools.iter().copied().filter(|d| d.category == c).collect() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(id: &'static str, category: ToolCategory, sort_order: i32) -> ToolDescriptor {
        ToolDescriptor { sort_order, ..ToolDescriptor::new(id, id, "Summary", "star", category) }
    }

    fn pinned(d: ToolDescriptor) -> ToolDescriptor { ToolDescriptor { pinned_by_default: true, ..d } }

    fn ids(tools: &[&ToolDescriptor]) -> Vec<&'static str> { tools.iter().map(|d| d.id).collect() }

    fn group_ids(groups: &[Group]) -> Vec<&'static str> { groups.iter().flat_map(|g| g.tools.iter().map(|d| d.id)).collect() }

    #[test]
    fn no_tools_no_section() {
        assert_eq!(status_menu(&[], &ToolSettings::default()), None);
    }

    #[test]
    fn pinned_tools_come_first_then_more_tools() {
        let tools = [pinned(tool("pinned", ToolCategory::Text, 0)), tool("other", ToolCategory::Privacy, 1)];
        let menu = status_menu(&tools, &ToolSettings::default()).unwrap();
        assert_eq!(ids(&menu.top_level), ["pinned"]);
        assert_eq!(group_ids(&menu.more_tools), ["other"]);
        assert_eq!(group_ids(&menu.image_tools), ["pinned", "other"]);
    }

    #[test]
    fn privacy_tools_lead_the_top_level() {
        let tools = [
            pinned(tool("text.first", ToolCategory::Text, 0)),
            pinned(tool("text.second", ToolCategory::Text, 1)),
            pinned(tool("privacy", ToolCategory::Privacy, 0)),
            pinned(tool("image", ToolCategory::Image, 0)),
        ];
        let menu = status_menu(&tools, &ToolSettings::default()).unwrap();
        assert_eq!(ids(&menu.top_level), ["privacy", "text.first", "text.second", "image"]);
    }

    #[test]
    fn more_tools_lists_the_other_capture_tools_by_category() {
        let tools = [
            pinned(tool("pinned", ToolCategory::Text, 0)),
            tool("text", ToolCategory::Text, 1),
            ToolDescriptor { surfaces: ToolSurfaces::PREVIEW.union(ToolSurfaces::EDITOR), ..tool("noMenuBar", ToolCategory::Text, 2) },
            tool("image", ToolCategory::Image, 0),
            ToolDescriptor { capture_mode: ToolCaptureMode::None, ..tool("existingImageOnly", ToolCategory::Image, 1) },
        ];
        let menu = status_menu(&tools, &ToolSettings::default()).unwrap();
        // Headers because there are two categories; no pinned tool, no tool that can't capture,
        // no tool without the menu bar surface.
        let headers: Vec<Option<ToolCategory>> = menu.more_tools.iter().map(|g| g.header).collect();
        assert_eq!(headers, [Some(ToolCategory::Text), Some(ToolCategory::Image)]);
        assert_eq!(group_ids(&menu.more_tools), ["text", "image"]);
        // The image submenus offer every shown tool, including the ones that can't capture.
        assert_eq!(group_ids(&menu.image_tools), ["pinned", "text", "image", "existingImageOnly"]);
    }

    #[test]
    fn tools_that_cant_capture_are_never_at_the_top_level() {
        let tools = [pinned(ToolDescriptor { capture_mode: ToolCaptureMode::None, ..tool("imageOnly", ToolCategory::Text, 0) })];
        let menu = status_menu(&tools, &ToolSettings::default()).unwrap();
        assert!(menu.top_level.is_empty());
        assert!(menu.more_tools.is_empty());
        assert_eq!(placement_options(&tools[0]), [MenuPlacement::MoreTools, MenuPlacement::Hidden]);
    }

    #[test]
    fn the_users_placement_wins() {
        let tools = [pinned(tool("pinnedByDefault", ToolCategory::Text, 0)), tool("moved", ToolCategory::Text, 1), tool("hidden", ToolCategory::Text, 2)];
        let pins = default_pins(&tools);
        let mut settings = ToolSettings::default();
        settings.set_menu_placement(MenuPlacement::TopLevel, "moved", &pins);
        settings.set_menu_placement(MenuPlacement::MoreTools, "pinnedByDefault", &pins);
        settings.set_menu_placement(MenuPlacement::Hidden, "hidden", &pins);
        let menu = status_menu(&tools, &settings).unwrap();
        assert_eq!(ids(&menu.top_level), ["moved"]);
        assert_eq!(group_ids(&menu.more_tools), ["pinnedByDefault"]);
        assert_eq!(group_ids(&menu.image_tools), ["pinnedByDefault", "moved"]);
    }

    #[test]
    fn every_tool_hidden_means_no_section() {
        let mut settings = ToolSettings::default();
        settings.hidden_from_menu_bar.insert("a".into());
        assert_eq!(status_menu(&[tool("a", ToolCategory::Text, 0)], &settings), None);
    }

    #[test]
    fn standalone_tools_take_no_image() {
        let tools = [ToolDescriptor { capture_mode: ToolCaptureMode::Standalone, ..tool("record", ToolCategory::Capture, 0) }, tool("text", ToolCategory::Text, 0)];
        let menu = status_menu(&tools, &ToolSettings::default()).unwrap();
        assert_eq!(group_ids(&menu.more_tools), ["record", "text"]);
        assert_eq!(group_ids(&menu.image_tools), ["text"]);
    }
}
