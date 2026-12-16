//! Backgrounds drawn by Clické itself (`GeneratedWallpaper.swift`): mesh gradients, grainy
//! gradients, auroras, glassy waves, spotlights.
//!
//! Presets are pure data, so they render at any resolution, the same way every time, and add
//! nothing to the app's size. [`render::render`] turns one into pixels.

pub mod presets;
pub mod render;

/// The collections the presets are offered in, in the inspector's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Vivid,
    Mesh,
    Pastel,
    Grain,
    Dark,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::Vivid, Group::Mesh, Group::Pastel, Group::Grain, Group::Dark];

    /// English name (a `tr()` key).
    pub fn name(self) -> &'static str {
        match self {
            Group::Vivid => "Vivid",
            Group::Mesh => "Mesh",
            Group::Pastel => "Pastel",
            Group::Grain => "Grain",
            Group::Dark => "Dark",
        }
    }

    /// The SF Symbol of the collection's button.
    pub fn symbol_name(self) -> &'static str {
        match self {
            Group::Vivid => "sun.max",
            Group::Mesh => "circle.hexagongrid",
            Group::Pastel => "cloud",
            Group::Grain => "circle.dotted",
            Group::Dark => "moon.stars",
        }
    }
}

/// What a wallpaper is made of, drawn in this order: the base (a mesh of colors or a gradient),
/// painted blobs and bands, glowing blobs and bands, waves, spotlights, the vignette and the
/// grain. Positions are fractions of the canvas (0,0 = top left) and lengths fractions of its
/// geometric mean side, so shapes stay round on any aspect ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// Colors of the base gradient (1 or more), evenly spaced. Ignored when `mesh` isn't empty.
    pub base: &'static [&'static str],
    /// Direction of the base gradient, in degrees (0 = top to bottom, 90 = left to right).
    pub angle: f32,
    /// Colored points blended smoothly into each other (a mesh gradient).
    pub mesh: &'static [MeshPoint],
    /// 0–1: keeps the mesh vivid where distant hues meet (instead of graying).
    pub vibrance: f32,
    pub blobs: &'static [Blob],
    pub waves: &'static [Wave],
    pub bands: &'static [Band],
    pub spotlights: &'static [Spotlight],
    /// Organic bending of the whole field, 0–0.2.
    pub warp: f32,
    /// Waves of the bending across the canvas.
    pub warp_scale: f32,
    pub warp_phase: f32,
    /// Darkening of the corners, 0–1.
    pub vignette: f32,
    /// Grain amplitude, in 8-bit levels at 2048 px (it also prevents banding in smooth areas).
    pub grain: f32,
}

impl Spec {
    pub const DEFAULT: Spec = Spec {
        base: &["000000"],
        angle: 0.0,
        mesh: &[],
        vibrance: 0.0,
        blobs: &[],
        waves: &[],
        bands: &[],
        spotlights: &[],
        warp: 0.0,
        warp_scale: 1.0,
        warp_phase: 0.0,
        vignette: 0.0,
        grain: 2.0,
    };
}

/// A color of a mesh gradient, spreading around its position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshPoint {
    pub x: f32,
    pub y: f32,
    pub color: &'static str,
    pub radius: f32,
}

impl MeshPoint {
    pub const DEFAULT: MeshPoint = MeshPoint { x: 0.0, y: 0.0, color: "000000", radius: 0.3 };
}

/// A soft round patch of color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blob {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub color: &'static str,
    pub opacity: f32,
    /// Adds light (screen blend) instead of mixing paint.
    pub glows: bool,
}

impl Blob {
    pub const DEFAULT: Blob = Blob { x: 0.0, y: 0.0, radius: 0.0, color: "000000", opacity: 0.0, glows: false };
}

/// A layer under a wavy edge, like a sheet of tinted glass: its `rim` color at the edge, `color`
/// deeper inside, a highlight along the edge and a shadow on what's behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// Mean height of the edge.
    pub y: f32,
    pub amplitude: f32,
    /// Waves across the canvas.
    pub frequency: f32,
    pub phase: f32,
    /// Strength of a second, faster wave that makes the curve less regular.
    pub harmonic: f32,
    /// Height difference between the right and left ends.
    pub tilt: f32,
    pub color: &'static str,
    pub rim: &'static str,
    /// Distance from the edge over which `rim` turns into `color`.
    pub depth: f32,
    pub highlight: f32,
    pub highlight_color: &'static str,
    pub highlight_width: f32,
    pub shadow: f32,
    pub shadow_size: f32,
    pub opacity: f32,
    /// The layer covers what's under the edge (else what's above it).
    pub fills_below: bool,
}

