//! The composition (`CanvasComposition.swift`): the canvas background and every layer in its
//! frame, as a Rune element tree. The live canvas and the export build the very same tree, the
//! canvas at its fitted size, the export in pixels, so what you see is what you get.
//!
//! Every length derives from canvas values times `zoom` (view points per canvas point), like
//! the Swift views, so textures, blurs and shadows stay proportional to what's drawn.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::FRAC_PI_2;

use clicke_core::color::Rgba;
use clicke_core::document::{CanvasGeometry, CanvasItem, LayerImage};
use clicke_core::image::Bitmap;
use clicke_core::style::{BackgroundType, CanvasStyle, GlassStyle, GradientFill, GradientStyle, LayerStyle, Mockup, WindowAppearance};
use rune::{Color, El, ImageFilter, Pixels, PixelsWrap, Shadow, Spring, SurfaceFit, el};

use super::shaders::{self, GlassParams};

/// Rune's layer blurs and drop shadows stop at this standard deviation, in device pixels.
const MAX_LAYER_SIGMA_PX: f64 = 64.0;

/// The document's bitmaps as GPU images, one per bitmap (a `Pixels` keeps its texture across
/// frames). The canvas keeps one for the open document; an export makes its own.
#[derive(Default)]
pub struct Images {
    cache: RefCell<HashMap<(u64, bool), Pixels>>,
}

impl Images {
    /// The image for `bitmap`, which is `image`'s full bitmap or its preview.
    pub fn pixels(&self, image: &LayerImage, bitmap: &Bitmap) -> Pixels {
        let full = std::ptr::eq(bitmap, &image.full);
        self.cache.borrow_mut().entry((image.id, full)).or_insert_with(|| pixels_of(bitmap)).clone()
    }

    /// Forgets the images of bitmaps no layer uses anymore.
    pub fn retain(&self, image_ids: &HashSet<u64>) { self.cache.borrow_mut().retain(|(id, _), _| image_ids.contains(id)); }
}

/// A GPU image sharing `bitmap`'s bytes.
pub fn pixels_of(bitmap: &Bitmap) -> Pixels { Pixels::from_shared(bitmap.width, bitmap.height, bitmap.rgba.clone()) }

/// The canvas background image, ready to draw.
#[derive(Clone)]
pub struct BackgroundImage {
    pub pixels: Pixels,
    /// Already blurred and cut to the canvas's aspect ratio (stretched to fill), or the source
    /// as decoded (drawn aspect-fill).
    pub is_prepared: bool,
}

/// What the composition is drawn from.
pub struct Paint<'a> {
    pub config: &'a CanvasStyle,
    pub items: &'a [CanvasItem],
    pub geometry: &'a CanvasGeometry,
    /// View points per canvas point.
    pub zoom: f64,
    /// Device pixels per view point (picks a layer's preview or full bitmap).
    pub device_scale: f64,
    /// Draws every layer from its full bitmap (export).
    pub full_resolution: bool,
    pub images: &'a Images,
    /// The background image (`None` while it decodes: a gray placeholder).
    pub background: Option<&'a BackgroundImage>,
    /// The checkerboard tile behind a transparent background (canvas only, never exported).
    pub checkerboard: Option<&'a Pixels>,
}

impl Paint<'_> {
    /// Size of the drawn canvas, in view points.
    pub fn size(&self) -> [f64; 2] { [self.geometry.canvas_size[0] * self.zoom, self.geometry.canvas_size[1] * self.zoom] }

    /// View points per layer point.
    pub fn unit(&self, item: &CanvasItem) -> f64 { self.geometry.layer_scale(item) * self.zoom }
}

/// The whole composition: background, then the layers back to front, clipped to the canvas.
/// Pure drawing: no handlers, so the export renders it as is.
pub fn compose(p: &Paint) -> El {
    let [w, h] = p.size();
    let mut items: Vec<&CanvasItem> = p.items.iter().collect();
    items.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    el().size(w as f32, h as f32)
        .clip_rounded(0.0)
        .motion(Spring::NONE)
        .child(background(p, [w, h], true).absolute(0.0, 0.0))
        .children(items.into_iter().map(|item| layer(p, item)))
}

