//! The generated backgrounds, by collection (six each). Colors are sRGB hex
//! (`GeneratedWallpaperPresets.swift`).

// Every entry ends with `..DEFAULT`, even those that set every field, so they read alike.
#![allow(clippy::needless_update)]

use super::{Band, Blob, GeneratedWallpaper, Group, Spec, Spotlight, Wave};

type W = GeneratedWallpaper;
type P = super::MeshPoint;

/// Every preset, in the inspector's order.
pub const ALL: [&[GeneratedWallpaper]; 5] = [VIVID, MESH, PASTEL, GRAIN, DARK];

const VIVID: &[GeneratedWallpaper] = &[
    // Glass hills in front of a setting sun.
    W { id: "sunset", group: Group::Vivid, spec: Spec {
        base: &["1e0c42", "7a2378", "e0527a", "ffa15c"], angle: 0.0,
        blobs: &[
            Blob { x: 0.66, y: 0.6, radius: 0.36, color: "ff9a5a", opacity: 0.6, ..Blob::DEFAULT },
            Blob { x: 0.66, y: 0.61, radius: 0.1, color: "fff4cf", opacity: 1.0, ..Blob::DEFAULT },
        ],
        waves: &[
            Wave { y: 0.67, amplitude: 0.045, frequency: 0.6, phase: 0.2, tilt: -0.1, color: "9c3570", rim: "ff8f86", depth: 0.16, highlight: 0.6, highlight_color: "ffe2b8", shadow: 0.2, ..Wave::DEFAULT },
            Wave { y: 0.78, amplitude: 0.045, frequency: 0.8, phase: 0.55, tilt: 0.12, color: "561a57", rim: "b8487a", depth: 0.12, highlight: 0.5, highlight_color: "ffc9a0", shadow: 0.3, ..Wave::DEFAULT },
            Wave { y: 0.89, amplitude: 0.035, frequency: 1.0, phase: 0.9, tilt: -0.05, color: "21082f", rim: "6a2260", depth: 0.1, highlight: 0.4, highlight_color: "ffb38a", shadow: 0.35, ..Wave::DEFAULT },
        ],
        grain: 4.0,
        ..Spec::DEFAULT
    } },
    // Layers of blue glass lit from the top right.
    W { id: "ocean", group: Group::Vivid, spec: Spec {
        base: &["031a4a", "0b4aa8", "1b7fe0"], angle: 10.0,
        blobs: &[Blob { x: 0.82, y: 0.12, radius: 0.42, color: "8fe3ff", opacity: 0.55, glows: true, ..Blob::DEFAULT }],
        waves: &[
            Wave { y: 0.5, amplitude: 0.06, frequency: 0.65, phase: 0.15, tilt: -0.15, color: "0b56c4", rim: "4fb3ff", highlight: 0.5, ..Wave::DEFAULT },
            Wave { y: 0.66, amplitude: 0.05, frequency: 0.85, phase: 0.5, tilt: 0.12, color: "0844a0", rim: "38d3ff", highlight: 0.5, ..Wave::DEFAULT },
            Wave { y: 0.82, amplitude: 0.045, frequency: 1.05, phase: 0.85, tilt: -0.06, color: "053075", rim: "22f0e4", highlight: 0.55, ..Wave::DEFAULT },
        ],
        vignette: 0.12, grain: 3.0,
        ..Spec::DEFAULT
    } },
    // Magenta and cyan lights in a dark room.
    W { id: "neon", group: Group::Vivid, spec: Spec {
        base: &["0a0322", "05010f"], angle: 0.0,
        blobs: &[
            Blob { x: 0.15, y: 0.85, radius: 0.45, color: "6b0f8f", opacity: 0.7, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.9, y: 0.12, radius: 0.42, color: "0a4a8f", opacity: 0.7, glows: true, ..Blob::DEFAULT },
        ],
        bands: &[
            Band { y: 0.6, amplitude: 0.08, frequency: 0.7, phase: 0.1, thickness: 0.07, color: "ff2bd6", opacity: 0.35, tilt: -0.5, ..Band::DEFAULT },
            Band { y: 0.6, amplitude: 0.08, frequency: 0.7, phase: 0.1, thickness: 0.012, color: "ff6be4", opacity: 0.95, tilt: -0.5, ..Band::DEFAULT },
            Band { y: 0.45, amplitude: 0.07, frequency: 0.55, phase: 0.6, thickness: 0.07, color: "00d9ff", opacity: 0.35, tilt: -0.35, ..Band::DEFAULT },
            Band { y: 0.45, amplitude: 0.07, frequency: 0.55, phase: 0.6, thickness: 0.012, color: "7af0ff", opacity: 0.95, tilt: -0.35, ..Band::DEFAULT },
        ],
        vignette: 0.3, grain: 4.0,
        ..Spec::DEFAULT
    } },
    W { id: "tropic", group: Group::Vivid, spec: Spec {
        mesh: &[
            P { x: 0.05, y: 0.1, color: "00a8a8", ..P::DEFAULT },
            P { x: 0.7, y: 0.05, color: "17c3f0", ..P::DEFAULT },
            P { x: 0.95, y: 0.6, color: "ffe66d", ..P::DEFAULT },
            P { x: 0.4, y: 0.55, color: "3ee0a1", ..P::DEFAULT },
            P { x: 0.1, y: 0.95, color: "0a6b5c", ..P::DEFAULT },
            P { x: 0.65, y: 1.0, color: "b8f24a", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.11, warp_phase: 0.4, grain: 4.0,
        ..Spec::DEFAULT
    } },
    W { id: "candy", group: Group::Vivid, spec: Spec {
        mesh: &[
            P { x: 0.05, y: 0.1, color: "ff6ec7", ..P::DEFAULT },
            P { x: 0.6, y: 0.0, color: "8f5cff", ..P::DEFAULT },
            P { x: 1.0, y: 0.4, color: "4facfe", ..P::DEFAULT },
            P { x: 0.35, y: 0.6, color: "ff9ad5", ..P::DEFAULT },
            P { x: 0.05, y: 1.0, color: "ffb199", ..P::DEFAULT },
            P { x: 0.8, y: 0.95, color: "c56bff", ..P::DEFAULT },
        ],
        vibrance: 0.5, warp: 0.11, warp_phase: 0.75, grain: 4.0,
        ..Spec::DEFAULT
    } },
    // Red, orange and gold glass on deep wine.
    W { id: "blaze", group: Group::Vivid, spec: Spec {
        base: &["24040f", "4d0b1d"], angle: 160.0,
        blobs: &[Blob { x: 0.15, y: 0.08, radius: 0.5, color: "ff3d77", opacity: 0.5, glows: true, ..Blob::DEFAULT }],
        waves: &[
            Wave { y: 0.42, amplitude: 0.07, frequency: 0.6, phase: 0.3, tilt: 0.18, color: "a3122f", rim: "ff4d7d", highlight: 0.45, ..Wave::DEFAULT },
            Wave { y: 0.6, amplitude: 0.06, frequency: 0.85, phase: 0.6, tilt: -0.1, color: "b8261b", rim: "ff6a3d", highlight: 0.5, ..Wave::DEFAULT },
            Wave { y: 0.79, amplitude: 0.05, frequency: 1.0, phase: 0.05, tilt: 0.05, color: "d24a14", rim: "ffb03a", highlight: 0.55, ..Wave::DEFAULT },
        ],
        vignette: 0.15, grain: 3.0,
        ..Spec::DEFAULT
    } },
];


const MESH: &[GeneratedWallpaper] = &[
    W { id: "prism", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "5b6cff", ..P::DEFAULT },
            P { x: 0.55, y: 0.1, color: "b65cff", ..P::DEFAULT },
            P { x: 1.0, y: 0.2, color: "ff7ac6", ..P::DEFAULT },
            P { x: 0.2, y: 0.75, color: "5ce1ff", ..P::DEFAULT },
            P { x: 0.7, y: 0.7, color: "ffd1f0", ..P::DEFAULT },
            P { x: 1.0, y: 1.0, color: "7a5cff", ..P::DEFAULT },
        ],
        vibrance: 0.6, warp: 0.1, warp_phase: 0.15, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "lagoon", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "0b3c7a", ..P::DEFAULT },
            P { x: 0.6, y: 0.05, color: "0093e9", ..P::DEFAULT },
            P { x: 1.0, y: 0.45, color: "80d0c7", ..P::DEFAULT },
            P { x: 0.3, y: 0.55, color: "23b5d3", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "23d5ab", ..P::DEFAULT },
            P { x: 0.75, y: 0.95, color: "a5f3eb", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.5, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "orchid", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.05, color: "3b0a7a", ..P::DEFAULT },
            P { x: 0.55, y: 0.0, color: "6a11cb", ..P::DEFAULT },
            P { x: 1.0, y: 0.3, color: "2575fc", ..P::DEFAULT },
            P { x: 0.35, y: 0.6, color: "e94ec7", ..P::DEFAULT },
            P { x: 0.9, y: 0.85, color: "ff9ad5", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "8b2fc9", ..P::DEFAULT },
        ],
        vibrance: 0.5, warp: 0.1, warp_phase: 0.35, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "citrus", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "fff3b0", ..P::DEFAULT },
            P { x: 0.6, y: 0.05, color: "ffd200", ..P::DEFAULT },
            P { x: 1.0, y: 0.35, color: "ff8c42", ..P::DEFAULT },
            P { x: 0.3, y: 0.6, color: "f9a826", ..P::DEFAULT },
            P { x: 0.85, y: 0.95, color: "ff5e62", ..P::DEFAULT },
            P { x: 0.05, y: 1.0, color: "ffb347", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.65, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "meadow", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "e6f99d", ..P::DEFAULT },
            P { x: 0.55, y: 0.1, color: "a8e063", ..P::DEFAULT },
            P { x: 1.0, y: 0.25, color: "56c596", ..P::DEFAULT },
            P { x: 0.3, y: 0.65, color: "56ab2f", ..P::DEFAULT },
            P { x: 0.85, y: 0.85, color: "0f9b8e", ..P::DEFAULT },
            P { x: 0.05, y: 1.0, color: "1e5631", ..P::DEFAULT },
        ],
        vibrance: 0.3, warp: 0.1, warp_phase: 0.85, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "twilight", group: Group::Mesh, spec: Spec {
        mesh: &[
            P { x: 0.05, y: 0.05, color: "141033", ..P::DEFAULT },
            P { x: 0.8, y: 0.1, color: "2b1d6b", ..P::DEFAULT },
            P { x: 0.55, y: 0.42, color: "3c2a9e", ..P::DEFAULT },
            P { x: 0.2, y: 0.75, color: "5a2b8f", ..P::DEFAULT },
            P { x: 0.92, y: 0.85, color: "d9547b", ..P::DEFAULT },
            P { x: 0.5, y: 1.05, color: "f39c6b", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.3, grain: 3.0,
        ..Spec::DEFAULT
    } },
];


