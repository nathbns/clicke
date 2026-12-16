//! A template's composition (`ScreenshotTemplate.compose` and `layout`, `TemplateTypography`,
//! `TemplateLayout` in `ScreenshotTemplates.swift`): the canvas, its layers (the screenshot
//! first), the marks over it and what's behind it.

use super::analysis::ScreenshotAnalysis;
use super::background::{Background, Sampled};
use super::marks::{MarkKind, MarkShape, MarkStyle, TemplateMark, TextAlignment, TextMeasure, TextPreset, colors, text_box};
use super::palette::LookColor;
use super::rect::Rect;
use super::template::{Backdrop, Frame, Look, Template, shadow, white_border};
use super::{blocks, focus, guide, sketch};
use crate::color::Rgba;
use crate::document::{CanvasGeometry, CanvasItem, LayerCrop};
use crate::style::{BackgroundImage, BackgroundType, CanvasStyle, Mockup};

/// What composing needs besides the capture: a way to measure text, and the app's language.
pub struct Context<'a> {
    pub measure: &'a dyn TextMeasure,
    /// The app is in French (Sketch's own notes are then French).
    pub app_french: bool,
}

/// A macOS wallpaper chosen for a template, with how bright it is.
#[derive(Clone, Debug, PartialEq)]
pub struct WallpaperChoice {
    pub path: String,
    /// Its mean brightness.
    pub brightness: f64,
    /// Its pixels, small, to read how bright it is under a text.
    pub sampled: Option<Sampled>,
}

/// A finished composition: the canvas, its layers (the screenshot first) and its marks.
#[derive(Clone, Debug, PartialEq)]
pub struct Composition {
    pub config: CanvasStyle,
    pub items: Vec<CanvasItem>,
    /// Texts and drawings on the canvas, in canvas points.
    pub marks: Vec<TemplateMark>,
    pub background: Background,
    /// A macOS wallpaper instead of `background`, when this Mac has one that fits.
    pub wallpaper: Option<String>,
}

impl Composition {
    pub fn geometry(&self) -> CanvasGeometry { CanvasGeometry::new(&self.config, &self.items) }
}

/// The accent that stands out from the screenshot's own color.
pub fn accent_for(first: LookColor) -> Rgba { if (0.45..=0.8).contains(&first.hue) { colors::ORANGE } else { colors::BLUE } }

/// The rect (canvas points) of a part (0…1) of the image drawn in `frame`.
pub fn image_rect(part: Rect, frame: Rect) -> Rect { part.within(&frame) }

impl Template {
    /// The composition of `base` (the screenshot layer) on a canvas like `config`.
    pub fn compose(self, base: &CanvasItem, config: &CanvasStyle, analysis: &ScreenshotAnalysis, wallpaper: Option<&WallpaperChoice>, cx: &Context) -> Composition {
        // Its look at this step: what's behind, and the frame.
        let look = self.look(analysis.wallpaper_step);
        let mut composition = self.layout(base, config, analysis, look, cx);
        let canvas = composition.geometry().canvas_size;
        let aspect = canvas[0] / canvas[1].max(1.0);
        match wallpaper {
            Some(wallpaper) if look.uses_wallpaper() => {
                composition.wallpaper = Some(wallpaper.path.clone());
                composition.config.background_type = BackgroundType::Image;
                composition.config.background_image = BackgroundImage::file_path(&wallpaper.path);
                // Sharp, or the way macOS wallpapers look softest behind a capture: blurred,
                // with a fine grain.
                let soft = look.backdrop == Backdrop::SoftWallpaper;
                composition.config.effects.blur = if soft { 14.0 } else { 0.0 };
                composition.config.effects.grain = if soft { 100.0 } else { 30.0 };
                // Its words in the ink that reads on it, where each one is.
                composition.marks = inked(&composition.marks, canvas, |region| {
                    wallpaper.sampled.as_ref().and_then(|s| s.brightness(region, aspect)).or(Some(wallpaper.brightness))
                });
            }
            _ => {
                if look.backdrop == Backdrop::Flat {
                    let mood = analysis.plan.as_ref().and_then(|p| p.mood).unwrap_or(self.flat_mood());
                    composition.background = Background::flat(analysis.palette.first(), mood);
                }
                // Its words in the ink that reads on what's drawn.
                if !composition.marks.is_empty() {
                    let sampled = composition.background.brightness(aspect);
                    composition.marks = inked(&composition.marks, canvas, |region| sampled.brightness(region, aspect));
                }
            }
        }
        composition
    }

