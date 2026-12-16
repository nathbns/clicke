//! Bitmaps passed between capture, the editor and export.

use std::sync::Arc;

/// An 8-bit sRGB RGBA bitmap, straight (not premultiplied) alpha, rows top to bottom, no
/// padding. `scale` is pixels per point (2 for a Retina capture), so the point size is
/// `width / scale × height / scale`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub rgba: Arc<[u8]>,
}

impl Bitmap {
    /// `None` when `rgba` isn't `width × height × 4` bytes or the size is empty.
    pub fn new(width: u32, height: u32, scale: f64, rgba: impl Into<Arc<[u8]>>) -> Option<Bitmap> {
        let rgba = rgba.into();
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        (width > 0 && height > 0 && rgba.len() == expected).then_some(Bitmap { width, height, scale: if scale > 0.0 { scale } else { 1.0 }, rgba })
    }

    /// Size in points.
    pub fn point_size(&self) -> [f64; 2] { [self.width as f64 / self.scale, self.height as f64 / self.scale] }

    /// The pixel at (x, y).
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y as usize) * (self.width as usize) + x as usize) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    /// The pixels inside `rect` = `[x, y, w, h]` (pixels), clamped to the bitmap.
    pub fn cropped(&self, rect: [u32; 4]) -> Option<Bitmap> {
        let x0 = rect[0].min(self.width);
        let y0 = rect[1].min(self.height);
        let x1 = rect[0].saturating_add(rect[2]).min(self.width);
        let y1 = rect[1].saturating_add(rect[3]).min(self.height);
        let (w, h) = (x1 - x0, y1 - y0);
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        for y in y0..y1 {
            let start = ((y as usize) * self.width as usize + x0 as usize) * 4;
            out.extend_from_slice(&self.rgba[start..start + w as usize * 4]);
        }
        Bitmap::new(w, h, self.scale, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_and_sizes() {
        let px: Vec<u8> = (0..4 * 4 * 4).map(|i| i as u8).collect();
        let b = Bitmap::new(4, 4, 2.0, px).unwrap();
        assert_eq!(b.point_size(), [2.0, 2.0]);
        let c = b.cropped([1, 1, 2, 10]).unwrap();
        assert_eq!((c.width, c.height), (2, 3));
        assert_eq!(c.pixel(0, 0), b.pixel(1, 1));
        assert!(Bitmap::new(2, 2, 1.0, vec![0u8; 3]).is_none());
    }
}
