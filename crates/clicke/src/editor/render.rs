//! The export (`ScreenshotRenderer.swift` and the export half of `ScreenshotEditorViewModel`):
//! the composition rendered offscreen at full resolution, then copied or saved.
//!
//! The export draws the very element tree the canvas shows ([`canvas::compose`]), laid out in
//! pixels (one view point per pixel, `zoom` = the export's pixel density) on a GPU of its own,
//! so the result doesn't depend on the screen and matches the canvas, only sharper. One worker
//! thread owns the GPU and renders the exports in turn.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use clicke_core::document::{CanvasGeometry, CanvasItem, Document};
use clicke_core::image::Bitmap;
use clicke_core::style::{CanvasStyle, ExportFormat};
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::{Cx, El, Env, Runtime};

use super::assets::{self, Request};
use super::canvas::{self, BackgroundImage, Images, Paint};
use super::shaders;

/// Why an export failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportError {
    /// Over 16,384 pixels per side or 200 megapixels.
    TooLarge,
    /// No GPU, or the render failed.
    RenderingFailed,
    /// The clipboard refused the image.
    PasteboardRefused,
    /// The file couldn't be written.
    WriteFailed,
}

impl ExportError {
    /// The error's description, as the Swift app words it (a `tr()` key).
    pub fn description(self) -> Option<&'static str> {
        match self {
            ExportError::RenderingFailed => Some("The image couldn’t be rendered."),
            ExportError::PasteboardRefused => Some("The clipboard didn’t accept the image."),
            ExportError::TooLarge | ExportError::WriteFailed => None,
        }
    }
}

/// Everything an export needs, gathered on the UI thread (the desktop picture is resolved
/// there): it can then render anywhere.
#[derive(Clone)]
pub struct ExportInput {
    pub config: CanvasStyle,
    pub items: Vec<CanvasItem>,
    /// The background image to load at the export size, if the background is an image.
    pub background: Option<Request>,
    /// A background already drawn at the canvas's aspect ratio, used instead of `background`
    /// (a template's own, in the gallery's previews).
    pub prepared_background: Option<Arc<Bitmap>>,
    /// Drawn over the composition (the templates' words and marks in their previews).
    pub overlay: Option<Overlay>,
}

/// What an export draws over the composition: an element sized to the canvas at `zoom` view
/// points per canvas point.
pub type Overlay = Arc<dyn Fn(f64) -> El + Send + Sync>;

impl ExportInput {
    /// `desktop` resolves the desktop picture; `dark` picks a dynamic wallpaper's dark image.
    pub fn new(doc: &Document, desktop: impl FnOnce() -> Option<PathBuf>, dark: bool) -> ExportInput {
        let geometry = doc.geometry();
        let background = assets::source(&doc.config, desktop).map(|source| Request {
            source,
            size: [geometry.pixel_size[0] as u32, geometry.pixel_size[1] as u32],
            sigma: doc.config.effects.blur.max(0.0) * geometry.pixel_scale,
            dark,
        });
        // Annotate's work over the whole image, drawn over the composition.
        ExportInput { config: doc.config.clone(), items: doc.items.clone(), background, prepared_background: None, overlay: crate::annotate::overlay::export(doc) }
    }
}

/// Renders `doc` at full resolution: its exact pixel size (the layers' native density, or the
/// canvas size's pixels), with that density as the bitmap's scale. Blocks until done (up to a
/// few hundred milliseconds for large exports): call it off the UI thread. On the main thread
/// it also resolves a desktop-picture background.
#[allow(dead_code)] // The export API for the tools and the next waves (drag out, share).
pub fn export(doc: &Document) -> Result<Bitmap, ExportError> {
    render(ExportInput::new(doc, clicke_mac::wallpaper::desktop_picture, clicke_mac::wallpaper::system_is_dark()))
}

/// Renders an export input (blocking; off the UI thread).
pub fn render(input: ExportInput) -> Result<Bitmap, ExportError> {
    on_gpu(move |gpu| {
        let geometry = CanvasGeometry::new(&input.config, &input.items);
        if !geometry.is_within_export_limits() {
            return Err(ExportError::TooLarge);
        }
        let background = match &input.prepared_background {
            Some(bitmap) => Some(BackgroundImage { pixels: canvas::pixels_of(bitmap), is_prepared: true }),
            None => input.background.as_ref().and_then(assets::load).map(|data| data.image()),
        };
        let zoom = geometry.pixel_scale;
        let scene = Scene { config: input.config, items: input.items, geometry, background, zoom, device_scale: 1.0, full_resolution: true, images: Images::default(), overlay: input.overlay };
        draw(gpu, scene)
    })
}