    fn layout(self, base: &CanvasItem, original: &CanvasStyle, analysis: &ScreenshotAnalysis, look: Look, cx: &Context) -> Composition {
        let frame = look.frame;
        let mut config = original.clone();
        config.effects.blur = 0.0;
        config.effects.grain = 0.0;
        config.background_type = BackgroundType::Image;
        config.canvas_preset_id = None;
        let mut item = base.clone();
        item.rotation = 0.0;
        item.rotation_x = 0.0;
        item.rotation_y = 0.0;
        item.scale = 100.0;
        item.offset = [0.0, 0.0];
        item.z_index = 0.0;
        item.style.mockup = Mockup::None;
        let (first, second) = (analysis.palette.first(), analysis.palette.second());
        let alone = |config: CanvasStyle, item: CanvasItem, marks: Vec<TemplateMark>, background: Background| Composition { config, items: vec![item], marks, background, wallpaper: None };

        match self {
            Template::Guide => guide::compose(&item, &config, analysis, frame, cx),
            Template::Focus => focus::compose(&item, &config, analysis, frame),
            Template::Bento | Template::Relief | Template::Sketch => {
                let made = match self {
                    Template::Bento => blocks::bento(&item, &config, analysis),
                    Template::Relief => blocks::relief(&item, &config, analysis),
                    _ => sketch::compose(&item, &config, analysis, None, frame, cx),
                };
                made.unwrap_or_else(|| Template::Studio.layout(base, original, analysis, look, cx))
            }
            Template::Studio => {
                Template::dress(&mut item.style, frame, 40.0);
                config.padding = (item.framed_size()[0] * 0.09).round();
                alone(config, item, Vec::new(), Background::deep(first, second))
            }
            Template::Perspective => {
                Template::dress(&mut item.style, frame, 40.0);
                item.style.shadow = shadow(70.0, 0.5, 45.0);
                item.rotation_y = -16.0;
                item.rotation_x = 7.0;
                config.padding = (item.framed_size()[0] * 0.13).round();
                fit(&mut item, &config, &[], 0.8);
                alone(config, item, Vec::new(), Background::spotlight(first, second))
            }
            Template::Zoom => zoom(base, item, config, analysis, frame),
            Template::Hero => hero(item, config, analysis, frame, cx),
            Template::Duo => duo(base, config, analysis, frame),
        }
    }
}

fn zoom(base: &CanvasItem, mut item: CanvasItem, mut config: CanvasStyle, analysis: &ScreenshotAnalysis, frame: Frame) -> Composition {
    let (first, second) = (analysis.palette.first(), analysis.palette.second());
    let focus = analysis.focus;
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 70.0;
    Template::dress(&mut item.style, frame, 24.0);
    // The whole screenshot, smaller, to the left.
    let canvas = CanvasGeometry::new(&config, std::slice::from_ref(&item)).canvas_size;
    item.scale = 84.0;
    item.offset = [(-canvas[0] * 0.09).round(), 0.0];
    // The part that matters, enlarged, framed in white, overlapping it on the right.
    let mut detail = cropped(base, focus);
    white_border(&mut detail.style);
    detail.style.shadow = shadow(70.0, 0.6, 34.0);
    detail.z_index = 1.0;
    let geometry = CanvasGeometry::new(&config, &[item.clone(), detail.clone()]);
    let shown = geometry.layer_size(&item);
    let fitted = geometry.layer_size(&detail);
    // About 2.2 times as large as in the screenshot, within 46% of the canvas wide and 70% high.
    let wanted = (shown[0] * focus.w * 2.2).min(canvas[0] * 0.46).min(canvas[1] * 0.7 * fitted[0] / fitted[1].max(1.0));
    detail.scale = (wanted / fitted[0].max(1.0) * 100.0).round().max(10.0);
    let detail_size = CanvasGeometry::new(&config, &[item.clone(), detail.clone()]).layer_size(&detail);
    let center = geometry.center(&item, 1.0);
    // Its right edge past the screenshot's, at the height of the part it shows.
    let focus_y = center[1] - shown[1] / 2.0 + shown[1] * focus.mid_y();
    let margin = 40.0;
    let x = (center[0] + shown[0] / 2.0 + detail_size[0] * 0.12).min(canvas[0] - margin) - detail_size[0] / 2.0;
    let y = (focus_y + shown[1] * 0.08).max(margin + detail_size[1] / 2.0).min(canvas[1] - margin - detail_size[1] / 2.0);
    detail.offset = [(x - canvas[0] / 2.0).round(), (y - canvas[1] / 2.0).round()];
    // Where it comes from, outlined on the screenshot, only where the enlarged part doesn't
    // cover it.
    let items = vec![item, detail];
    let placed = CanvasGeometry::new(&config, &items);
    let source = image_rect(focus, Rect::from_array(placed.image_frame(&items[0], 1.0)));
    let detail_frame = Rect::from_array(placed.image_frame(&items[1], 1.0)).inset(-12.0, -12.0);
    let outline = MarkStyle { color: colors::WHITE, size: 3.0, ..MarkStyle::default_for(MarkKind::Rectangle) };
    let marks = if source.intersects(&detail_frame) { Vec::new() } else { vec![TemplateMark::new(MarkKind::Rectangle, MarkShape::Box(source), outline)] };
    // A beam of light, not Focus's and Guide's glow.
    Composition { config, items, marks, background: Background::spotlight(first, second), wallpaper: None }
}

