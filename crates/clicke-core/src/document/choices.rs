//! What the Studio's inspector offers (`InspectorChoices.swift`, the pure parts of
//! `BackgroundInspector.swift`, `StyleInspector.swift` and `InspectorComponents.swift`): the
//! background and frame choices, the slider units, quarter turns and the middle gradient stop.
//! Titles are English source strings (localization keys).

use crate::color::Rgba;
use crate::document::{CanvasItem, Document};
use crate::style::{BackgroundImage, BackgroundType, CanvasStyle, GradientFill, LayerStyle, Mockup, WindowAppearance, gradient_presets};

// MARK: - Background

/// The kinds of background the inspector offers. "Desktop" is an image background showing the
/// user's current wallpaper: the document stores it as `Image` + `DesktopWallpaper`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundChoice {
    Transparent,
    Color,
    Gradient,
    Image,
    Desktop,
}

impl BackgroundChoice {
    pub const ALL: [BackgroundChoice; 5] =
        [BackgroundChoice::Transparent, BackgroundChoice::Color, BackgroundChoice::Gradient, BackgroundChoice::Image, BackgroundChoice::Desktop];

    /// The choice a style shows as.
    pub fn of(config: &CanvasStyle) -> BackgroundChoice {
        match config.background_type {
            BackgroundType::Transparent => BackgroundChoice::Transparent,
            BackgroundType::Color => BackgroundChoice::Color,
            BackgroundType::Gradient => BackgroundChoice::Gradient,
            BackgroundType::Image if config.background_image == BackgroundImage::DesktopWallpaper => BackgroundChoice::Desktop,
            BackgroundType::Image => BackgroundChoice::Image,
        }
    }

    /// "None" (not "Transparent"): five segments must fit the inspector's narrowest width.
    pub fn title(self) -> &'static str {
        match self {
            BackgroundChoice::Transparent => "None",
            BackgroundChoice::Color => "Color",
            BackgroundChoice::Gradient => "Gradient",
            BackgroundChoice::Image => "Image",
            BackgroundChoice::Desktop => "Desktop",
        }
    }

    /// The image "Image" shows when the background is the desktop wallpaper: the last other
    /// image picked (`remembered`), else Clické's default background.
    pub fn image_source(current: &BackgroundImage, remembered: Option<&BackgroundImage>) -> BackgroundImage {
        if *current != BackgroundImage::DesktopWallpaper {
            return current.clone();
        }
        match remembered {
            Some(image) if *image != BackgroundImage::DesktopWallpaper => image.clone(),
            _ => BackgroundImage::default_wallpaper(),
        }
    }

    /// Makes this choice the document's background, keeping each kind's settings (the color,
    /// the gradient, the image). "Desktop" asks `pick_desktop` first; returns `false` when the
    /// background didn't change because the desktop picture can't be used.
    pub fn select(self, doc: &mut Document, remembered: Option<&BackgroundImage>, pick_desktop: impl FnOnce() -> bool) -> bool {
        match self {
            BackgroundChoice::Transparent => doc.config.background_type = BackgroundType::Transparent,
            BackgroundChoice::Color => doc.select_background_color(doc.config.background_color),
            BackgroundChoice::Gradient => doc.select_gradient(doc.config.gradient.clone()),
            BackgroundChoice::Image => doc.select_wallpaper(Self::image_source(&doc.config.background_image, remembered)),
            BackgroundChoice::Desktop => {
                if !pick_desktop() {
                    return false;
                }
                doc.select_wallpaper(BackgroundImage::DesktopWallpaper);
            }
        }
        true
    }
}

/// The name of the gradient preset `fill` is, if it's one.
pub fn gradient_name(fill: &GradientFill) -> Option<&'static str> { gradient_presets().into_iter().find(|p| p.fill == *fill).map(|p| p.name) }

/// Gives `gradient` three stops (the new middle one halfway between the ends) or two.
pub fn set_middle_color(on: bool, gradient: &mut GradientFill) {
    if on && gradient.colors.len() == 2 {
        let middle = mixed(gradient.colors[0], gradient.colors[1]);
        gradient.colors.insert(1, middle);
    } else if !on && gradient.colors.len() == 3 {
        gradient.colors.remove(1);
    }
}

/// The color halfway between `a` and `b` (each component averaged).
pub fn mixed(a: Rgba, b: Rgba) -> Rgba {
    Rgba { red: (a.red + b.red) / 2.0, green: (a.green + b.green) / 2.0, blue: (a.blue + b.blue) / 2.0, alpha: (a.alpha + b.alpha) / 2.0 }
}

// MARK: - Frame

/// The frames offered as tiles: the mockup styles, with the window in its light and dark looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameChoice {
    None,
    Glass,
    Border,
    LightWindow,
    DarkWindow,
}

impl FrameChoice {
    pub const ALL: [FrameChoice; 5] = [FrameChoice::None, FrameChoice::Glass, FrameChoice::Border, FrameChoice::LightWindow, FrameChoice::DarkWindow];