// MARK: - Background

/// The canvas background (`CanvasBackgroundView`): fill, color adjustments, blur and grain.
/// `checkerboard` draws the editor's checkerboard behind a transparent background.
pub fn background(p: &Paint, size: [f64; 2], checkerboard: bool) -> El {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let config = p.config;
    if config.background_type == BackgroundType::Transparent {
        let base = el().size(w, h);
        return match (checkerboard, p.checkerboard) {
            (true, Some(tile)) => base.pixels_tile(tile, [16.0, 16.0]).image_filter(ImageFilter::Nearest),
            _ => base,
        };
    }
    let fill = match config.background_type {
        BackgroundType::Color => el().size(w, h).fill(color(config.background_color)),
        BackgroundType::Gradient => gradient(el().size(w, h), &config.gradient, size),
        BackgroundType::Image => match p.background {
            Some(image) if image.is_prepared => el().size(w, h).pixels(&image.pixels),
            Some(image) => el().size(w, h).pixels_fit(&image.pixels, SurfaceFit::Fill),
            // Shown for a split second while the wallpaper decodes.
            None => el().size(w, h).fill(gray(0.5, 1.0)),
        },
        BackgroundType::Transparent => el().size(w, h),
    };
    // An explicit white base: a background image with transparent areas looks the same on the
    // canvas (in light and dark mode) as in the opaque export.
    let base = el().size(w, h).fill(Color::WHITE).child(fill.absolute(0.0, 0.0));
    // Not ported yet: blurring a color or gradient background (`blur(radius:opaque:)` leaves a
    // flat color unchanged and a gradient nearly so). Image backgrounds come blurred (see
    // `assets`): Rune's layer blur stops at 64 device pixels, far below the Swift app's range.
    let effects = &config.effects;
    let grain = effects.grain.clamp(0.0, 100.0) / 100.0 * 0.75;
    match shaders::background_effects(effects.saturation / 100.0, (effects.brightness - 100.0) / 100.0, grain, p.zoom) {
        Some(shader) => base.shader(shader),
        None => base,
    }
}

/// A gradient fill as SwiftUI draws it at `size`: linear between unit points, radial out to
/// 0.7 × the longer side, angular from 3 o'clock back to the first color.
pub fn gradient(e: El, fill: &GradientFill, size: [f64; 2]) -> El {
    let colors: Vec<Color> = fill.colors.iter().map(|c| color(*c)).collect();
    let Some(first) = colors.first().copied() else { return e };
    if colors.len() == 1 {
        return e.fill(first);
    }
    let even = |colors: &[Color]| -> Vec<(f32, Color)> {
        let n = (colors.len() - 1) as f32;
        colors.iter().enumerate().map(|(i, c)| (i as f32 / n, *c)).collect()
    };
    match fill.style {
        GradientStyle::Linear => {
            let (angle, positions) = linear_gradient(fill, size);
            e.linear_gradient(angle, positions.iter().zip(&colors).map(|(t, c)| (*t, *c)).collect::<Vec<_>>())
        }
        GradientStyle::Radial => e.radial_gradient([0.5, 0.5], (size[0].max(size[1]) * 0.7) as f32, even(&colors)),
        GradientStyle::Angular => {
            let mut closed = colors.clone();
            closed.push(first);
            e.conic_gradient([0.5, 0.5], FRAC_PI_2 as f32, even(&closed))
        }
    }
}