fn hero(mut item: CanvasItem, mut config: CanvasStyle, analysis: &ScreenshotAnalysis, frame: Frame, cx: &Context) -> Composition {
    let (first, second) = (analysis.palette.first(), analysis.palette.second());
    let background = Background::hero_glow(first, second);
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 0.0;
    Template::dress(&mut item.style, frame, 26.0);
    let Some(title) = analysis.title.as_deref().filter(|t| !t.is_empty()) else {
        // Nothing to say: the screenshot alone, large, leaving by the edges.
        bleed(&mut item, &mut config);
        return Composition { config, items: vec![item], marks: Vec::new(), background, wallpaper: None };
    };
    item.style.shadow = shadow(60.0, 0.45, 30.0);
    item.rotation_y = -12.0;
    item.rotation_x = 3.0;
    let geometry = CanvasGeometry::new(&config, std::slice::from_ref(&item));
    let canvas = geometry.canvas_size;
    let fitted = geometry.layer_size(&item);
    let focus = analysis.focus;
    // Tall, from a little past the middle to beyond the right edge — but small enough that the
    // part that matters stays in view (at least 62% of the canvas high).
    let by_height = canvas[1] * 0.86 / fitted[1].max(1.0);
    let by_focus = canvas[0] * 0.5 / (fitted[0] * focus.max_x()).max(1.0);
    let scale = (canvas[1] * 0.62 / fitted[1].max(1.0)).max(by_height.min(by_focus));
    item.scale = (100.0 * scale).round();
    let width = fitted[0] * scale;
    // Its left edge a little past the middle, and the part that matters still in view.
    let mut left = canvas[0] * 0.5;
    let focus_right = left + width * focus.max_x();
    if focus_right > canvas[0] * 0.94 {
        left -= focus_right - canvas[0] * 0.94;
    }
    left = left.max(canvas[0] * 0.44);
    item.offset = [(left + width / 2.0 - canvas[0] / 2.0).round(), (canvas[1] * 0.04).round()];
    let marks = headline(Some(title), analysis.subtitle.as_deref(), Rect::new(64.0, 0.0, canvas[0] * 0.36, canvas[1]), colors::WHITE, cx);
    Composition { config, items: vec![item], marks, background, wallpaper: None }
}