const PASTEL: &[GeneratedWallpaper] = &[
    W { id: "cotton", group: Group::Pastel, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "ffc6e2", ..P::DEFAULT },
            P { x: 0.6, y: 0.05, color: "e4cdff", ..P::DEFAULT },
            P { x: 1.0, y: 0.4, color: "bfcbff", ..P::DEFAULT },
            P { x: 0.35, y: 0.6, color: "fbcfe8", ..P::DEFAULT },
            P { x: 0.05, y: 1.0, color: "9eefff", ..P::DEFAULT },
            P { x: 0.8, y: 1.0, color: "ffe0ef", ..P::DEFAULT },
        ],
        vibrance: 0.5, warp: 0.1, warp_phase: 0.2, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "peach", group: Group::Pastel, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "fff1e6", ..P::DEFAULT },
            P { x: 0.6, y: 0.05, color: "ffd29a", ..P::DEFAULT },
            P { x: 1.0, y: 0.45, color: "ffb0a0", ..P::DEFAULT },
            P { x: 0.3, y: 0.6, color: "ffdcc0", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "ff9cb0", ..P::DEFAULT },
            P { x: 0.8, y: 1.0, color: "ffc4a8", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.45, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "mint", group: Group::Pastel, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "fdf8c0", ..P::DEFAULT },
            P { x: 0.55, y: 0.05, color: "bff4dc", ..P::DEFAULT },
            P { x: 1.0, y: 0.35, color: "b0e2fc", ..P::DEFAULT },
            P { x: 0.35, y: 0.6, color: "9ef0c8", ..P::DEFAULT },
            P { x: 0.05, y: 1.0, color: "8edcc8", ..P::DEFAULT },
            P { x: 0.85, y: 0.95, color: "d1fae5", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.7, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "lavender", group: Group::Pastel, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "d6e6ff", ..P::DEFAULT },
            P { x: 0.55, y: 0.05, color: "e6d0ff", ..P::DEFAULT },
            P { x: 1.0, y: 0.4, color: "fbc8e6", ..P::DEFAULT },
            P { x: 0.3, y: 0.6, color: "bfaefc", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "a0aefc", ..P::DEFAULT },
            P { x: 0.8, y: 1.0, color: "f3c8fd", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.1, warp_phase: 0.9, grain: 3.0,
        ..Spec::DEFAULT
    } },
    // Iridescent white, like the inside of a shell.
    W { id: "pearl", group: Group::Pastel, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "eef0ff", ..P::DEFAULT },
            P { x: 0.6, y: 0.08, color: "ffe6f2", ..P::DEFAULT },
            P { x: 1.0, y: 0.45, color: "dcecff", ..P::DEFAULT },
            P { x: 0.35, y: 0.55, color: "fbfbfd", ..P::DEFAULT },
            P { x: 0.08, y: 1.0, color: "dff8ee", ..P::DEFAULT },
            P { x: 0.85, y: 1.0, color: "fff0dc", ..P::DEFAULT },
        ],
        vibrance: 0.6,
        bands: &[Band { y: 0.45, amplitude: 0.05, frequency: 0.6, phase: 0.2, thickness: 0.16, color: "ffffff", opacity: 0.55, tilt: 0.9, ..Band::DEFAULT }],
        warp: 0.12, warp_phase: 0.55, grain: 3.0,
        ..Spec::DEFAULT
    } },
    // Ribbons of pastel satin.
    W { id: "silk", group: Group::Pastel, spec: Spec {
        base: &["fde7f3", "e3e6ff"], angle: 120.0,
        waves: &[
            Wave { y: 0.38, amplitude: 0.08, frequency: 0.6, phase: 0.2, tilt: 0.2, color: "f3c2f0", rim: "fff4fb", depth: 0.35, highlight: 0.7, shadow: 0.12, shadow_size: 0.08, ..Wave::DEFAULT },
            Wave { y: 0.58, amplitude: 0.07, frequency: 0.8, phase: 0.55, tilt: -0.1, color: "c3c9fb", rim: "f4f0ff", depth: 0.35, highlight: 0.7, shadow: 0.12, shadow_size: 0.08, ..Wave::DEFAULT },
            Wave { y: 0.78, amplitude: 0.05, frequency: 1.0, phase: 0.9, tilt: 0.1, color: "a9dcf8", rim: "eef9ff", depth: 0.35, highlight: 0.7, shadow: 0.12, shadow_size: 0.08, ..Wave::DEFAULT },
        ],
        grain: 3.0,
        ..Spec::DEFAULT
    } },
];