impl Wave {
    pub const DEFAULT: Wave = Wave {
        y: 0.0,
        amplitude: 0.0,
        frequency: 0.0,
        phase: 0.0,
        harmonic: 0.3,
        tilt: 0.0,
        color: "000000",
        rim: "000000",
        depth: 0.3,
        highlight: 0.4,
        highlight_color: "ffffff",
        highlight_width: 0.0022,
        shadow: 0.3,
        shadow_size: 0.06,
        opacity: 1.0,
        fills_below: true,
    };
}

/// A wavy horizontal ribbon of light, like an aurora curtain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    /// Vertical center of the ribbon.
    pub y: f32,
    pub amplitude: f32,
    /// Waves across the canvas.
    pub frequency: f32,
    pub phase: f32,
    pub thickness: f32,
    pub color: &'static str,
    pub opacity: f32,
    /// 0–1: vertical streaks along the ribbon.
    pub streaks: f32,
    /// Height difference between the right and left ends.
    pub tilt: f32,
    pub glows: bool,
}

impl Band {
    pub const DEFAULT: Band = Band {
        y: 0.0,
        amplitude: 0.0,
        frequency: 0.0,
        phase: 0.0,
        thickness: 0.0,
        color: "000000",
        opacity: 0.0,
        streaks: 0.0,
        tilt: 0.0,
        glows: true,
    };
}

/// A soft cone of light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spotlight {
    /// The source (may be outside the canvas).
    pub x: f32,
    pub y: f32,
    /// Direction, in degrees (0 = down, 90 = right).
    pub angle: f32,
    /// Half-angle of the cone, in degrees.
    pub spread: f32,
    /// How far the light reaches.
    pub reach: f32,
    pub color: &'static str,
    pub intensity: f32,
}

impl Spotlight {
    pub const DEFAULT: Spotlight = Spotlight { x: 0.0, y: 0.0, angle: 0.0, spread: 24.0, reach: 1.1, color: "000000", intensity: 0.0 };
}

/// A generated background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneratedWallpaper {
    /// Stable identifier, used for persistence: it never changes, even if the preset is renamed.
    pub id: &'static str,
    pub group: Group,
    pub spec: Spec,
}

/// The default background of a fresh install.
pub const DEFAULT_ID: &str = "twilight";

impl GeneratedWallpaper {
    /// Every preset, in display order.
    pub fn all() -> impl Iterator<Item = &'static GeneratedWallpaper> { presets::ALL.into_iter().flatten() }

    /// The presets of `group`, in display order.
    pub fn presets(group: Group) -> impl Iterator<Item = &'static GeneratedWallpaper> { Self::all().filter(move |w| w.group == group) }

    /// The preset with this identifier; former presets' identifiers give their replacement.
    pub fn preset(id: &str) -> Option<&'static GeneratedWallpaper> {
        let id = current_id(id);
        Self::all().find(|w| w.id == id)
    }

    pub fn default_preset() -> &'static GeneratedWallpaper { Self::preset(DEFAULT_ID).expect("the default preset exists") }

    /// English name shown under the tile (a `tr()` key).
    pub fn name(&self) -> String { display_name(self.id) }
}

/// English preset names (the `tr()` keys of the Swift string catalog).
pub fn display_name(id: &str) -> String {
    let name = match id {
        "sunset" => "Sunset",
        "ocean" => "Ocean",
        "neon" => "Neon",
        "tropic" => "Tropic",
        "candy" => "Candy",
        "blaze" => "Blaze",
        "prism" => "Prism",
        "lagoon" => "Lagoon",
        "orchid" => "Orchid",
        "citrus" => "Citrus",
        "meadow" => "Meadow",
        "twilight" => "Twilight",
        "cotton" => "Cotton Candy",
        "peach" => "Peach",
        "mint" => "Mint",
        "lavender" => "Lavender",
        "pearl" => "Pearl",
        "silk" => "Silk",
        "riso" => "Riso",
        "ember" => "Ember",
        "haze" => "Haze",
        "dune" => "Dune",
        "cobalt" => "Cobalt",
        "mono" => "Mono",
        "spotlight" => "Spotlight",
        "aurora" => "Aurora",
        "midnight" => "Midnight",
        "obsidian" => "Obsidian",
        "nebula" => "Nebula",
        "graphite" => "Graphite",
        other => {
            let mut chars = other.chars();
            return chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default();
        }
    };
    name.to_string()
}

