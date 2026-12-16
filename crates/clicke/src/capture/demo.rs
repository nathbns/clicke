//! A made-up desktop for headless scenes (the selection over a frozen screen, the preview card):
//! a gradient wallpaper, a menu bar and two windows. Never a capture of the real screen.

use std::sync::OnceLock;

use clicke_core::image::Bitmap;
use clicke_core::selection::{DisplayGeometry, Rect, WindowCandidate};

/// The demo display: a 14-inch MacBook Pro's default resolution.
pub const DISPLAY: DisplayGeometry = DisplayGeometry { display_id: 1, frame: Rect::new(0.0, 0.0, 1512.0, 982.0), scale: 2.0 };

/// The demo windows, front to back (AppKit coordinates).
pub fn windows() -> Vec<WindowCandidate> {
    vec![
        WindowCandidate { window_id: 11, frame: Rect::new(930.0, 250.0, 460.0, 520.0), layer: 0, owner_pid: 101, owner_name: "Notes".into() },
        WindowCandidate { window_id: 12, frame: Rect::new(110.0, 170.0, 860.0, 600.0), layer: 0, owner_pid: 102, owner_name: "Safari".into() },
    ]
}

/// The desktop at 2x (drawn once).
pub fn desktop() -> Bitmap {
    static DESKTOP: OnceLock<Bitmap> = OnceLock::new();
    DESKTOP.get_or_init(draw).clone()
}

struct Canvas {
    width: usize,
    height: usize,
    scale: f64,
    rgb: Vec<[f32; 3]>,
}

impl Canvas {
    /// Blends `color` with `alpha` over the rounded rectangle `rect` (points, y down).
    fn rounded_rect(&mut self, rect: Rect, radius: f64, color: [f32; 3], alpha: f32) {
        let s = self.scale;
        let x0 = ((rect.x - 1.0) * s).max(0.0) as usize;
        let y0 = ((rect.y - 1.0) * s).max(0.0) as usize;
        let x1 = (((rect.max_x() + 1.0) * s) as usize).min(self.width);
        let y1 = (((rect.max_y() + 1.0) * s) as usize).min(self.height);
        let (cx, cy) = (rect.mid_x(), rect.mid_y());
        let (hw, hh) = (rect.width / 2.0 - radius, rect.height / 2.0 - radius);
        for y in y0..y1 {
            for x in x0..x1 {
                let px = (x as f64 + 0.5) / s;
                let py = (y as f64 + 0.5) / s;
                let qx = ((px - cx).abs() - hw).max(0.0);
                let qy = ((py - cy).abs() - hh).max(0.0);
                let outside = (qx * qx + qy * qy).sqrt() - radius;
                let coverage = (0.5 - outside * s).clamp(0.0, 1.0) as f32 * alpha;
                if coverage > 0.0 {
                    let pixel = &mut self.rgb[y * self.width + x];
                    for c in 0..3 {
                        pixel[c] = pixel[c] * (1.0 - coverage) + color[c] * coverage;
                    }
                }
            }
        }
    }

    /// A window: shadow, body, title bar, traffic lights and lines of "text".
    fn window(&mut self, frame: Rect, dark_content: bool) {
        for i in 0..6 {
            let spread = 4.0 + i as f64 * 4.0;
            self.rounded_rect(frame.inset(-spread, -spread).offset(0.0, 10.0), 12.0 + spread, [0.0; 3], 0.035);
        }
        let body = if dark_content { [0.16, 0.16, 0.17] } else { [0.97, 0.97, 0.97] };
        self.rounded_rect(frame, 12.0, body, 1.0);
        let bar = if dark_content { [0.22, 0.22, 0.23] } else { [0.90, 0.90, 0.91] };
        self.rounded_rect(Rect::new(frame.x, frame.y, frame.width, 30.0), 12.0, bar, 1.0);
        self.rounded_rect(Rect::new(frame.x, frame.y + 18.0, frame.width, 12.0), 0.0, bar, 1.0);
        for (i, color) in [[1.0, 0.37, 0.34], [1.0, 0.74, 0.18], [0.16, 0.79, 0.25]].into_iter().enumerate() {
            self.rounded_rect(Rect::new(frame.x + 13.0 + i as f64 * 20.0, frame.y + 9.0, 12.0, 12.0), 6.0, color, 1.0);
        }
        let ink = if dark_content { [0.45, 0.45, 0.47] } else { [0.78, 0.78, 0.80] };
        let mut y = frame.y + 58.0;
        let mut line = 0;
        while y + 10.0 < frame.max_y() - 24.0 {
            let width = (frame.width - 64.0) * [0.92, 0.78, 0.85, 0.6, 0.0][line % 5];
            if width > 0.0 {
                self.rounded_rect(Rect::new(frame.x + 32.0, y, width, 9.0), 4.5, ink, 1.0);
            }
            y += 22.0;
            line += 1;
        }
    }
}

fn draw() -> Bitmap {
    let scale = DISPLAY.scale;
    let (width, height) = ((DISPLAY.frame.width * scale) as usize, (DISPLAY.frame.height * scale) as usize);
    let mut rgb = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let t = (x as f32 / width as f32) * 0.6 + (y as f32 / height as f32) * 0.4;
            let a = [0.10, 0.20, 0.45];
            let b = [0.78, 0.42, 0.55];
            rgb.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]);
        }
    }
    let mut canvas = Canvas { width, height, scale, rgb };
    canvas.rounded_rect(Rect::new(0.0, 0.0, DISPLAY.frame.width, 24.0), 0.0, [1.0, 1.0, 1.0], 0.3);
    let primary = DISPLAY.frame.height;
    for (i, window) in windows().iter().enumerate().rev() {
        let local = Rect::new(window.frame.x, primary - window.frame.max_y(), window.frame.width, window.frame.height);
        canvas.window(local, i == 0);
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in &canvas.rgb {
        rgba.extend(pixel.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        rgba.push(255);
    }
    Bitmap::new(width as u32, height as u32, scale, rgba).unwrap_or_else(|| unreachable!("the buffer has the bitmap's size"))
}

/// A demo capture: the Safari window's area of the desktop.
pub fn capture() -> Bitmap {
    let desktop = desktop();
    let window = &windows()[1];
    let s = DISPLAY.scale;
    let y = DISPLAY.frame.height - window.frame.max_y();
    let rect = [(window.frame.x * s) as u32, (y * s) as u32, (window.frame.width * s) as u32, (window.frame.height * s) as u32];
    desktop.cropped(rect).unwrap_or(desktop)
}