/// SwiftUI's `LinearGradient(startPoint:endPoint:)` as a CSS angle (radians) and stop positions
/// on the CSS gradient line, for a `size` rectangle. SwiftUI runs the gradient between two unit
/// points; CSS between the corners its angle points at.
pub fn linear_gradient(fill: &GradientFill, size: [f64; 2]) -> (f32, Vec<f32>) {
    let (s, e) = fill.linear_points();
    let [w, h] = size;
    let n = fill.colors.len().max(2) - 1;
    let d = [(e[0] - s[0]) * w, (e[1] - s[1]) * h];
    let len = d[0].hypot(d[1]);
    if len < 1e-9 || w <= 0.0 || h <= 0.0 {
        return (0.0, (0..=n).map(|i| i as f32 / n as f32).collect());
    }
    let dir = [d[0] / len, d[1] / len];
    let angle = dir[0].atan2(-dir[1]);
    let line = (w * angle.sin()).abs() + (h * angle.cos()).abs();
    let center_t = ((w / 2.0 - s[0] * w) * d[0] + (h / 2.0 - s[1] * h) * d[1]) / (len * len);
    let positions = (0..=n).map(|i| (0.5 + (i as f64 / n as f64 - center_t) * len / line).clamp(0.0, 1.0) as f32).collect();
    (angle as f32, positions)
}

// MARK: - Layers

/// A layer with its frame, corners, transforms and shadow, placed on the canvas.
pub fn layer(p: &Paint, item: &CanvasItem) -> El {
    let unit = p.unit(item);
    let framed = item.framed_size();
    let (w, h) = (framed[0] * unit, framed[1] * unit);
    let c = p.geometry.center(item, p.zoom);
    let content = frame(p, item, unit, c);
    let turned = transformed(content, item, [w, h]);
    let placed = el().size(w as f32, h as f32).absolute((c[0] - w / 2.0) as f32, (c[1] - h / 2.0) as f32);
    let shadow = &item.style.shadow;
    if !shadow.enabled || shadow.opacity <= 0.0 {
        return placed.child(turned);
    }
    // After the transforms, so the light always comes from above.
    let blur = 2.0 * shadow.radius * unit;
    let y = shadow.offset_y * unit;
    let black = Color { r: 0.0, g: 0.0, b: 0.0, a: shadow.opacity.clamp(0.0, 1.0) as f32 };
    if shadow.radius * unit * p.device_scale <= MAX_LAYER_SIGMA_PX {
        // Cast from what's drawn, like SwiftUI's shadow of a compositing group.
        return placed.drop_shadow(0.0, y as f32, blur as f32, black).child(turned);
    }
    // Wider than Rune's layer blur: an analytic shadow of the framed layer's rounded rectangle
    // (the same for opaque images), turned like the layer, offset straight down.
    let a = item.rotation.to_radians();
    let caster = el()
        .size(w as f32, h as f32)
        .radius((item.style.outer_corner_radius() * unit) as f32)
        .continuous_corners()
        .shadow_outside()
        .box_shadow(Shadow { x: (y * a.sin()) as f32, y: (y * a.cos()) as f32, blur: blur as f32, spread: 0.0, color: black, inset: false });
    placed.child(transformed(caster, item, [w, h]).absolute(0.0, 0.0)).child(turned.absolute(0.0, 0.0))
}

/// The 2D rotation, then the 3D tilt with its perspective (`LayerTransform` + `TiltEffect`):
/// shared by the layer and its selection handles so both line up.
pub fn transformed(content: El, item: &CanvasItem, size: [f64; 2]) -> El {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let mut e = content;
    if item.rotation != 0.0 {
        e = el().size(w, h).rotate(item.rotation.to_radians() as f32).child(e.absolute(0.0, 0.0));
    }
    if item.rotation_x != 0.0 || item.rotation_y != 0.0 {
        e = el()
            .size(w, h)
            .perspective(w.max(h).max(1.0))
            .rotate_x(item.rotation_x.to_radians() as f32)
            .rotate_y(item.rotation_y.to_radians() as f32)
            .child(e.absolute(0.0, 0.0));
    }
    e
}