    pub fn of(style: &LayerStyle) -> FrameChoice {
        match style.mockup {
            Mockup::None => FrameChoice::None,
            Mockup::Glass => FrameChoice::Glass,
            Mockup::Border => FrameChoice::Border,
            Mockup::Window if style.window_appearance == WindowAppearance::Light => FrameChoice::LightWindow,
            Mockup::Window => FrameChoice::DarkWindow,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            FrameChoice::None => "None",
            FrameChoice::Glass => "Glass",
            FrameChoice::Border => "Border",
            FrameChoice::LightWindow => "Light Window",
            FrameChoice::DarkWindow => "Dark Window",
        }
    }

    pub fn mockup(self) -> Mockup {
        match self {
            FrameChoice::None => Mockup::None,
            FrameChoice::Glass => Mockup::Glass,
            FrameChoice::Border => Mockup::Border,
            FrameChoice::LightWindow | FrameChoice::DarkWindow => Mockup::Window,
        }
    }

    /// Gives `style` this frame (the window's title bar color included; other settings are kept).
    pub fn apply(self, style: &mut LayerStyle) {
        style.mockup = self.mockup();
        match self {
            FrameChoice::LightWindow => style.window_appearance = WindowAppearance::Light,
            FrameChoice::DarkWindow => style.window_appearance = WindowAppearance::Dark,
            FrameChoice::None | FrameChoice::Glass | FrameChoice::Border => {}
        }
    }
}

/// The most of a layer's top-left corner a frame close-up shows, in layer points.
pub const CLOSE_UP_EXTENT: [f64; 2] = [260.0, 200.0];

/// The part of a layer's image a frame close-up shows: its top-left corner, at most
/// [`CLOSE_UP_EXTENT`], in layer points.
pub fn close_up_size(image_size: [f64; 2]) -> [f64; 2] { [image_size[0].min(CLOSE_UP_EXTENT[0]), image_size[1].min(CLOSE_UP_EXTENT[1])] }

/// View points per layer point in a close-up tile `tile_width` wide: about 90 points of the
/// layer across, more for big corners.
pub fn close_up_unit(tile_width: f64, style: &LayerStyle) -> f64 { tile_width / 90f64.max((style.corner_radius + style.frame_width) * 2.6) }

// MARK: - Canvas size

/// A symbol evoking a platform (SF Symbols has no brand logos).
pub fn platform_symbol(platform: &str) -> &'static str {
    match platform {
        "X" => "text.bubble",
        "Instagram" => "camera",
        "LinkedIn" => "briefcase",
        "YouTube" => "play.rectangle",
        "Dribbble" => "basketball",
        "Pinterest" => "pin",
        _ => "aspectratio",
    }
}

/// "1200 × 675".
pub fn dimensions(width: u32, height: u32) -> String { format!("{width} × {height}") }

// MARK: - Layer transform

/// `degrees` turned by a quarter, kept in -180…180.
pub fn quarter_turn(degrees: f64, clockwise: bool) -> f64 { normalized_angle(degrees + if clockwise { 90.0 } else { -90.0 }) }

/// Keeps an angle in -180…180.
pub fn normalized_angle(degrees: f64) -> f64 {
    let mut value = degrees % 360.0;
    if value > 180.0 {
        value -= 360.0;
    }
    if value <= -180.0 {
        value += 360.0;
    }
    value
}

/// Whether a layer has its own size, rotation or tilt ("Reset Transform" is enabled).
pub fn has_transform(item: &CanvasItem) -> bool { item.scale != 100.0 || item.rotation != 0.0 || item.rotation_x != 0.0 || item.rotation_y != 0.0 }

/// Restores a layer's size, rotation and tilt.
pub fn reset_transform(item: &mut CanvasItem) {
    item.scale = 100.0;
    item.rotation = 0.0;
    item.rotation_x = 0.0;
    item.rotation_y = 0.0;
}

// MARK: - Slider values

/// How a slider shows its value (`SliderUnit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderUnit {
    None,
    /// "12 pt".
    Points,
    /// A 0–100 value: "35 %".
    Percent,
    /// A 0–1 value shown as a percentage.
    Fraction,
    /// "45°".
    Degrees,
}