/// Renders an export input at most `longest_side` pixels on its longer side (the export card's
/// thumbnail; blocking, off the UI thread), from the layers' previews.
pub fn render_scaled(input: ExportInput, longest_side: f64) -> Result<Bitmap, ExportError> {
    on_gpu(move |gpu| {
        let geometry = CanvasGeometry::new(&input.config, &input.items);
        let longest = geometry.canvas_size[0].max(geometry.canvas_size[1]).max(1.0);
        let zoom = (longest_side / longest).min(geometry.pixel_scale);
        let background = input.background.as_ref().filter(|_| input.prepared_background.is_none()).and_then(|request| {
            let scale = zoom / geometry.pixel_scale.max(1e-6);
            let size = request.size.map(|v| ((v as f64 * scale).round() as u32).max(1));
            assets::load(&Request { size, sigma: request.sigma * scale, ..request.clone() })
        });
        let background = match &input.prepared_background {
            Some(bitmap) => Some(BackgroundImage { pixels: canvas::pixels_of(bitmap), is_prepared: true }),
            None => background.map(|data| data.image()),
        };
        let scene = Scene { config: input.config, items: input.items, geometry, background, zoom, device_scale: 1.0, full_resolution: false, images: Images::default(), overlay: input.overlay };
        draw(gpu, scene)
    })
}

/// Renders `view` of the state `make` builds (on the export thread), laid out `size` points
/// large on a 1x screen: one point per pixel. Straight alpha, scale 1. Blocking: off the UI
/// thread. The session modes render their full-resolution results with it.
pub fn render_view<S: 'static>(make: impl FnOnce() -> S + Send + 'static, view: fn(&S, &mut Cx<S>) -> El, size: [u32; 2]) -> Result<Bitmap, ExportError> {
    on_gpu(move |exporter| {
        let Some(Exporter { gpu, renderer }) = exporter else { return Err(ExportError::RenderingFailed) };
        let [w, h] = size;
        let mut rt = Runtime::new(make(), view, (w as f32, h as f32), Env::new(false, 1.0));
        rt.set_transparent(true);
        rt.frame(0.0);
        let target = Offscreen::new(&gpu.device, w, h);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
        let mut rgba = target.read(&gpu.device);
        if rgba.len() != (w as usize) * (h as usize) * 4 {
            return Err(ExportError::RenderingFailed);
        }
        unpremultiply(&mut rgba);
        Bitmap::new(w, h, 1.0, rgba).ok_or(ExportError::RenderingFailed)
    })
}

/// Runs `job` on the export thread, with its GPU (`None`: no GPU), and waits for the result.
fn on_gpu(job: impl FnOnce(Option<&mut Exporter>) -> Result<Bitmap, ExportError> + Send + 'static) -> Result<Bitmap, ExportError> {
    let (reply, answer) = mpsc::channel();
    let Ok(queue) = worker().lock().map(|q| q.clone()) else { return Err(ExportError::RenderingFailed) };
    let job: Job = Box::new(move |gpu| {
        let _ = reply.send(job(gpu));
    });
    if queue.send(job).is_err() {
        return Err(ExportError::RenderingFailed);
    }
    answer.recv().unwrap_or(Err(ExportError::RenderingFailed))
}

type Job = Box<dyn FnOnce(Option<&mut Exporter>) + Send>;

fn worker() -> &'static Mutex<mpsc::Sender<Job>> {
    static QUEUE: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (sender, jobs) = mpsc::channel::<Job>();
        let _ = std::thread::Builder::new().name("clicke-export".into()).spawn(move || {
            let mut exporter: Option<Exporter> = None;
            for job in jobs {
                if exporter.is_none() {
                    exporter = Exporter::new();
                }
                job(exporter.as_mut());
            }
        });
        Mutex::new(sender)
    })
}

/// The export thread's GPU and renderer, made at the first export and kept.
struct Exporter {
    gpu: Gpu,
    renderer: Renderer,
}