/// The image inside its mockup frame (`LayerFrameView`), `unit` view points per layer point.
fn frame(p: &Paint, item: &CanvasItem, unit: f64, center: [f64; 2]) -> El {
    let style = &item.style;
    let size = item.image_size();
    let (iw, ih) = (size[0] * unit, size[1] * unit);
    let radius = style.corner_radius * unit;
    let fw = style.frame_width * unit;
    let framed = style.framed_size(size);
    let (w, h) = (framed[0] * unit, framed[1] * unit);
    let image = |r: f64| bitmap(p, item, [iw, ih], r);
    match style.mockup {
        Mockup::None => image(radius),
        Mockup::Border => el()
            .size(w as f32, h as f32)
            .radius((radius + fw) as f32)
            .continuous_corners()
            .fill(color(style.border_color))
            .child(image(radius).absolute(fw as f32, fw as f32)),
        Mockup::Glass => el()
            .size(w as f32, h as f32)
            .child(glass(p, style, [w, h], radius + fw, fw, unit, center).absolute(0.0, 0.0))
            .child(image(radius).absolute(fw as f32, fw as f32))
            .child(
                el().size(iw as f32, ih as f32)
                    .radius(radius as f32)
                    .continuous_corners()
                    .border((0.75 * unit) as f32, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.12 })
                    .absolute(fw as f32, fw as f32),
            ),
        Mockup::Window => {
            let light = style.window_appearance == WindowAppearance::Light;
            let bar = LayerStyle::WINDOW_TITLE_BAR_HEIGHT * unit;
            el().size(w as f32, h as f32)
                .radius(radius as f32)
                .continuous_corners()
                .clip_rounded(radius as f32)
                .fill(if light { Color::WHITE } else { gray(0.12, 1.0) })
                .child(title_bar(style.window_appearance, [w, bar], unit).absolute(0.0, 0.0))
                .child(image(0.0).absolute(0.0, bar as f32))
                .child(
                    el().size(w as f32, h as f32)
                        .radius(radius as f32)
                        .continuous_corners()
                        .border(unit as f32, if light { gray(0.0, 0.14) } else { gray(1.0, 0.16) })
                        .absolute(0.0, 0.0),
                )
        }
    }
}

/// The visible (cropped) part of a layer's bitmap at `size`, its corners rounded by `radius`.
fn bitmap(p: &Paint, item: &CanvasItem, size: [f64; 2], radius: f64) -> El {
    let image = &item.image;
    let source = if p.full_resolution { &image.full } else { image.bitmap_for_display(size[0] * p.device_scale, &item.crop) };
    let pixels = p.images.pixels(image, source);
    let e = el().size(size[0] as f32, size[1] as f32).radius(radius as f32).continuous_corners();
    if item.crop.is_full() {
        return e.pixels(&pixels);
    }
    // The whole bitmap, placed so its visible part fills the element.
    let whole = clicke_core::document::geometry::uncropped_frame([0.0, 0.0, size[0], size[1]], item.crop.pixel_rect(image.pixel_size()), image.pixel_size());
    e.pixels_wrap(&pixels, whole.map(|v| v as f32), PixelsWrap::Extend)
}

/// The title bar of the macOS window mockup, with its traffic lights.
fn title_bar(appearance: WindowAppearance, size: [f64; 2], unit: f64) -> El {
    let light = appearance == WindowAppearance::Light;
    let fill = if light { rgb(0.925, 0.925, 0.925) } else { rgb(0.17, 0.17, 0.18) };
    let d = 12.0 * unit;
    let lights = [("ff5f57", "e0443e"), ("febc2e", "dea123"), ("28c840", "1aab29")];
    el().size(size[0] as f32, size[1] as f32)
        .fill(fill)
        .children(lights.iter().enumerate().map(|(i, (f, s))| {
            el().size(d as f32, d as f32)
                .radius((d / 2.0) as f32)
                .fill(color(Rgba::hex(f)))
                .border((0.5 * unit) as f32, color(Rgba::hex(s)))
                .absolute((12.0 * unit + i as f64 * (d + 8.0 * unit)) as f32, ((size[1] - d) / 2.0) as f32)
        }))
        .child(
            el().size(size[0] as f32, unit as f32)
                .fill(gray(0.0, if light { 0.1 } else { 0.45 }))
                .absolute(0.0, (size[1] - unit) as f32),
        )
}

