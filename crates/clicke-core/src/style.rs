//! The look of a capture in the editor: the canvas (background, effects, size, padding) and each
//! layer (frame, corners, shadow). Coded like the Swift `ScreenshotStyleConfig` / `LayerStyle`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::color::Rgba;
use crate::decode::field;

/// The kind of background behind the screenshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackgroundType {
    Transparent,
    Color,
    Gradient,
    Image,
}

impl BackgroundType {
    pub const ALL: [BackgroundType; 4] = [BackgroundType::Transparent, BackgroundType::Color, BackgroundType::Gradient, BackgroundType::Image];

    pub fn title(self) -> &'static str {
        match self {
            BackgroundType::Transparent => "Transparent",
            BackgroundType::Color => "Color",
            BackgroundType::Gradient => "Gradient",
            BackgroundType::Image => "Image",
        }
    }
}

/// One-click solid colors.
pub fn color_swatches() -> [Rgba; 12] {
    ["ffffff", "f2f2f7", "8e8e93", "1c1c1e", "000000", "667eea", "0a84ff", "11998e", "34c759", "ffcc00", "ff9500", "f953c6"]
        .map(Rgba::hex)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GradientStyle {
    Linear,
    Radial,
    Angular,
}

/// A two- or three-stop gradient, stops evenly spaced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradientFill {
    pub style: GradientStyle,
    pub colors: Vec<Rgba>,
    /// Linear direction in degrees (0 = bottom to top, 90 = left to right).
    pub angle: f64,
}

impl Default for GradientFill {
    fn default() -> GradientFill {
        GradientFill { style: GradientStyle::Linear, colors: ["667eea", "764ba2", "f953c6"].map(Rgba::hex).to_vec(), angle: 135.0 }
    }
}

impl GradientFill {
    /// Start and end points of a linear gradient in unit space (y down), as SwiftUI's `UnitPoint`s.
    pub fn linear_points(&self) -> ([f64; 2], [f64; 2]) {
        let r = (self.angle - 90.0).to_radians();
        let (c, s) = (r.cos() * 0.5, r.sin() * 0.5);
        ([0.5 - c, 0.5 - s], [0.5 + c, 0.5 + s])
    }
}

/// A named gradient tile.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientPreset {
    pub name: &'static str,
    pub fill: GradientFill,
}

pub fn gradient_presets() -> Vec<GradientPreset> {
    let p = |name: &'static str, hexes: &[&str]| GradientPreset {
        name,
        fill: GradientFill { style: GradientStyle::Linear, colors: hexes.iter().map(|h| Rgba::hex(h)).collect(), angle: 135.0 },
    };
    vec![
        p("Cinder", &["120806", "6b1f14"]),
        p("Trench", &["050a14", "233a52"]),
        p("Black Pine", &["070f0b", "2f5a45"]),
        p("Obsidian Sand", &["0e0c0b", "6a5a4a"]),
        p("Midnight Surge", &["020409", "0b1f2a", "1f4e5f"]),
        p("Graphite", &["232526", "414345"]),
        p("Dusk", &["667eea", "764ba2", "f953c6"]),
        p("Sunset", &["ff7e5f", "feb47b"]),
        p("Ocean", &["2193b0", "6dd5ed"]),
        p("Aurora", &["11998e", "38ef7d"]),
        p("Peach", &["ffecd2", "fcb69f"]),
        p("Lavender", &["e0c3fc", "8ec5fc"]),
    ]
}

/// Where a background image comes from. Coded like Swift's synthesized enum coding:
/// `{"generated":{"_0":"twilight"}}`, `{"desktopWallpaper":{}}`, `{"file":{"_0":"file:///…"}}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum BackgroundImage {
    /// A background drawn by Clické (`GeneratedWallpaper` preset id).
    Generated(String),
    /// The current desktop picture, read where it is.
    DesktopWallpaper,
    /// A file URL string ("file:///…").
    File(String),
}

impl BackgroundImage {
    pub const DEFAULT_GENERATED_ID: &'static str = "twilight";

    pub fn default_wallpaper() -> BackgroundImage { BackgroundImage::Generated(Self::DEFAULT_GENERATED_ID.into()) }

    /// A file background from a path.
    pub fn file_path(path: &str) -> BackgroundImage { BackgroundImage::File(path_to_file_url(path)) }

    /// The path of a file background.
    pub fn path(&self) -> Option<String> {
        match self {
            BackgroundImage::File(url) => Some(file_url_to_path(url)),
            _ => None,
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            BackgroundImage::Generated(id) => json!({ "generated": { "_0": id } }),
            BackgroundImage::DesktopWallpaper => json!({ "desktopWallpaper": {} }),
            BackgroundImage::File(url) => json!({ "file": { "_0": url } }),
        }
    }