fn duo(base: &CanvasItem, mut config: CanvasStyle, analysis: &ScreenshotAnalysis, frame: Frame) -> Composition {
    let (first, second) = (analysis.palette.first(), analysis.palette.second());
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 60.0;
    let mut cards = [cropped(base, analysis.pair.0), cropped(base, analysis.pair.1)];
    for (index, card) in cards.iter_mut().enumerate() {
        Template::dress(&mut card.style, if frame == Frame::Plain { Frame::Plain } else { Frame::White }, 20.0);
        card.style.shadow = shadow(50.0, if index == 0 { 0.22 } else { 0.38 }, 24.0);
        card.z_index = index as f64;
    }
    let geometry = CanvasGeometry::new(&config, &cards);
    let canvas = geometry.canvas_size;
    // The back card about 60% of the canvas high, the front one 70%, overlapping a little, the
    // pair centered.
    let heights = [0.6, 0.7];
    let mut sizes = [[0.0; 2]; 2];
    for index in 0..2 {
        let fitted = geometry.layer_size(&cards[index]);
        let scale = canvas[1] * heights[index] / fitted[1].max(1.0);
        sizes[index] = [fitted[0] * scale, fitted[1] * scale];
        // Never enlarged past 1.6 times their own size (they'd blur).
        let natural = cards[index].framed_size();
        let most = (natural[1] * 1.6 / sizes[index][1].max(1.0)).min(1.0);
        sizes[index] = [sizes[index][0] * most, sizes[index][1] * most];
    }
    let overlap = canvas[0] * 0.07;
    let mut total = sizes[0][0] + sizes[1][0] - overlap;
    // Too wide: both smaller.
    if total > canvas[0] * 0.88 {
        let shrink = canvas[0] * 0.88 / total;
        sizes = sizes.map(|s| [s[0] * shrink, s[1] * shrink]);
        total = canvas[0] * 0.88;
    }
    let start = (canvas[0] - total) / 2.0;
    let centers = [[start + sizes[0][0] / 2.0, canvas[1] * 0.45], [start + sizes[0][0] - overlap + sizes[1][0] / 2.0, canvas[1] * 0.55]];
    for index in 0..2 {
        let fitted = geometry.layer_size(&cards[index]);
        cards[index].scale = (100.0 * sizes[index][1] / fitted[1].max(1.0)).round();
        cards[index].offset = [(centers[index][0] - canvas[0] / 2.0).round(), (centers[index][1] - canvas[1] / 2.0).round()];
    }
    Composition { config, items: cards.to_vec(), marks: Vec::new(), background: Background::paper(first, second), wallpaper: None }
}

/// White or near black texts (those on the background) in the one that reads on a background
/// of `brightness`. Texts next to each other (a headline and its line, a column) share one ink;
/// a colored word keeps its color.
pub fn inked(marks: &[TemplateMark], canvas: [f64; 2], brightness: impl Fn(Rect) -> Option<f64>) -> Vec<TemplateMark> {
    if canvas[0] <= 0.0 || canvas[1] <= 0.0 {
        return marks.to_vec();
    }
    let gray_box = |mark: &TemplateMark| {
        let c = mark.style.color;
        let spread = c.red.max(c.green).max(c.blue) - c.red.min(c.green).min(c.blue);
        if mark.kind == MarkKind::Text && spread < 0.06 { mark.rect() } else { None }
    };
    let mut groups: Vec<(Rect, Vec<usize>)> = Vec::new();
    for (index, mark) in marks.iter().enumerate() {
        let Some(rect) = gray_box(mark) else { continue };
        match groups.iter_mut().find(|(area, _)| area.inset(-30.0, -30.0).intersects(&rect)) {
            Some((area, members)) => {
                *area = area.union(&rect);
                members.push(index);
            }
            None => groups.push((rect, vec![index])),
        }
    }
    let mut result = marks.to_vec();
    for (area, members) in groups {
        let region = Rect::new(area.x / canvas[0], area.y / canvas[1], area.w / canvas[0], area.h / canvas[1]);
        let Some(light) = brightness(region) else { continue };
        let ink = if light > 0.55 { colors::INK } else { colors::WHITE };
        for index in members {
            // At their own opacity.
            result[index].style.color = ink.with_alpha(marks[index].style.color.alpha);
        }
    }
    result
}

/// `item` large on an X-sized canvas, its top left (where a screen starts) in view and the rest
/// leaving by the right and bottom edges.
pub fn bleed(item: &mut CanvasItem, config: &mut CanvasStyle) {
    config.canvas_preset_id = Some("Twitter.Post".to_owned());
    config.padding = 0.0;
    let geometry = CanvasGeometry::new(config, std::slice::from_ref(item));
    let canvas = geometry.canvas_size;
    let fitted = geometry.layer_size(item);
    if fitted[0] <= 0.0 || fitted[1] <= 0.0 {
        return;
    }
    // Most of the canvas wide, never more than 1.2 times as high.
    let scale = (canvas[0] * 0.94 / fitted[0]).min(canvas[1] * 1.2 / fitted[1]);
    item.scale = (100.0 * scale).round();
    let size = [fitted[0] * scale, fitted[1] * scale];
    // A tall one stays centered across.
    let left = if size[0] < canvas[0] * 0.8 { (canvas[0] - size[0]) / 2.0 } else { canvas[0] * 0.12 };
    let top = canvas[1] * 0.15;
    item.offset = [(left + size[0] / 2.0 - canvas[0] / 2.0).round(), (top + size[1] / 2.0 - canvas[1] / 2.0).round()];
}

