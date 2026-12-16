//! The canvas's custom shaders (WGSL, run by `El::shader`): the background's color adjustments
//! and film grain, and the Glass frame (a port of `LiquidGlass.metal`).
//!
//! Rune's own color filters don't reach raster images and it has no soft-light blend, so these
//! effects run as one fragment shader over the element they style. The math works on straight
//! sRGB values, like SwiftUI's filters on the 8-bit canvas.

use std::sync::LazyLock;

use rune::{ElementShader, ShaderSpec};

/// Saturation and brightness (`SwiftUI.saturation` / `.brightness`), then soft-light grain.
///
/// Parameters: 0 saturation (1 = unchanged), 1 brightness (added, 0 = unchanged), 2 grain
/// opacity (0 = none), 3 element points per grain cell (one cell is one canvas point).
pub static BACKGROUND_EFFECTS: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(format!("{COMMON}{BACKGROUND_EFFECTS_WGSL}")));

/// The Glass frame: lensing and dispersion along the edge, the edge's highlight, and the
/// saturation and brightness of the background seen through it.
///
/// Parameters: 0–1 frame size (points), 2 corner radius, 3 band, 4 refraction, 5 rim, 6–7 the
/// frame's origin in the element (points), 8 saturation, 9 brightness.
pub static LIQUID_GLASS: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(format!("{COMMON}{LIQUID_GLASS_WGSL}")));

/// The Glass frame over a transparent background: the element's own fill (a white gradient)
/// with a 1.5-point rim whose white runs from the top-left corner to the bottom-right one.
///
/// Parameters: 0–1 size (points), 2 corner radius, 3 rim width.
pub static GLASS_RIM: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(format!("{COMMON}{GLASS_RIM_WGSL}")));