/// Liquid Glass around a screenshot (`GlassFrame`). Rune can't render the system's material
/// into an image either, so like the Swift app the frame draws the canvas background under it,
/// blurred (frosted) or nearly sharp (clear), and the `LIQUID_GLASS` shader bends it along the
/// edge and lights the edge. Over a transparent background: a translucent white frame.
fn glass(p: &Paint, style: &LayerStyle, size: [f64; 2], radius: f64, frame_width: f64, unit: f64, center: [f64; 2]) -> El {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let outer = el().size(w, h).radius(radius as f32).continuous_corners().clip_rounded(radius as f32);
    let clear = style.glass == GlassStyle::Clear;
    if p.config.background_type == BackgroundType::Transparent {
        let fill = el()
            .size(w, h)
            .radius(radius as f32)
            .continuous_corners()
            .gradient(gray(1.0, 0.32), gray(1.0, 0.14))
            .shader(shaders::glass_rim(size, radius, 1.5 * unit));
        return outer.child(fill.absolute(0.0, 0.0));
    }
    // What's behind the frame: the canvas background, lined up with the canvas, with a margin
    // so the blur sees beyond the frame's edges.
    let sigma = if clear { 2.5 } else { 16.0 } * p.zoom;
    let margin = (3.0 * sigma).ceil();
    let canvas = p.size();
    let window = [size[0] + 2.0 * margin, size[1] + 2.0 * margin];
    let behind = background(p, canvas, false).absolute((margin + size[0] / 2.0 - center[0]) as f32, (margin + size[1] / 2.0 - center[1]) as f32);
    let blurred = el().size(window[0] as f32, window[1] as f32).clip_rounded(0.0).child(behind).blur(sigma as f32);
    let refraction = frame_width * if clear { 0.55 } else { 0.4 };
    let lens = shaders::liquid_glass(&GlassParams {
        size,
        radius,
        band: frame_width * 0.9,
        refraction,
        rim: 1.6 * unit,
        origin: [margin, margin],
        saturation: if clear { 1.15 } else { 1.5 },
        brightness: if clear { 0.02 } else { 0.05 },
    });
    let seen = el().size(window[0] as f32, window[1] as f32).child(blurred.absolute(0.0, 0.0)).shader(lens);
    outer.child(seen.absolute(-margin as f32, -margin as f32)).child(
        el().size(w, h)
            .radius(radius as f32)
            .continuous_corners()
            .fill(gray(1.0, if clear { 0.03 } else { 0.1 }))
            .absolute(0.0, 0.0),
    )
}

// MARK: - Colors

/// A color given in sRGB components, as Swift gives them (Rune's colors are linear).
pub fn srgb(r: f64, g: f64, b: f64, a: f64) -> Color {
    let d = |c: f64| rune::color::srgb_decode(c as f32);
    Color { r: d(r), g: d(g), b: d(b), a: a as f32 }
}

pub fn color(c: Rgba) -> Color { srgb(c.red, c.green, c.blue, c.alpha) }

pub fn rgb(r: f64, g: f64, b: f64) -> Color { srgb(r, g, b, 1.0) }

pub fn gray(white: f64, alpha: f64) -> Color { srgb(white, white, white, alpha) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_gradients_match_swiftui_unit_points() {
        // Left to right (90°): the CSS line is the width, the stops sit at the edges.
        let fill = GradientFill { style: GradientStyle::Linear, colors: vec![Rgba::hex("000000"), Rgba::hex("ffffff")], angle: 90.0 };
        let (angle, stops) = linear_gradient(&fill, [400.0, 100.0]);
        assert!((angle as f64 - FRAC_PI_2).abs() < 1e-5, "{angle}");
        assert!((stops[0] - 0.0).abs() < 1e-5 && (stops[1] - 1.0).abs() < 1e-5, "{stops:?}");
        // 135° on a square: SwiftUI runs between (0.146, 0.146) and (0.854, 0.854), inside the
        // CSS line that runs corner to corner.
        let fill = GradientFill { angle: 135.0, ..fill };
        let (angle, stops) = linear_gradient(&fill, [100.0, 100.0]);
        assert!((angle as f64 - 135f64.to_radians()).abs() < 1e-5, "{angle}");
        assert!((stops[0] - 0.1464).abs() < 1e-3 && (stops[1] - 0.8536).abs() < 1e-3, "{stops:?}");
    }
}