/// The current identifier for a stored one: Clické 2.0's generated backgrounds were replaced by
/// this collection; each one maps to the closest new preset. Current and unknown identifiers are
/// returned unchanged.
pub fn current_id(stored: &str) -> &str {
    match stored {
        "monochrome" => "graphite",
        "borealis" => "aurora",
        "nocturne" => "midnight",
        "ink" => "obsidian",
        "moss" => "meadow",
        "tide" => "ocean",
        "iris" => "prism",
        "bloom" => "sunset",
        "rose" => "peach",
        "lilac" => "lavender",
        "glacier" | "paper" => "pearl",
        other => other,
    }
}

/// The preset that replaces a wallpaper bundled with Clické 2.0 (by file base name), so a
/// remembered style keeps a similar look. Unknown names get the default preset.
pub fn replacement_id(legacy_wallpaper: &str) -> &'static str {
    match legacy_wallpaper {
        "10-14-Day" | "road-mountains-tarmac-sunrise-morning-macos-big-sur-stock-5k-6016x6016-3996" => "dune",
        "10-14-Night" | "big-sur-mountains-night-dark-macos-big-sur-stock-california-6016x6016-1493" => "midnight",
        "14-Sonoma-Horizon" => "prism",
        "15-Sequoia-Sunrise" | "macos-sequoia-4096x2264-17018" => "sunset",
        "26-Tahoe-Beach-Night" | "macos-sonoma-6016x6016-11574" => "ocean",
        "macos-sonoma-6016x6016-11577" => "lagoon",
        "DefaultAerial" | "macos-tahoe-26-5120x2880-22675" => "pearl",
        "macos-tahoe-26-5120x2880-22674" | "os-x-mountain-lion-earth-horizon-cosmos-stock-5120x3202-4003" => "obsidian",
        "macos-ventura-macos-13-macos-2022-stock-dark-mode-5k-retina-6016x6016-8133" => "ember",
        "Black and White Gradient Macbook Wallpaper_Texture" => "graphite",
        _ => DEFAULT_ID,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirty_presets_six_per_group_unique_ids() {
        assert_eq!(GeneratedWallpaper::all().count(), 30);
        for group in Group::ALL {
            assert_eq!(GeneratedWallpaper::presets(group).count(), 6, "{group:?}");
        }
        let mut ids: Vec<&str> = GeneratedWallpaper::all().map(|w| w.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 30);
        for w in GeneratedWallpaper::all() {
            assert_ne!(w.name(), "", "{}", w.id);
            assert!(!w.name().chars().next().unwrap().is_lowercase(), "{}", w.id);
        }
    }

    #[test]
    fn legacy_ids_map_to_presets() {
        assert_eq!(GeneratedWallpaper::preset("monochrome").unwrap().id, "graphite");
        assert_eq!(GeneratedWallpaper::preset("ember").unwrap().id, "ember");
        assert!(GeneratedWallpaper::preset("nope").is_none());
        assert_eq!(replacement_id("14-Sonoma-Horizon"), "prism");
        assert_eq!(replacement_id("whatever"), DEFAULT_ID);
        assert_eq!(GeneratedWallpaper::default_preset().id, "twilight");
        assert_eq!(display_name("cotton"), "Cotton Candy");
        assert_eq!(display_name("zebra"), "Zebra");
        // The presets' defaults match the Swift structs'.
        let silk = GeneratedWallpaper::preset("silk").unwrap();
        assert_eq!(silk.spec.waves[0].harmonic, 0.3);
        assert_eq!(silk.spec.waves[0].highlight_color, "ffffff");
        assert_eq!(silk.spec.warp_scale, 1.0);
    }
}
