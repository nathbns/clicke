use super::*;
use crate::redact::region::{RedactionFill, RedactionToolSettings};

/// A `w × h` image: red on the left half, a black and white stripe pattern on the right.
fn image(w: u32, h: u32) -> Bitmap {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            if x < w / 2 {
                rgba.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                let on = (x + y) % 2 == 0;
                let v = if on { 255 } else { 0 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
    }
    Bitmap::new(w, h, 2.0, rgba).unwrap()
}

fn region(id: u64, rect: Rect, style: RedactionStyle) -> RedactionRegion {
    RedactionRegion::new(id, rect, RedactionToolSettings { style, ..RedactionToolSettings::default() })
}

fn is_uniform(image: &Bitmap, rect: [u32; 4], rgba: [u8; 4]) -> bool {
    (rect[1]..rect[1] + rect[3]).all(|y| (rect[0]..rect[0] + rect[2]).all(|x| image.pixel(x, y) == rgba))
}

#[test]
fn solid_regions_fill_and_leave_the_rest() {
    let source = image(200, 100);
    let token = region(1, Rect::new(110.0, 10.0, 60.0, 20.0), RedactionStyle::Solid);
    let out = redact(&source, &[token], 2.0).expect("a result");
    assert_eq!((out.width, out.height, out.scale), (200, 100, 2.0));
    assert!(is_uniform(&out, [110, 10, 60, 20], [0, 0, 0, 255]));
    assert!(is_uniform(&out, [0, 0, 100, 100], [255, 0, 0, 255]));
    assert_eq!(out.pixel(120, 40), source.pixel(120, 40));
}

#[test]
fn fills_have_their_color() {
    let source = image(40, 40);
    let mut gray = region(1, Rect::new(0.0, 0.0, 10.0, 10.0), RedactionStyle::Solid);
    gray.fill = RedactionFill::Gray;
    let mut white = region(2, Rect::new(20.0, 20.0, 10.0, 10.0), RedactionStyle::Solid);
    white.fill = RedactionFill::White;
    let out = redact(&source, &[gray, white], 1.0).expect("a result");
    assert!(is_uniform(&out, [0, 0, 10, 10], [140, 140, 140, 255]));
    assert!(is_uniform(&out, [20, 20, 10, 10], [255, 255, 255, 255]));
}

#[test]
fn pixelation_averages_blocks_aligned_with_the_corner() {
    let source = image(200, 100);
    // The stripes average to mid gray in each block.
    let mosaic = region(1, Rect::new(120.0, 20.0, 60.0, 60.0), RedactionStyle::Pixelate);
    let out = redact(&source, &[mosaic], 1.0).expect("a result");
    let block = block_size(&Rect::new(120.0, 20.0, 60.0, 60.0), 0.8, 1.0, 1.0);
    assert_eq!(block, 10.4);
    let first = out.pixel(120, 20);
    assert!((first[0] as i32 - 128).abs() <= 3, "{first:?}");
    // One color per block.
    assert_eq!(out.pixel(125, 25), first);
    assert_eq!(out.pixel(129, 29), first);
    // Outside: untouched.
    assert_eq!(out.pixel(119, 20), source.pixel(119, 20));
    assert_eq!(out.pixel(180, 20), source.pixel(180, 20));
}

#[test]
fn blur_smooths_inside_the_region_only() {
    let source = image(200, 100);
    let blur = region(1, Rect::new(120.0, 20.0, 60.0, 60.0), RedactionStyle::Blur);
    let out = redact(&source, &[blur], 1.0).expect("a result");
    let inside = out.pixel(150, 50);
    assert!((inside[0] as i32 - 128).abs() <= 4, "{inside:?}");
    assert_eq!(inside[3], 255);
    assert_eq!(out.pixel(119, 50), source.pixel(119, 50));
    assert_eq!(out.pixel(150, 19), source.pixel(150, 19));
}

#[test]
fn effects_never_sample_outside_their_region() {
    // A blur at the red/stripes border: only stripes inside, so no red leaks in.
    let source = image(200, 100);
    let blur = region(1, Rect::new(100.0, 0.0, 40.0, 100.0), RedactionStyle::Blur);
    let out = redact(&source, &[blur], 2.0).expect("a result");
    let edge = out.pixel(100, 50);
    assert!((edge[0] as i32 - edge[1] as i32).abs() <= 1, "no red: {edge:?}");
}

#[test]
fn solids_stay_on_top_of_effects() {
    let source = image(200, 100);
    let solid = region(1, Rect::new(120.0, 20.0, 20.0, 20.0), RedactionStyle::Solid);
    let blur = region(2, Rect::new(110.0, 10.0, 60.0, 60.0), RedactionStyle::Blur);
    let out = redact(&source, &[solid, blur], 1.0).expect("a result");
    assert!(is_uniform(&out, [120, 20, 20, 20], [0, 0, 0, 255]));
}

#[test]
fn transparent_pixels_dont_bleed_black() {
    let mut rgba = Vec::new();
    for _y in 0..20u32 {
        for x in 0..40u32 {
            if x < 20 { rgba.extend_from_slice(&[0, 0, 0, 0]) } else { rgba.extend_from_slice(&[255, 255, 255, 255]) }
        }
    }
    let source = Bitmap::new(40, 20, 1.0, rgba).unwrap();
    let blur = region(1, Rect::new(0.0, 0.0, 40.0, 20.0), RedactionStyle::Blur);
    let out = redact(&source, &[blur], 1.0).expect("a result");
    let px = out.pixel(18, 10);
    assert!(px[3] > 0 && px[3] < 255, "{px:?}");
    assert_eq!(&px[..3], &[255, 255, 255], "color of the opaque side only");
}

#[test]
fn regions_outside_the_image_are_skipped() {
    let source = image(50, 50);
    let outside = region(1, Rect::new(60.0, 60.0, 10.0, 10.0), RedactionStyle::Solid);
    assert_eq!(redact(&source, &[outside], 1.0).expect("a result"), source);
    assert_eq!(pixel_rect(&Rect::new(-5.5, 10.2, 20.0, 5.0), [50, 50]), Some([0, 10, 15, 6]));
    assert_eq!(pixel_rect(&Rect::new(10.0, 10.0, -4.0, 4.0), [50, 50]), Some([6, 10, 4, 4]));
    assert_eq!(pixel_rect(&Rect::new(49.5, 0.0, 10.0, 10.0), [50, 50]), Some([49, 0, 1, 10]));
    assert_eq!(pixel_rect(&Rect::new(0.0, 0.0, 0.0, 10.0), [50, 50]), None);
}

#[test]
fn effect_parameters_scale_with_density_and_size() {
    let text = Rect::new(0.0, 0.0, 300.0, 40.0);
    assert_eq!(block_size(&text, 0.0, 1.0, 1.0), 10.0);
    assert_eq!(block_size(&text, 1.0, 2.0, 1.0), 24.0);
    assert_eq!(block_size(&text, 1.0, 2.0, 0.5), 12.0);
    let large = Rect::new(0.0, 0.0, 2000.0, 2000.0);
    assert_eq!(block_size(&large, 1.0, 1.0, 1.0), 60.0);
    assert_eq!(blur_radius(&text, 0.0, 1.0, 1.0), 4.0);
    assert_eq!(blur_radius(&text, 1.0, 2.0, 1.0), 26.0);
    assert_eq!(blur_radius(&large, 1.0, 1.0, 1.0), 150.0);
    assert_eq!(blur_radius(&Rect::new(0.0, 0.0, 1.0, 1.0), 0.0, 0.1, 0.1), 1.0);
}

#[test]
fn working_copies_are_bounded_and_patches_map_back() {
    let source = image(400, 100);
    let copy = WorkingCopy::new(&source, 200, 2.0);
    assert_eq!(copy.size(), [200, 50]);
    assert_eq!(copy.scale, 0.5);
    let small = WorkingCopy::new(&source, 2560, 2.0);
    assert_eq!(small.scale, 1.0);

    let mosaic = region(7, Rect::new(220.0, 20.0, 101.0, 40.0), RedactionStyle::Pixelate);
    let key = PatchKey::of(&mosaic, &copy).unwrap();
    assert_eq!(key.rect, [110, 10, 51, 20]);
    assert!(PatchKey::of(&region(8, mosaic.rect, RedactionStyle::Solid), &copy).is_none());
    let patches = render_preview_patches(&[(7, key)], &copy);
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].id, 7);
    assert_eq!((patches[0].image.width, patches[0].image.height), (51, 20));
    assert_eq!(patches[0].source_rect, Rect::new(220.0, 20.0, 102.0, 40.0));
}

#[test]
fn gauss_boxes_are_odd() {
    for sigma in [0.5, 1.0, 4.0, 26.0, 300.0] {
        for size in boxes_for_gauss(sigma) {
            assert_eq!(size % 2, 1, "{sigma}");
        }
    }
}