/// A copy of `base` showing only `part` (0…1 of its visible image), as a new layer.
pub fn cropped(base: &CanvasItem, part: Rect) -> CanvasItem {
    let mut layer = CanvasItem::new(base.image.clone(), base.style.clone());
    let pixels = base.image.pixel_size();
    let visible = Rect::from_array(base.crop.pixel_rect(pixels));
    let rect = [
        (visible.x + part.x * visible.w).round(),
        (visible.y + part.y * visible.h).round(),
        (part.w * visible.w).round(),
        (part.h * visible.h).round(),
    ];
    layer.crop = LayerCrop::from_pixel_rect(rect, pixels);
    layer
}

/// A tilted layer made small enough to stay inside the canvas, `margin` × the padding from its
/// edges, and centered as it shows.
pub fn fit(item: &mut CanvasItem, config: &CanvasStyle, others: &[CanvasItem], margin: f64) {
    let shape = |item: &CanvasItem| {
        let mut all = others.to_vec();
        all.push(item.clone());
        let geometry = CanvasGeometry::new(config, &all);
        let size = geometry.layer_size(item);
        let center = geometry.center(item, 1.0);
        let rect = Rect::new(center[0] - size[0] / 2.0, center[1] - size[1] / 2.0, size[0], size[1]);
        (projected(rect, item, &geometry), center, geometry.canvas_size)
    };
    let (bounds, center, size) = shape(item);
    let canvas = Rect::new(0.0, 0.0, size[0], size[1]);
    let inset = (config.padding * margin).max(canvas.w.min(canvas.h) * 0.05);
    let room = canvas.inset(inset, inset);
    if bounds.w <= 0.0 || room.w <= 0.0 {
        return;
    }
    let shift = [canvas.mid_x() - bounds.mid_x(), canvas.mid_y() - bounds.mid_y()];
    let centered = bounds.offset(shift[0], shift[1]);
    let c = [center[0] + shift[0], center[1] + shift[1]];
    let ratios = [
        (c[0] - room.min_x()) / (c[0] - centered.min_x()).max(0.001),
        (room.max_x() - c[0]) / (centered.max_x() - c[0]).max(0.001),
        (c[1] - room.min_y()) / (c[1] - centered.min_y()).max(0.001),
        (room.max_y() - c[1]) / (centered.max_y() - c[1]).max(0.001),
    ];
    let smallest = ratios.iter().copied().fold(f64::INFINITY, f64::min);
    item.scale = ((item.scale * smallest.min(1.0) * 10.0).round() / 10.0).max(CanvasItem::SCALE_RANGE.0);
    let (after, _, _) = shape(item);
    item.offset = [(item.offset[0] + canvas.mid_x() - after.mid_x()).round(), (item.offset[1] + canvas.mid_y() - after.mid_y()).round()];
}

type Matrix = [[f64; 4]; 4];

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0; 4]; 4];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// `CATransform3DMakeRotation` about the y (`axis` 1) or x (`axis` 0) axis, row vectors.
fn rotation(radians: f64, axis: usize) -> Matrix {
    let (s, c) = radians.sin_cos();
    let mut m = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    if axis == 1 {
        m[0][0] = c;
        m[0][2] = -s;
        m[2][0] = s;
        m[2][2] = c;
    } else {
        m[1][1] = c;
        m[1][2] = s;
        m[2][1] = -s;
        m[2][2] = c;
    }
    m
}