    /// Decodes a stored source. Clické 2.0's bundled wallpapers (`bundled`) come back as the
    /// default generated background (the wallpaper module may map them more closely).
    pub fn from_json(v: &Value) -> Option<BackgroundImage> {
        let o = v.as_object()?;
        let inner = |k: &str| o.get(k).and_then(|x| x.get("_0")).and_then(Value::as_str).map(str::to_string);
        if o.contains_key("generated") {
            return inner("generated").map(BackgroundImage::Generated);
        }
        if o.contains_key("file") {
            return inner("file").map(BackgroundImage::File);
        }
        if o.contains_key("desktopWallpaper") {
            return Some(BackgroundImage::DesktopWallpaper);
        }
        if o.contains_key("bundled") {
            return Some(BackgroundImage::default_wallpaper());
        }
        None
    }
}

impl Serialize for BackgroundImage {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.to_json().serialize(s) }
}

impl<'de> Deserialize<'de> for BackgroundImage {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        BackgroundImage::from_json(&v).ok_or_else(|| serde::de::Error::custom("unknown background image source"))
    }
}

/// "file:///a%20b" for "/a b" (percent-encodes what a URL can't hold).
pub fn path_to_file_url(path: &str) -> String {
    let mut out = String::from("file://");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// "/a b" for "file:///a%20b".
pub fn file_url_to_path(url: &str) -> String {
    let rest = url.strip_prefix("file://").unwrap_or(url);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(v) = rest.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Effects on the background only (never on the screenshots).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundEffects {
    /// Gaussian blur radius, canvas points.
    pub blur: f64,
    /// Film grain, 0–100.
    pub grain: f64,
    /// Percent, 100 = unchanged.
    pub saturation: f64,
    /// Percent, 100 = unchanged.
    pub brightness: f64,
}

impl Default for BackgroundEffects {
    fn default() -> Self { BackgroundEffects { blur: 0.0, grain: 0.0, saturation: 100.0, brightness: 100.0 } }
}

impl BackgroundEffects {
    pub fn is_default(&self) -> bool { *self == BackgroundEffects::default() }
}

/// A fixed canvas size (social networks). Exports are exactly `width × height` pixels.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CanvasPreset {
    /// Stable id used in saved styles ("Twitter.Post" stays for X).
    pub id: String,
    pub platform: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub ratio: &'static str,
}

impl CanvasPreset {
    pub fn aspect_ratio(&self) -> f64 { self.width as f64 / self.height as f64 }

    pub fn all() -> Vec<CanvasPreset> {
        let p = |id: Option<&str>, platform: &'static str, name: &'static str, width: u32, height: u32, ratio: &'static str| CanvasPreset {
            id: id.map_or_else(|| format!("{platform}.{name}"), str::to_string),
            platform,
            name,
            width,
            height,
            ratio,
        };
        vec![
            p(Some("Twitter.Post"), "X", "Post", 1200, 675, "16:9"),
            p(Some("Twitter.Header"), "X", "Header", 1500, 500, "3:1"),
            p(None, "Instagram", "Square", 1080, 1080, "1:1"),
            p(None, "Instagram", "Portrait", 1080, 1350, "4:5"),
            p(None, "Instagram", "Story", 1080, 1920, "9:16"),
            p(None, "LinkedIn", "Post", 1200, 627, "1.91:1"),
            p(None, "LinkedIn", "Cover", 1584, 396, "4:1"),
            p(None, "YouTube", "Thumbnail", 1280, 720, "16:9"),
            p(None, "YouTube", "Banner", 2560, 1440, "16:9"),
            p(None, "Dribbble", "Shot", 1600, 1200, "4:3"),
            p(None, "Dribbble", "Tall", 1600, 2400, "2:3"),
            p(None, "Pinterest", "Pin", 1000, 1500, "2:3"),
            p(None, "Pinterest", "Long", 1000, 2100, "10:21"),
            p(None, "Standard", "16:9", 1920, 1080, "16:9"),
            p(None, "Standard", "4:3", 1920, 1440, "4:3"),
            p(None, "Standard", "3:2", 1920, 1280, "3:2"),
            p(None, "Standard", "1:1", 1080, 1080, "1:1"),
        ]
    }

    pub fn with_id(id: Option<&str>) -> Option<CanvasPreset> {
        let id = id?;
        CanvasPreset::all().into_iter().find(|p| p.id == id)
    }
}

/// Canvas-level style: background, effects, size, padding.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasStyle {
    pub background_type: BackgroundType,
    pub background_color: Rgba,
    pub gradient: GradientFill,
    pub background_image: BackgroundImage,
    pub effects: BackgroundEffects,
    /// `None` = "Auto": the canvas wraps the screenshot and exports at its native resolution.
    pub canvas_preset_id: Option<String>,
    /// Space around the screenshot, canvas points.
    pub padding: f64,
}