const GRAIN: &[GeneratedWallpaper] = &[
    // Pink and blue inks on paper.
    W { id: "riso", group: Group::Grain, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "fff1e0", ..P::DEFAULT },
            P { x: 0.7, y: 0.15, color: "ff4f9a", ..P::DEFAULT },
            P { x: 0.2, y: 0.7, color: "2f6bff", ..P::DEFAULT },
            P { x: 0.95, y: 0.95, color: "ffb4a2", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.12, warp_phase: 0.3, grain: 26.0,
        ..Spec::DEFAULT
    } },
    W { id: "ember", group: Group::Grain, spec: Spec {
        base: &["050202", "0b0403"], angle: 0.0,
        blobs: &[
            Blob { x: 0.45, y: 1.1, radius: 0.48, color: "ff4d1a", opacity: 0.95, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.3, y: 1.02, radius: 0.24, color: "ffb347", opacity: 0.7, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.9, y: 0.95, radius: 0.32, color: "c2185b", opacity: 0.7, glows: true, ..Blob::DEFAULT },
        ],
        warp: 0.08, warp_phase: 0.5, vignette: 0.2, grain: 24.0,
        ..Spec::DEFAULT
    } },
    W { id: "haze", group: Group::Grain, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "4b3f94", ..P::DEFAULT },
            P { x: 0.7, y: 0.05, color: "7d5ba6", ..P::DEFAULT },
            P { x: 0.3, y: 0.55, color: "f27059", ..P::DEFAULT },
            P { x: 0.95, y: 0.6, color: "f4845f", ..P::DEFAULT },
            P { x: 0.5, y: 1.05, color: "f7b267", ..P::DEFAULT },
        ],
        vibrance: 0.4, warp: 0.12, warp_phase: 0.15, grain: 24.0,
        ..Spec::DEFAULT
    } },
    // Sand dunes in the afternoon light.
    W { id: "dune", group: Group::Grain, spec: Spec {
        base: &["f8e7cc", "eecaa0"], angle: 0.0,
        waves: &[
            Wave { y: 0.45, amplitude: 0.06, frequency: 0.5, phase: 0.3, tilt: 0.2, color: "e2a878", rim: "f4d6ac", depth: 0.4, highlight: 0.25, shadow: 0.15, shadow_size: 0.1, ..Wave::DEFAULT },
            Wave { y: 0.65, amplitude: 0.05, frequency: 0.7, phase: 0.7, tilt: -0.15, color: "d0905a", rim: "ecbd8c", depth: 0.4, highlight: 0.25, shadow: 0.18, shadow_size: 0.1, ..Wave::DEFAULT },
            Wave { y: 0.85, amplitude: 0.04, frequency: 0.9, phase: 0.1, tilt: 0.1, color: "b0643f", rim: "da955f", depth: 0.4, highlight: 0.25, shadow: 0.2, shadow_size: 0.1, ..Wave::DEFAULT },
        ],
        grain: 20.0,
        ..Spec::DEFAULT
    } },
    W { id: "cobalt", group: Group::Grain, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "020b4a", ..P::DEFAULT },
            P { x: 0.7, y: 0.1, color: "0b1fbf", ..P::DEFAULT },
            P { x: 0.3, y: 0.6, color: "0047ff", ..P::DEFAULT },
            P { x: 0.9, y: 0.75, color: "00a3ff", ..P::DEFAULT },
            P { x: 0.4, y: 1.05, color: "6fd3ff", ..P::DEFAULT },
        ],
        vibrance: 0.3, warp: 0.12, warp_phase: 0.6, grain: 24.0,
        ..Spec::DEFAULT
    } },
    W { id: "mono", group: Group::Grain, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "0a0a0a", ..P::DEFAULT },
            P { x: 0.8, y: 0.1, color: "2e2e2e", ..P::DEFAULT },
            P { x: 0.3, y: 0.65, color: "6b6b6b", ..P::DEFAULT },
            P { x: 0.95, y: 0.9, color: "d6d6d6", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "1c1c1c", ..P::DEFAULT },
        ],
        warp: 0.12, warp_phase: 0.4, grain: 26.0,
        ..Spec::DEFAULT
    } },
];