/// Where a rect of the straight layer shows once turned and tilted (its bounds), as
/// `LayerTransform` draws it.
pub fn projected(rect: Rect, item: &CanvasItem, geometry: &CanvasGeometry) -> Rect {
    if item.rotation == 0.0 && item.rotation_x == 0.0 && item.rotation_y == 0.0 {
        return rect;
    }
    let size = geometry.layer_size(item);
    let center = geometry.center(item, 1.0);
    if size[0] <= 0.0 || size[1] <= 0.0 {
        return rect;
    }
    let angle = item.rotation.to_radians();
    let mut tilt: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    tilt[2][3] = -1.0 / size[0].max(size[1]);
    // `CATransform3DRotate(t, …)` is the rotation, then `t`.
    tilt = multiply(&rotation(item.rotation_y.to_radians(), 1), &tilt);
    tilt = multiply(&rotation(item.rotation_x.to_radians(), 0), &tilt);
    let point = |p: [f64; 2]| -> [f64; 2] {
        let (dx, dy) = (p[0] - center[0], p[1] - center[1]);
        let x = dx * angle.cos() - dy * angle.sin();
        let y = dx * angle.sin() + dy * angle.cos();
        let w = x * tilt[0][3] + y * tilt[1][3] + tilt[3][3];
        if w.abs() <= 0.0001 {
            return p;
        }
        [center[0] + (x * tilt[0][0] + y * tilt[1][0] + tilt[3][0]) / w, center[1] + (x * tilt[0][1] + y * tilt[1][1] + tilt[3][1]) / w]
    };
    let corners = [[rect.min_x(), rect.min_y()], [rect.max_x(), rect.min_y()], [rect.min_x(), rect.max_y()], [rect.max_x(), rect.max_y()]].map(point);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for [x, y] in corners {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// A headline and the line under it, left aligned, centered in `area` (canvas points).
pub fn headline(title: Option<&str>, subtitle: Option<&str>, area: Rect, color: Rgba, cx: &Context) -> Vec<TemplateMark> {
    let Some(mut title) = title.filter(|t| !t.is_empty()).map(str::to_owned) else { return Vec::new() };
    let mut title_style = MarkStyle { alignment: TextAlignment::Left, ..MarkStyle::text(TextPreset::Title, color, 60.0) };
    let measure = |text: &str, style: &MarkStyle| text_box(text, style, [0.0, 0.0], cx.measure);
    let mut title_box = measure(&title, &title_style);
    // A long title on two or three balanced lines, then smaller, so it stays in its column.
    if title_box.w > area.w {
        let words: Vec<String> = title.split(' ').filter(|w| !w.is_empty()).map(str::to_owned).collect();
        for count in 2..=3 {
            if words.len() < count || title_box.w <= area.w {
                continue;
            }
            let size = words.len().div_ceil(count);
            title = words.chunks(size).map(|c| c.join(" ")).collect::<Vec<_>>().join("\n");
            title_box = measure(&title, &title_style);
        }
    }
    if title_box.w > area.w {
        title_style.size = (60.0 * area.w / title_box.w).max(24.0);
        title_box = measure(&title, &title_style);
    }
    let mut marks = Vec::new();
    let mut subtitle_style = MarkStyle { alignment: TextAlignment::Left, ..MarkStyle::text(TextPreset::Plain, color.with_alpha(0.72), 22.0) };
    let mut line = subtitle.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let mut subtitle_box = None;
    if let Some(text) = line.clone() {
        let mut rect = measure(&text, &subtitle_style);
        if rect.w > area.w {
            // Two short lines rather than one long.
            let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
            let half = words.len().div_ceil(2);
            let split = format!("{}\n{}", words[..half].join(" "), words[half..].join(" "));
            rect = measure(&split, &subtitle_style);
            if rect.w > area.w {
                subtitle_style.size = (22.0 * area.w / rect.w).max(15.0);
                rect = measure(&split, &subtitle_style);
            }
            line = Some(split);
        }
        subtitle_box = Some(rect);
    }
    let gap = 16.0;
    let total = title_box.h + subtitle_box.map_or(0.0, |b| gap + b.h);
    let top = area.mid_y() - total / 2.0;
    marks.push(TemplateMark::text(Rect::new(area.min_x(), top, title_box.w, title_box.h), title_style, &title));
    if let (Some(rect), Some(line)) = (subtitle_box, line) {
        marks.push(TemplateMark::text(Rect::new(area.min_x() + 2.0, top + title_box.h + gap, rect.w, rect.h), subtitle_style, &line));
    }
    marks
}

#[cfg(test)]
#[path = "compose_tests.rs"]
mod tests;