impl Default for CanvasStyle {
    fn default() -> CanvasStyle {
        CanvasStyle {
            background_type: BackgroundType::Image,
            background_color: Rgba::WHITE,
            gradient: gradient_presets()[0].fill.clone(),
            background_image: BackgroundImage::default_wallpaper(),
            effects: BackgroundEffects::default(),
            canvas_preset_id: None,
            padding: 80.0,
        }
    }
}

impl CanvasStyle {
    pub fn canvas_preset(&self) -> Option<CanvasPreset> { CanvasPreset::with_id(self.canvas_preset_id.as_deref()) }

    /// No transparent pixels: the encoder may drop alpha.
    pub fn is_opaque(&self) -> bool { self.background_type != BackgroundType::Transparent }

    pub fn from_object(c: &Map<String, Value>) -> CanvasStyle {
        let d = CanvasStyle::default();
        CanvasStyle {
            background_type: field(c, "backgroundType", d.background_type),
            background_color: field(c, "backgroundColor", d.background_color),
            gradient: field(c, "gradient", d.gradient),
            background_image: c.get("backgroundImage").and_then(BackgroundImage::from_json).unwrap_or(d.background_image),
            effects: field(c, "effects", d.effects),
            canvas_preset_id: if c.contains_key("canvasPresetID") { field(c, "canvasPresetID", None) } else { d.canvas_preset_id },
            padding: field(c, "padding", d.padding),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "backgroundType": self.background_type,
            "backgroundColor": self.background_color,
            "gradient": self.gradient,
            "backgroundImage": self.background_image.to_json(),
            "effects": self.effects,
            "canvasPresetID": self.canvas_preset_id,
            "padding": self.padding,
        })
    }
}

/// The frame around a screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mockup {
    None,
    Glass,
    Border,
    Window,
}

impl Mockup {
    pub const ALL: [Mockup; 4] = [Mockup::None, Mockup::Glass, Mockup::Border, Mockup::Window];

    pub fn title(self) -> &'static str {
        match self {
            Mockup::None => "None",
            Mockup::Glass => "Glass",
            Mockup::Border => "Border",
            Mockup::Window => "Window",
        }
    }
}

/// The Glass frame's two looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GlassStyle {
    /// Background well blurred through it.
    Frosted,
    /// Almost transparent, bent along the edges.
    Clear,
}

/// Light or dark title bar of the window mockup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAppearance {
    Light,
    Dark,
}

/// Drop shadow under a layer, in the layer's own points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerShadow {
    #[serde(rename = "isEnabled")]
    pub enabled: bool,
    pub radius: f64,
    /// 0–1.
    pub opacity: f64,
    #[serde(rename = "offsetY")]
    pub offset_y: f64,
}

impl Default for LayerShadow {
    fn default() -> Self { LayerShadow { enabled: true, radius: 30.0, opacity: 0.35, offset_y: 16.0 } }
}

/// Insets a frame adds around the image, layer points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

/// One screenshot layer's appearance.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerStyle {
    pub mockup: Mockup,
    /// Glass / Border thickness, layer points.
    pub frame_width: f64,
    pub border_color: Rgba,
    pub glass: GlassStyle,
    pub window_appearance: WindowAppearance,
    /// Corner radius of the screenshot, layer points.
    pub corner_radius: f64,
    pub shadow: LayerShadow,
}

impl Default for LayerStyle {
    fn default() -> LayerStyle {
        LayerStyle {
            mockup: Mockup::None,
            frame_width: 9.0,
            border_color: Rgba::hex("2d2d2d"),
            glass: GlassStyle::Frosted,
            window_appearance: WindowAppearance::Dark,
            corner_radius: 20.0,
            shadow: LayerShadow::default(),
        }
    }
}

impl LayerStyle {
    /// Height of the window mockup's title bar, layer points.
    pub const WINDOW_TITLE_BAR_HEIGHT: f64 = 28.0;

    pub fn chrome_insets(&self) -> Insets {
        match self.mockup {
            Mockup::None => Insets::default(),
            Mockup::Glass | Mockup::Border => {
                let w = self.frame_width;
                Insets { top: w, left: w, bottom: w, right: w }
            }
            Mockup::Window => Insets { top: Self::WINDOW_TITLE_BAR_HEIGHT, ..Insets::default() },
        }
    }

    /// Outer corner radius of the framed layer (concentric with the image corners).
    pub fn outer_corner_radius(&self) -> f64 {
        match self.mockup {
            Mockup::Glass | Mockup::Border => self.corner_radius + self.frame_width,
            Mockup::None | Mockup::Window => self.corner_radius,
        }
    }

    /// Size of the framed layer for an image of `size` points.
    pub fn framed_size(&self, size: [f64; 2]) -> [f64; 2] {
        let i = self.chrome_insets();
        [size[0] + i.left + i.right, size[1] + i.top + i.bottom]
    }