const DARK: &[GeneratedWallpaper] = &[
    // A soft beam of light from above, on near black.
    W { id: "spotlight", group: Group::Dark, spec: Spec {
        base: &["0c0c10", "060608"], angle: 0.0,
        blobs: &[Blob { x: 0.5, y: 0.7, radius: 0.42, color: "1d2029", opacity: 0.8, glows: true, ..Blob::DEFAULT }],
        spotlights: &[Spotlight { x: 0.5, y: -0.2, spread: 15.0, reach: 1.35, color: "dfe6ff", intensity: 0.24, ..Spotlight::DEFAULT }],
        vignette: 0.45, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "aurora", group: Group::Dark, spec: Spec {
        base: &["01040c", "041325", "082b3a"], angle: 0.0,
        blobs: &[
            Blob { x: 0.86, y: 0.1, radius: 0.38, color: "5b2a9a", opacity: 0.5, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.15, y: 1.0, radius: 0.4, color: "06343a", opacity: 0.6, glows: true, ..Blob::DEFAULT },
        ],
        bands: &[
            Band { y: 0.44, amplitude: 0.09, frequency: 0.8, phase: 0.1, thickness: 0.07, color: "2ef2a0", opacity: 0.75, streaks: 0.45, tilt: -0.12, ..Band::DEFAULT },
            Band { y: 0.56, amplitude: 0.06, frequency: 1.15, phase: 0.55, thickness: 0.045, color: "1aa6d4", opacity: 0.45, streaks: 0.35, tilt: -0.08, ..Band::DEFAULT },
            Band { y: 0.32, amplitude: 0.07, frequency: 0.9, phase: 0.3, thickness: 0.04, color: "c04cf0", opacity: 0.3, streaks: 0.4, tilt: -0.1, ..Band::DEFAULT },
        ],
        vignette: 0.3, grain: 3.0,
        ..Spec::DEFAULT
    } },
    // The glow of a horizon seen from space.
    W { id: "midnight", group: Group::Dark, spec: Spec {
        base: &["010208", "030818", "061030"], angle: 0.0,
        blobs: &[
            Blob { x: 0.5, y: 0.95, radius: 0.8, color: "0b1d5e", opacity: 0.35, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.5, y: 0.82, radius: 0.3, color: "3f72ff", opacity: 0.75, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.5, y: 0.79, radius: 0.1, color: "a9c4ff", opacity: 0.45, glows: true, ..Blob::DEFAULT },
        ],
        waves: &[
            Wave { y: 0.92, amplitude: 0.14, frequency: 0.5, phase: 0.5, harmonic: 0.0, color: "010207", rim: "12276e", depth: 0.08, highlight: 0.95, highlight_color: "cfdcff", highlight_width: 0.0018, shadow: 0.0, ..Wave::DEFAULT },
        ],
        vignette: 0.25, grain: 3.0,
        ..Spec::DEFAULT
    } },
    // Sheets of dark glass catching a cold light.
    W { id: "obsidian", group: Group::Dark, spec: Spec {
        base: &["11141b", "050507"], angle: 20.0,
        blobs: &[Blob { x: 0.85, y: 0.05, radius: 0.5, color: "3b4252", opacity: 0.6, glows: true, ..Blob::DEFAULT }],
        waves: &[
            Wave { y: 0.42, amplitude: 0.07, frequency: 0.55, phase: 0.25, tilt: 0.2, color: "0e1017", rim: "2e3a58", depth: 0.25, highlight: 0.3, highlight_color: "b8c8ff", shadow: 0.55, shadow_size: 0.07, ..Wave::DEFAULT },
            Wave { y: 0.61, amplitude: 0.06, frequency: 0.75, phase: 0.6, tilt: -0.12, color: "0b0a12", rim: "3a2c52", depth: 0.25, highlight: 0.3, highlight_color: "d9c4ff", shadow: 0.55, shadow_size: 0.07, ..Wave::DEFAULT },
            Wave { y: 0.8, amplitude: 0.05, frequency: 0.95, phase: 0.95, tilt: 0.08, color: "07080c", rim: "1f3440", depth: 0.25, highlight: 0.3, highlight_color: "b0f0ff", shadow: 0.55, shadow_size: 0.07, ..Wave::DEFAULT },
        ],
        vignette: 0.3, grain: 3.0,
        ..Spec::DEFAULT
    } },
    W { id: "nebula", group: Group::Dark, spec: Spec {
        base: &["05030a", "0a0614"], angle: 30.0,
        blobs: &[
            Blob { x: 0.25, y: 0.38, radius: 0.32, color: "c026d3", opacity: 0.5, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.7, y: 0.62, radius: 0.38, color: "6d28d9", opacity: 0.55, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.9, y: 0.18, radius: 0.3, color: "2563eb", opacity: 0.6, glows: true, ..Blob::DEFAULT },
            Blob { x: 0.1, y: 0.9, radius: 0.25, color: "1e3a8a", opacity: 0.5, glows: true, ..Blob::DEFAULT },
        ],
        bands: &[
            Band { y: 0.52, amplitude: 0.07, frequency: 0.7, phase: 0.2, thickness: 0.09, color: "e879f9", opacity: 0.35, tilt: -0.55, ..Band::DEFAULT },
            Band { y: 0.52, amplitude: 0.07, frequency: 0.7, phase: 0.2, thickness: 0.025, color: "fbcfe8", opacity: 0.35, tilt: -0.55, ..Band::DEFAULT },
        ],
        warp: 0.1, warp_scale: 1.2, warp_phase: 0.7, vignette: 0.35, grain: 4.0,
        ..Spec::DEFAULT
    } },
    W { id: "graphite", group: Group::Dark, spec: Spec {
        mesh: &[
            P { x: 0.0, y: 0.0, color: "1d1e22", ..P::DEFAULT },
            P { x: 0.85, y: 0.1, color: "3a3c43", ..P::DEFAULT },
            P { x: 0.45, y: 0.55, color: "1a1b1f", ..P::DEFAULT },
            P { x: 0.1, y: 1.0, color: "0a0a0c", ..P::DEFAULT },
            P { x: 0.95, y: 0.95, color: "121316", ..P::DEFAULT },
        ],
        blobs: &[Blob { x: 0.82, y: 0.12, radius: 0.45, color: "6b6f78", opacity: 0.3, glows: true, ..Blob::DEFAULT }],
        bands: &[Band { y: 0.5, amplitude: 0.04, frequency: 0.5, thickness: 0.12, color: "9097a3", opacity: 0.12, tilt: -0.9, ..Band::DEFAULT }],
        warp: 0.06, warp_phase: 0.15, vignette: 0.3, grain: 4.0,
        ..Spec::DEFAULT
    } },
];