impl Exporter {
    fn new() -> Option<Exporter> {
        let gpu = Gpu::try_new(Gpu::instance(), None).ok()?;
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        // Custom shaders compile asynchronously; the export waits for them (else they'd draw
        // unshaded).
        for spec in shaders::all() {
            renderer.prewarm_shader(&gpu.device, spec);
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while shaders::all().iter().any(|spec| renderer.shader_status(&gpu.device, spec).is_pending()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        Some(Exporter { gpu, renderer })
    }
}

/// What the export's runtime draws: the canvas at `zoom` points per canvas point, on a screen
/// of `device_scale` (the export: its pixel density, on a 1x "screen").
struct Scene {
    config: CanvasStyle,
    items: Vec<CanvasItem>,
    geometry: CanvasGeometry,
    background: Option<BackgroundImage>,
    zoom: f64,
    device_scale: f64,
    full_resolution: bool,
    images: Images,
    overlay: Option<Overlay>,
}

fn scene_view(s: &Scene, _: &mut Cx<Scene>) -> El {
    let composed = canvas::compose(&Paint {
        config: &s.config,
        items: &s.items,
        geometry: &s.geometry,
        zoom: s.zoom,
        device_scale: s.device_scale,
        full_resolution: s.full_resolution,
        images: &s.images,
        background: s.background.as_ref(),
        checkerboard: None,
    });
    match &s.overlay {
        Some(overlay) => {
            let size = [(s.geometry.canvas_size[0] * s.zoom) as f32, (s.geometry.canvas_size[1] * s.zoom) as f32];
            rune::el().size(size[0], size[1]).child(composed).child(overlay(s.zoom).absolute(0.0, 0.0))
        }
        None => composed,
    }
}

/// Renders a scene offscreen and reads it back (straight alpha).
fn draw(exporter: Option<&mut Exporter>, scene: Scene) -> Result<Bitmap, ExportError> {
    let Some(Exporter { gpu, renderer }) = exporter else { return Err(ExportError::RenderingFailed) };
    let size = [scene.geometry.canvas_size[0] * scene.zoom, scene.geometry.canvas_size[1] * scene.zoom];
    let [w, h] = [(size[0] * scene.device_scale).round() as u32, (size[1] * scene.device_scale).round() as u32];
    let opaque = scene.config.is_opaque();
    let scale = scene.zoom * scene.device_scale;
    let device_scale = scene.device_scale as f32;
    let mut rt = Runtime::new(scene, scene_view, (size[0] as f32, size[1] as f32), Env::new(false, device_scale));
    rt.set_transparent(!opaque);
    rt.frame(0.0);
    let target = Offscreen::new(&gpu.device, w, h);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
    let mut rgba = target.read(&gpu.device);
    if rgba.len() != (w as usize) * (h as usize) * 4 {
        return Err(ExportError::RenderingFailed);
    }
    if opaque {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    } else {
        unpremultiply(&mut rgba);
    }
    Bitmap::new(w, h, scale, rgba).ok_or(ExportError::RenderingFailed)
}

/// The canvas as the editor shows it at `zoom` on a `device_scale` screen (previews of the
/// images and of the background), rendered offscreen, to compare with the export.
#[cfg(test)]
pub(crate) fn render_preview(doc: &Document, zoom: f64, device_scale: f64) -> Result<Bitmap, ExportError> {
    let geometry = doc.geometry();
    let request = assets::source(&doc.config, || None)
        .map(|source| assets::preview_request(source, geometry.canvas_size, doc.config.effects.blur, zoom, device_scale, false));
    let (config, items) = (doc.config.clone(), doc.items.clone());
    on_gpu(move |gpu| {
        let background = request.as_ref().and_then(assets::load).map(|data| data.image());
        let geometry = CanvasGeometry::new(&config, &items);
        draw(gpu, Scene { config, items, geometry, background, zoom, device_scale, full_resolution: false, images: Images::default(), overlay: None })
    })
}

/// Premultiplied RGBA (what the GPU writes) to straight alpha (what `Bitmap` holds).
fn unpremultiply(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

// MARK: - Files

/// "Clické 2026-12-14 at 09.41.07": the default name of a document made at `epoch_ms`.
pub fn document_name(epoch_ms: i64) -> String {
    let t = rune::LocalTime::at(epoch_ms);
    let day = format!("{:04}-{:02}-{:02}", t.year, t.month, t.day);
    let time = format!("{:02}.{:02}.{:02}", t.hour, t.minute, t.second);
    crate::i18n::trf("Clické %@ at %@", &[&day, &time])
}

/// Encodes and writes an export (PNG, or JPEG at `quality` 0–1, flattened on white).
pub fn write(image: &Bitmap, path: &Path, format: ExportFormat, quality: f64) -> Result<(), ExportError> {
    clicke_mac::imageio::write(image, format, quality, path).map_err(|_| ExportError::WriteFailed)
}

/// The format and JPEG quality the user last chose (`EditorExportFormat`, `EditorJPEGQuality`).
pub fn saved_format() -> (ExportFormat, f64) {
    let format = match clicke_mac::prefs::string("EditorExportFormat").as_deref() {
        Some("jpeg") => ExportFormat::Jpeg,
        _ => ExportFormat::Png,
    };
    let quality = clicke_mac::prefs::number("EditorJPEGQuality").unwrap_or(0.9).clamp(0.0, 1.0);
    (format, quality)
}

/// Remembers the JPEG quality (0–1) the user chose.
pub fn save_quality(quality: f64) { clicke_mac::prefs::set_number("EditorJPEGQuality", quality.clamp(0.0, 1.0)); }

pub fn save_format(format: ExportFormat) {
    clicke_mac::prefs::set_string("EditorExportFormat", if format == ExportFormat::Jpeg { "jpeg" } else { "png" });
}

/// The folder's name as Finder shows it, for "Saved to “Desktop”".
pub fn folder_display_name(path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);
    folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;

    use clicke_core::document::{LayerImage, Session};
    use clicke_core::style::{BackgroundType, EditorLook, Mockup};

    use crate::editor::scenes::DOCUMENTS;

    fn document(name: &str) -> Session { DOCUMENTS.iter().find(|(n, _)| *n == name).and_then(|(_, make)| make()).expect("scene document") }

    fn pixel(image: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width + x) * 4) as usize;
        image.rgba[at..at + 4].try_into().unwrap()
    }