    pub fn from_object(c: &Map<String, Value>) -> LayerStyle {
        let d = LayerStyle::default();
        LayerStyle {
            mockup: field(c, "mockup", d.mockup),
            frame_width: field(c, "frameWidth", d.frame_width),
            border_color: field(c, "borderColor", d.border_color),
            glass: field(c, "glass", d.glass),
            window_appearance: field(c, "windowAppearance", d.window_appearance),
            corner_radius: field(c, "cornerRadius", d.corner_radius),
            shadow: field(c, "shadow", d.shadow),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "mockup": self.mockup,
            "frameWidth": self.frame_width,
            "borderColor": self.border_color,
            "glass": self.glass,
            "windowAppearance": self.window_appearance,
            "cornerRadius": self.corner_radius,
            "shadow": self.shadow,
        })
    }
}

/// The look every capture opens with, and what Reset Style brings back: the Sonoma landscape
/// (installed with macOS, never bundled) as it is, no frame, corners 14, a soft shadow. Clické's
/// own background when the landscape isn't there.
#[derive(Clone, Debug, PartialEq)]
pub struct EditorLook {
    pub canvas: CanvasStyle,
    pub layer: LayerStyle,
}

/// The macOS landscape used by the default look.
pub const SONOMA_LANDSCAPE: &str = "/System/Library/Desktop Pictures/.wallpapers/Sonoma Horizon/Sonoma Horizon.heic";

impl EditorLook {
    /// `landscape_exists` says whether [`SONOMA_LANDSCAPE`] is on disk.
    pub fn default_look(landscape_exists: bool) -> EditorLook {
        let mut canvas = CanvasStyle { padding: 90.0, ..CanvasStyle::default() };
        if landscape_exists {
            canvas.background_image = BackgroundImage::file_path(SONOMA_LANDSCAPE);
        }
        let layer = LayerStyle {
            mockup: Mockup::None,
            corner_radius: 14.0,
            shadow: LayerShadow { radius: 40.0, opacity: 0.3, offset_y: 20.0, ..LayerShadow::default() },
            ..LayerStyle::default()
        };
        EditorLook { canvas, layer }
    }
}

/// Save / drag-out format (the clipboard always gets PNG).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Png,
    Jpeg,
}

impl ExportFormat {
    pub fn title(self) -> &'static str {
        match self {
            ExportFormat::Png => "PNG",
            ExportFormat::Jpeg => "JPEG",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Png => "png",
            ExportFormat::Jpeg => "jpg",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_image_codes_like_swift() {
        let g = BackgroundImage::default_wallpaper();
        assert_eq!(g.to_json().to_string(), r#"{"generated":{"_0":"twilight"}}"#);
        let f = BackgroundImage::file_path("/Users/me/My Pictures/a.png");
        assert_eq!(f.to_json().to_string(), r#"{"file":{"_0":"file:///Users/me/My%20Pictures/a.png"}}"#);
        assert_eq!(f.path().as_deref(), Some("/Users/me/My Pictures/a.png"));
        assert_eq!(BackgroundImage::from_json(&serde_json::json!({"desktopWallpaper":{}})), Some(BackgroundImage::DesktopWallpaper));
    }

    #[test]
    fn canvas_style_tolerant() {
        let v: Value = serde_json::from_str(r#"{"padding":42,"backgroundType":"nope","canvasPresetID":null}"#).unwrap();
        let s = CanvasStyle::from_object(v.as_object().unwrap());
        assert_eq!(s.padding, 42.0);
        assert_eq!(s.background_type, BackgroundType::Image);
        assert_eq!(s.canvas_preset_id, None);
        let back = CanvasStyle::from_object(s.to_json().as_object().unwrap());
        assert_eq!(back, s);
    }

    #[test]
    fn frame_metrics() {
        let mut l = LayerStyle { mockup: Mockup::Border, frame_width: 10.0, corner_radius: 20.0, ..LayerStyle::default() };
        assert_eq!(l.framed_size([100.0, 50.0]), [120.0, 70.0]);
        assert_eq!(l.outer_corner_radius(), 30.0);
        l.mockup = Mockup::Window;
        assert_eq!(l.framed_size([100.0, 50.0]), [100.0, 78.0]);
    }

    #[test]
    fn default_look() {
        let look = EditorLook::default_look(false);
        assert_eq!(look.canvas.padding, 90.0);
        assert_eq!(look.layer.corner_radius, 14.0);
        assert_eq!(look.canvas.background_image, BackgroundImage::default_wallpaper());
    }

    #[test]
    fn presets_keep_twitter_ids() {
        assert_eq!(CanvasPreset::with_id(Some("Twitter.Post")).unwrap().width, 1200);
        assert_eq!(CanvasPreset::with_id(Some("Instagram.Story")).unwrap().height, 1920);
    }
}