/// Every shader the canvas may use, for prewarming (the export waits for them).
pub fn all() -> [&'static ShaderSpec; 3] { [&BACKGROUND_EFFECTS, &LIQUID_GLASS, &GLASS_RIM] }

/// The background effects, or `None` when they change nothing.
pub fn background_effects(saturation: f64, brightness: f64, grain_opacity: f64, cell: f64) -> Option<ElementShader> {
    if saturation == 1.0 && brightness == 0.0 && grain_opacity <= 0.0 {
        return None;
    }
    Some(
        ElementShader::new(BACKGROUND_EFFECTS.clone())
            .uniform_f32(saturation as f32)
            .uniform_f32(brightness as f32)
            .uniform_f32(grain_opacity as f32)
            .uniform_f32(cell.max(1e-4) as f32),
    )
}

/// Parameters of [`LIQUID_GLASS`].
pub struct GlassParams {
    pub size: [f64; 2],
    pub radius: f64,
    pub band: f64,
    pub refraction: f64,
    pub rim: f64,
    pub origin: [f64; 2],
    pub saturation: f64,
    pub brightness: f64,
}

pub fn liquid_glass(p: &GlassParams) -> ElementShader {
    ElementShader::new(LIQUID_GLASS.clone())
        .uniform_vec2([p.size[0] as f32, p.size[1] as f32])
        .uniform_f32(p.radius as f32)
        .uniform_f32(p.band as f32)
        .uniform_f32(p.refraction as f32)
        .uniform_f32(p.rim as f32)
        .uniform_vec2([p.origin[0] as f32, p.origin[1] as f32])
        .uniform_f32(p.saturation as f32)
        .uniform_f32(p.brightness as f32)
}

pub fn glass_rim(size: [f64; 2], radius: f64, width: f64) -> ElementShader {
    ElementShader::new(GLASS_RIM.clone()).uniform_vec2([size[0] as f32, size[1] as f32]).uniform_f32(radius as f32).uniform_f32(width as f32)
}

const COMMON: &str = r#"
fn clicke_adjust(rgb: vec3<f32>, saturation: f32, brightness: f32) -> vec3<f32> {
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(mix(vec3<f32>(luma), rgb, saturation) + vec3<f32>(brightness), vec3<f32>(0.0), vec3<f32>(1.0));
}

/// Signed distance to a rounded rectangle centered at the origin (negative inside).
fn clicke_rrd(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(radius);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}
"#;

const BACKGROUND_EFFECTS_WGSL: &str = r#"
fn clicke_pcg(v: u32) -> u32 {
    let state = v * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

/// The grain of a cell: two uniform samples averaged (a soft, film-like triangular
/// distribution around 50% gray), in 8-bit steps like the Swift app's grain tile.
fn clicke_grain(cell: vec2<u32>) -> f32 {
    let a = clicke_pcg(cell.x ^ clicke_pcg(cell.y + 0x5EEDu));
    let b = clicke_pcg(a ^ 0xC11Cu);
    let fa = f32(a >> 8u) / 16777216.0;
    let fb = f32(b >> 8u) / 16777216.0;
    return round((fa + fb) * 0.5 * 255.0) / 255.0;
}

fn clicke_soft_light(cb: vec3<f32>, cs: vec3<f32>) -> vec3<f32> {
    let d = select(sqrt(cb), ((16.0 * cb - 12.0) * cb + 4.0) * cb, cb <= vec3<f32>(0.25));
    let lighter = cb + (2.0 * cs - 1.0) * (d - cb);
    let darker = cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb);
    return select(lighter, darker, cs <= vec3<f32>(0.5));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = rune_sample_srgb(in.uv);
    if (c.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    var rgb = clicke_adjust(c.rgb, rune_param(0u), rune_param(1u));
    let opacity = rune_param(2u);
    if (opacity > 0.0) {
        let p = floor(in.uv * u_rune.size / rune_param(3u));
        let cell = vec2<u32>(vec2<i32>(p) & vec2<i32>(255));
        let g = clicke_grain(cell);
        rgb = mix(rgb, clicke_soft_light(rgb, vec3<f32>(g)), opacity);
    }
    return rune_from_srgb(vec4<f32>(rgb, c.a));
}
"#;

const LIQUID_GLASS_WGSL: &str = r#"
fn clicke_seen(position: vec2<f32>) -> vec4<f32> {
    let c = rune_to_srgb(rune_sample(position / u_rune.size));
    return vec4<f32>(clicke_adjust(c.rgb, rune_param(8u), rune_param(9u)), c.a);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = vec2<f32>(rune_param(0u), rune_param(1u));
    let radius = rune_param(2u);
    let band = rune_param(3u);
    let refraction = rune_param(4u);
    let rim = rune_param(5u);
    let origin = vec2<f32>(rune_param(6u), rune_param(7u));
    let position = in.uv * u_rune.size;
    let half_size = size * 0.5;
    let p = position - origin - half_size;
    let distance = clicke_rrd(p, half_size, radius);
    // The edge's outward normal, from the distance field.
    let e = 0.5;
    let gradient = vec2<f32>(
        clicke_rrd(p + vec2<f32>(e, 0.0), half_size, radius) - clicke_rrd(p - vec2<f32>(e, 0.0), half_size, radius),
        clicke_rrd(p + vec2<f32>(0.0, e), half_size, radius) - clicke_rrd(p - vec2<f32>(0.0, e), half_size, radius));
    let normal = gradient / max(length(gradient), 1e-4);
    // Lensing: strongest at the edge, gone `band` points in.
    let depth = clamp(-distance / max(band, 1e-3), 0.0, 1.0);
    let offset = normal * refraction * (1.0 - depth) * (1.0 - depth);
    var color = clicke_seen(position - offset);
    color.r = clicke_seen(position - offset * 1.08).r;
    color.b = clicke_seen(position - offset * 0.92).b;
    if (color.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    // Light from the top left on the edge, a softer reflection on the opposite side.
    let facing = dot(normal, normalize(vec2<f32>(-0.55, -0.85)));
    let edge = 1.0 - smoothstep(0.0, max(rim, 1e-3), -distance);
    let specular = edge * (0.75 * pow(max(facing, 0.0), 1.2) + 0.35 * pow(max(-facing, 0.0), 1.5) + 0.12);
    let glow = (1.0 - depth) * 0.07;
    let rgb = min(color.rgb + vec3<f32>(specular + glow), vec3<f32>(1.0));
    return rune_from_srgb(vec4<f32>(rgb, color.a));
}
"#;

const GLASS_RIM_WGSL: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = vec2<f32>(rune_param(0u), rune_param(1u));
    let radius = rune_param(2u);
    let width = rune_param(3u);
    let position = in.uv * u_rune.size;
    let fill = rune_to_srgb(rune_sample(in.uv));
    let distance = clicke_rrd(position - size * 0.5, size * 0.5, radius);
    // Coverage of the ring `width` points in from the edge (antialiased over one pixel).
    let px = 1.0 / max(u_rune.scale, 1e-3);
    let ring = clamp((distance + width) / px + 0.5, 0.0, 1.0) * clamp(0.5 - distance / px, 0.0, 1.0);
    // Top-leading to bottom-trailing: 0.75, 0.15, then 0.4 white.
    let d = size;
    let t = clamp(dot(position, d) / max(dot(d, d), 1e-3), 0.0, 1.0);
    let a = select(mix(0.15, 0.4, (t - 0.5) * 2.0), mix(0.75, 0.15, t * 2.0), t < 0.5) * ring;
    // White over the fill.
    let out_a = a + fill.a * (1.0 - a);
    if (out_a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let rgb = (vec3<f32>(1.0) * a + fill.rgb * fill.a * (1.0 - a)) / out_a;
    return rune_from_srgb(vec4<f32>(rgb, out_a));
}
"#;