impl SliderUnit {
    /// The value as the slider shows it. French puts a narrow no-break space before "%", as
    /// the system's percent format does.
    pub fn format(self, value: f64, french: bool) -> String {
        let percent = |p: f64| if french { format!("{}\u{202f}%", p as i64) } else { format!("{}%", p as i64) };
        match self {
            SliderUnit::None => format!("{}", value.round() as i64),
            SliderUnit::Points => format!("{} pt", value.round() as i64),
            SliderUnit::Percent => percent(value.round()),
            SliderUnit::Fraction => percent((value * 100.0).round()),
            SliderUnit::Degrees => format!("{}°", value.round() as i64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::LayerImage;
    use crate::image::Bitmap;
    use crate::style::{EditorLook, GradientStyle};
    use std::sync::Arc;

    fn doc() -> Document {
        let mut doc = Document::new(EditorLook::default_look(false).canvas);
        let image = Arc::new(LayerImage::new(Bitmap::new(4, 4, 1.0, vec![0; 64]).unwrap()));
        doc.add_layer(image, LayerStyle::default());
        doc
    }

    #[test]
    fn background_choices_round_trip() {
        let mut doc = doc();
        for choice in [BackgroundChoice::Transparent, BackgroundChoice::Color, BackgroundChoice::Gradient, BackgroundChoice::Image] {
            assert!(choice.select(&mut doc, None, || true));
            assert_eq!(BackgroundChoice::of(&doc.config), choice);
        }
        assert!(BackgroundChoice::Desktop.select(&mut doc, None, || true));
        assert_eq!(BackgroundChoice::of(&doc.config), BackgroundChoice::Desktop);
        // "Image" brings back the image the desktop replaced.
        let remembered = BackgroundImage::Generated("ocean".into());
        BackgroundChoice::Image.select(&mut doc, Some(&remembered), || true);
        assert_eq!(doc.config.background_image, remembered);
        // A desktop picture that can't be used changes nothing.
        BackgroundChoice::Color.select(&mut doc, None, || true);
        assert!(!BackgroundChoice::Desktop.select(&mut doc, None, || false));
        assert_eq!(BackgroundChoice::of(&doc.config), BackgroundChoice::Color);
    }

    #[test]
    fn image_choice_without_memory_uses_the_default_wallpaper() {
        let source = BackgroundChoice::image_source(&BackgroundImage::DesktopWallpaper, Some(&BackgroundImage::DesktopWallpaper));
        assert_eq!(source, BackgroundImage::default_wallpaper());
    }

    #[test]
    fn frame_choices_keep_other_settings() {
        let mut style = LayerStyle { frame_width: 21.0, ..LayerStyle::default() };
        for choice in FrameChoice::ALL {
            choice.apply(&mut style);
            assert_eq!(FrameChoice::of(&style), choice);
        }
        assert_eq!(style.frame_width, 21.0);
        assert_eq!(style.window_appearance, WindowAppearance::Dark);
    }

    #[test]
    fn middle_color_is_the_average_and_comes_off_again() {
        let mut g = GradientFill { style: GradientStyle::Linear, colors: vec![Rgba::hex("000000"), Rgba::hex("ffffff")], angle: 90.0 };
        set_middle_color(true, &mut g);
        assert_eq!(g.colors.len(), 3);
        assert!((g.colors[1].red - 0.5).abs() < 1e-9);
        set_middle_color(true, &mut g);
        assert_eq!(g.colors.len(), 3);
        set_middle_color(false, &mut g);
        assert_eq!(g.colors, vec![Rgba::hex("000000"), Rgba::hex("ffffff")]);
    }

    #[test]
    fn quarter_turns_stay_in_range() {
        assert_eq!(quarter_turn(0.0, true), 90.0);
        assert_eq!(quarter_turn(180.0, true), -90.0);
        assert_eq!(quarter_turn(-90.0, false), 180.0);
        assert_eq!(quarter_turn(-120.0, false), 150.0);
        assert_eq!(normalized_angle(540.0), 180.0);
        assert_eq!(normalized_angle(-180.0), 180.0);
    }

    #[test]
    fn transforms_reset() {
        let mut doc = doc();
        let item = &mut doc.items[0];
        assert!(!has_transform(item));
        item.rotation_y = 12.0;
        assert!(has_transform(item));
        reset_transform(item);
        assert!(!has_transform(item));
    }

    #[test]
    fn slider_units() {
        assert_eq!(SliderUnit::Points.format(29.6, false), "30 pt");
        assert_eq!(SliderUnit::Fraction.format(0.35, false), "35%");
        assert_eq!(SliderUnit::Fraction.format(0.35, true), "35\u{202f}%");
        assert_eq!(SliderUnit::Percent.format(100.0, false), "100%");
        assert_eq!(SliderUnit::Degrees.format(-45.2, false), "-45°");
        assert_eq!(SliderUnit::None.format(3.4, false), "3");
    }

    #[test]
    fn close_ups_and_canvas_labels() {
        assert_eq!(close_up_size([800.0, 120.0]), [260.0, 120.0]);
        let style = LayerStyle { corner_radius: 40.0, frame_width: 10.0, ..LayerStyle::default() };
        assert!((close_up_unit(130.0, &style) - 1.0).abs() < 1e-9);
        assert_eq!(platform_symbol("YouTube"), "play.rectangle");
        assert_eq!(platform_symbol("Standard"), "aspectratio");
        assert_eq!(dimensions(1200, 675), "1200 × 675");
        assert_eq!(gradient_name(&gradient_presets()[0].fill), Some(gradient_presets()[0].name));
    }
}