    fn close(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool { a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance) }

    /// Writes a test render where `CLICKE_EXPORT_DIR` says (to look at it).
    fn keep(image: &Bitmap, name: &str) {
        if let Some(dir) = std::env::var_os("CLICKE_EXPORT_DIR") {
            let _ = write(image, &Path::new(&dir).join(format!("{name}.png")), ExportFormat::Png, 1.0);
        }
    }

    #[test]
    fn exports_at_the_documents_pixel_size() {
        let session = document("border");
        let geometry = session.doc.geometry();
        let image = export(&session.doc).expect("export");
        assert_eq!([image.width as f64, image.height as f64], geometry.pixel_size);
        assert_eq!(image.scale, geometry.pixel_scale);
        // The background color, exactly.
        assert!(close(pixel(&image, 2, 2), [0x1f, 0x4e, 0x5f, 255], 1), "{:?}", pixel(&image, 2, 2));
        keep(&image, "export-border");
    }

    #[test]
    fn exports_transparent_canvases_with_straight_alpha() {
        let rgba: Vec<u8> = [200u8, 100, 50, 128].repeat(400 * 300);
        let image = Arc::new(LayerImage::new(Bitmap::new(400, 300, 2.0, rgba).unwrap()));
        let mut look = EditorLook::default_look(false);
        look.canvas.background_type = BackgroundType::Transparent;
        look.layer.mockup = Mockup::None;
        look.layer.shadow.enabled = false;
        look.layer.corner_radius = 0.0;
        let session = Session::new(&look, vec![image]);
        let out = export(&session.doc).expect("export");
        assert_eq!(pixel(&out, 0, 0)[3], 0);
        let center = pixel(&out, out.width / 2, out.height / 2);
        assert!(close(center, [200, 100, 50, 128], 3), "{center:?}");
    }

    /// The editor's canvas (at 100 %, on a Retina screen) and the export are the same picture.
    #[test]
    fn previews_match_exports() {
        for (name, make) in DOCUMENTS {
            let Some(session) = make() else { continue };
            let exported = export(&session.doc).expect("export");
            let scale = session.doc.geometry().pixel_scale;
            let preview = render_preview(&session.doc, 1.0, scale).expect("preview");
            keep(&exported, &format!("export-{name}"));
            keep(&preview, &format!("preview-{name}"));
            assert_eq!((preview.width, preview.height), (exported.width, exported.height), "{name}");
            let total: u64 = preview.rgba.iter().zip(exported.rgba.iter()).map(|(a, b)| a.abs_diff(*b) as u64).sum();
            let mean = total as f64 / preview.rgba.len() as f64;
            eprintln!("{name}: mean difference {mean:.3}");
            assert!(mean < 2.0, "{name}: preview and export differ by {mean:.2} on average");
        }
    }

    #[test]
    fn unpremultiplies() {
        let mut px = vec![64, 32, 0, 128, 10, 10, 10, 0, 1, 2, 3, 255];
        unpremultiply(&mut px);
        assert_eq!(px, vec![128, 64, 0, 128, 0, 0, 0, 0, 1, 2, 3, 255]);
    }

    #[test]
    fn names_documents_like_captures() {
        let name = document_name(0);
        assert!(name.starts_with("Clické 19") && name.contains(" at "), "{name}");
        assert_eq!(folder_display_name(Path::new("/Users/me/Desktop/a.png")), "Desktop");
    }
}
