//! Text annotations' fonts and shaping with Core Text (`AnnotationFonts.swift`, the shaping half
//! of `AnnotationText.swift`): the [`TextEngine`] the app installs at launch, which finds a
//! family's face at a weight (SF Pro when the family isn't on this Mac, a slanted upright face
//! when it has no italic), measures it and turns lines into glyph outlines; and the families the
//! font picker offers, with their names.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};
use std::sync::{Arc, Mutex, OnceLock};

use clicke_core::annotate::geometry::Point;
use clicke_core::annotate::text::{FontMetrics, FontRequest, PathOp, ShapedGlyph, ShapedLine, TextEngine};
use clicke_core::annotate::typography::{FontFamily, FontWeight, SystemDesign};
use objc2::rc::Retained;
use objc2_app_kit::{
    NSFont, NSFontDescriptor, NSFontDescriptorSystemDesignMonospaced, NSFontDescriptorSystemDesignRounded, NSFontDescriptorSystemDesignSerif,
};
use objc2_core_foundation::{CFArray, CFAttributedString, CFDictionary, CFIndex, CFNumber, CFRange, CFRetained, CFString, CFType, CGFloat, CGPoint, CGRect};
use objc2_core_graphics::{CGGlyph, CGPath, CGPathElement, CGPathElementType};
use objc2_core_text::{
    CTFont, CTFontDescriptor, CTFontManagerCopyAvailableFontFamilyNames, CTFontOrientation, CTFontSymbolicTraits, CTLine, CTRun,
    kCTFontAttributeName, kCTFontFamilyNameAttribute, kCTFontSymbolicTrait, kCTFontTraitsAttribute, kCTFontWeightTrait, kCTFontWidthTrait,
    kCTKernAttributeName,
};

/// The Core Text engine for `clicke_core::annotate::text::install`.
pub fn engine() -> Box<dyn TextEngine> { Box::new(CoreTextEngine) }

struct CoreTextEngine;

impl TextEngine for CoreTextEngine {
    fn metrics(&self, font: &FontRequest) -> FontMetrics {
        let face = face(&font.family, font.weight, font.italic);
        let ct = face.font(font.size);
        // SAFETY: a valid font; these getters only read it.
        unsafe {
            FontMetrics {
                ascent: ct.ascent(),
                descent: ct.descent(),
                leading: ct.leading(),
                x_height: ct.x_height(),
                cap_height: ct.cap_height(),
                underline_position: ct.underline_position(),
                underline_thickness: ct.underline_thickness(),
                slants_italic: face.slants_italic,
            }
        }
    }

    fn shape(&self, line: &str, font: &FontRequest, kern: f64) -> ShapedLine {
        let ct = face(&font.family, font.weight, font.italic).font(font.size);
        shape_line(line, &ct, kern)
    }

    fn available_weights(&self, family: &FontFamily) -> Vec<FontWeight> { available_weights(family) }
}

// MARK: - Faces

/// A face found for a family, a weight and a slant.
#[derive(Clone)]
struct Face {
    descriptor: Descriptor,
    /// An italic was asked for and the family has none at this weight: the layout slants the
    /// upright face.
    slants_italic: bool,
}

/// A font descriptor shared between threads.
#[derive(Clone)]
struct Descriptor(CFRetained<CTFontDescriptor>);

// SAFETY: `CTFontDescriptor` is immutable and documented thread-safe.
unsafe impl Send for Descriptor {}
// SAFETY: as above.
unsafe impl Sync for Descriptor {}

impl Face {
    fn font(&self, size: f64) -> CFRetained<CTFont> {
        // SAFETY: a valid descriptor, no matrix.
        unsafe { CTFont::with_font_descriptor(&self.descriptor.0, size.max(1.0), null()) }
    }
}

/// One font of an installed family.
#[derive(Clone)]
struct Member {
    descriptor: Descriptor,
    weight: f64,
    /// 0 for normal width; condensed faces are negative.
    width: f64,
    is_italic: bool,
}

type FaceKey = (String, FontWeight, bool);

fn faces() -> &'static Mutex<HashMap<FaceKey, Face>> {
    static FACES: OnceLock<Mutex<HashMap<FaceKey, Face>>> = OnceLock::new();
    FACES.get_or_init(Default::default)
}

fn family_members() -> &'static Mutex<HashMap<String, Arc<Vec<Member>>>> {
    static MEMBERS: OnceLock<Mutex<HashMap<String, Arc<Vec<Member>>>>> = OnceLock::new();
    MEMBERS.get_or_init(Default::default)
}

/// The face of `family` closest to `weight` and `italic` (kept once found).
fn face(family: &FontFamily, weight: FontWeight, italic: bool) -> Face {
    let key = (family.raw().to_string(), weight, italic);
    if let Some(face) = faces().lock().ok().and_then(|f| f.get(&key).cloned()) {
        return face;
    }
    let face = make_face(family, weight, italic);
    if let Ok(mut f) = faces().lock() {
        f.insert(key, face.clone());
    }
    face
}

fn make_face(family: &FontFamily, weight: FontWeight, italic: bool) -> Face {
    if let Some(design) = family.system_design() {
        return system_face(design, weight, italic);
    }
    let members = members(family.raw());
    // Normal width first (Futura's condensed faces are for a condensed look), then the nearest
    // weight, italic when asked.
    let score = |m: &Member| (m.weight - weight.value()).abs() + m.width.abs() * 2.0 + if m.is_italic == italic { 0.0 } else { 0.35 };
    match members.iter().min_by(|a, b| score(a).total_cmp(&score(b))) {
        Some(best) => Face { descriptor: best.descriptor.clone(), slants_italic: italic && !best.is_italic },
        None => system_face(SystemDesign::Standard, weight, italic),
    }
}

/// SF Pro, SF Pro Rounded, New York or SF Mono, whose descriptors keep the system's optical
/// sizes at any size.
fn system_face(design: SystemDesign, weight: FontWeight, italic: bool) -> Face {
    let ns_weight: CGFloat = weight.value();
    let base = match design {
        SystemDesign::Monospaced => NSFont::monospacedSystemFontOfSize_weight(12.0, ns_weight),
        _ => NSFont::systemFontOfSize_weight(12.0, ns_weight),
    };
    let mut descriptor: Retained<NSFontDescriptor> = base.fontDescriptor();
    let designed = match design {
        // SAFETY: immutable static design names.
        SystemDesign::Rounded => descriptor.fontDescriptorWithDesign(unsafe { NSFontDescriptorSystemDesignRounded }),
        // SAFETY: as above.
        SystemDesign::Serif => descriptor.fontDescriptorWithDesign(unsafe { NSFontDescriptorSystemDesignSerif }),
        // SAFETY: as above.
        SystemDesign::Monospaced => descriptor.fontDescriptorWithDesign(unsafe { NSFontDescriptorSystemDesignMonospaced }),
        SystemDesign::Standard => None,
    };
    if let Some(designed) = designed {
        descriptor = designed;
    }
    let upright = ct_descriptor(&descriptor);
    if !italic {
        return Face { descriptor: Descriptor(upright), slants_italic: false };
    }
    // A real italic of the same design and weight (some weights have none: their italic comes
    // back lighter, upright, or of another design).
    // SAFETY: a valid descriptor; the traits are Core Text's own.
    let candidate = unsafe { upright.copy_with_symbolic_traits(CTFontSymbolicTraits::ItalicTrait, CTFontSymbolicTraits::ItalicTrait) };
    if let Some(candidate) = candidate {
        // SAFETY: valid descriptors, no matrix.
        let (a, b) = unsafe { (CTFont::with_font_descriptor(&upright, 12.0, null()), CTFont::with_font_descriptor(&candidate, 12.0, null())) };
        // SAFETY: valid fonts.
        let same_family = unsafe { a.family_name().to_string() == b.family_name().to_string() };
        // SAFETY: as above.
        let is_italic = unsafe { b.symbolic_traits() }.contains(CTFontSymbolicTraits::ItalicTrait);
        if is_italic && same_family && (weight_trait(&a) - weight_trait(&b)).abs() < 0.12 {
            return Face { descriptor: Descriptor(candidate), slants_italic: false };
        }
    }
    Face { descriptor: Descriptor(upright), slants_italic: true }
}

/// An AppKit font descriptor as Core Text's (the two are toll-free bridged).
fn ct_descriptor(descriptor: &NSFontDescriptor) -> CFRetained<CTFontDescriptor> {
    let pointer = NonNull::from(descriptor).cast::<CTFontDescriptor>();
    // SAFETY: `NSFontDescriptor` and `CTFontDescriptor` are toll-free bridged; retaining keeps
    // it alive past `descriptor`.
    unsafe { CFRetained::retain(pointer) }
}

fn weight_trait(font: &CTFont) -> f64 {
    // SAFETY: a valid font; the traits dictionary maps CFStrings to CF values.
    let traits = unsafe { font.traits() };
    // SAFETY: Core Text's traits dictionary has CFString keys.
    let traits = unsafe { traits.cast_unchecked::<CFString, CFType>() };
    // SAFETY: an immutable static key.
    number(traits.get(unsafe { kCTFontWeightTrait }).as_deref())
}

fn number(value: Option<&CFType>) -> f64 { value.and_then(|v| v.downcast_ref::<CFNumber>()).and_then(|n| n.as_f64()).unwrap_or(0.0) }

/// The fonts of an installed family (none when it isn't installed).
fn members(family: &str) -> Arc<Vec<Member>> {
    if let Some(cached) = family_members().lock().ok().and_then(|m| m.get(family).cloned()) {
        return cached;
    }
    let members = Arc::new(find_members(family));
    if let Ok(mut m) = family_members().lock() {
        m.insert(family.to_string(), members.clone());
    }
    members
}

fn find_members(family: &str) -> Vec<Member> {
    let name = CFString::from_str(family);
    // SAFETY: an immutable static attribute name.
    let key: &CFString = unsafe { kCTFontFamilyNameAttribute };
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&[key], &[name.as_ref()]);
    // SAFETY: a dictionary of Core Text descriptor attributes.
    let query = unsafe { CTFontDescriptor::with_attributes(attributes.as_opaque()) };
    // SAFETY: a valid descriptor; no mandatory attributes (substitutes are filtered below).
    let Some(matches) = (unsafe { query.matching_font_descriptors(None) }) else { return Vec::new() };
    // SAFETY: the array holds font descriptors.
    let matches = unsafe { matches.cast_unchecked::<CTFontDescriptor>() };
    matches
        .iter()
        .filter_map(|descriptor| {
            // Only the family itself, never a substitute.
            // SAFETY: a valid descriptor and attribute name.
            let found = unsafe { descriptor.attribute(kCTFontFamilyNameAttribute) }?;
            let found = found.downcast_ref::<CFString>()?.to_string();
            if !found.eq_ignore_ascii_case(family) {
                return None;
            }
            // SAFETY: as above.
            let traits = unsafe { descriptor.attribute(kCTFontTraitsAttribute) };
            let traits = traits.as_deref().and_then(|t| t.downcast_ref::<CFDictionary>());
            // SAFETY: the traits dictionary has CFString keys.
            let traits = traits.map(|t| unsafe { t.cast_unchecked::<CFString, CFType>() });
            // SAFETY: immutable static keys.
            let get = |key: &CFString| number(traits.and_then(|t| t.get(key)).as_deref());
            // SAFETY: as above.
            let (weight, width, symbolic) = unsafe { (get(kCTFontWeightTrait), get(kCTFontWidthTrait), get(kCTFontSymbolicTrait)) };
            let is_italic = (symbolic as i64 as u32) & CTFontSymbolicTraits::ItalicTrait.0 != 0;
            Some(Member { descriptor: Descriptor(descriptor), weight, width, is_italic })
        })
        .collect()
}

// MARK: - Families

/// Whether the family can be drawn on this Mac (the system's designs always can).
pub fn is_installed(family: &FontFamily) -> bool { family.system_design().is_some() || !members(family.raw()).is_empty() }

/// The weights the family has, lightest first.
pub fn available_weights(family: &FontFamily) -> Vec<FontWeight> {
    let mut weights: Vec<FontWeight> = if let Some(design) = family.system_design() {
        // One weight per distinct face.
        let mut seen: HashMap<String, FontWeight> = HashMap::new();
        for weight in FontWeight::ALL {
            let font = system_face(design, weight, false).font(12.0);
            // SAFETY: a valid font.
            let name = unsafe { font.post_script_name() }.to_string();
            let actual = FontWeight::nearest(weight_trait(&font));
            if let Some(existing) = seen.get(&name)
                && (existing.value() - actual.value()).abs() <= (weight.value() - actual.value()).abs()
            {
                continue;
            }
            seen.insert(name, weight);
        }
        seen.into_values().collect()
    } else {
        let members = members(family.raw());
        if members.is_empty() {
            return FontWeight::ALL.to_vec();
        }
        let normal: Vec<&Member> = members.iter().filter(|m| m.width.abs() < 0.1).collect();
        let pool: Vec<&Member> = if normal.is_empty() { members.iter().collect() } else { normal };
        pool.iter().map(|m| FontWeight::nearest(m.weight)).collect()
    };
    weights.sort();
    weights.dedup();
    weights
}

/// The family's name, as Font Book shows it.
pub fn display_name(family: &FontFamily) -> String {
    match family.system_design() {
        Some(SystemDesign::Standard) => "SF Pro".into(),
        Some(SystemDesign::Rounded) => "SF Pro Rounded".into(),
        Some(SystemDesign::Serif) => "New York".into(),
        Some(SystemDesign::Monospaced) => "SF Mono".into(),
        None => {
            let members = members(family.raw());
            let localized = members.first().and_then(|m| {
                // SAFETY: a valid descriptor and attribute name; no language out-pointer.
                let value = unsafe { m.descriptor.0.localized_attribute(kCTFontFamilyNameAttribute, null_mut()) }?;
                value.downcast_ref::<CFString>().map(|s| s.to_string())
            });
            localized.unwrap_or_else(|| family.raw().to_string())
        }
    }
}

/// The curated families on this Mac (the system's designs, then classics that ship with
/// macOS).
pub fn curated_families() -> Vec<FontFamily> { FontFamily::curated().into_iter().filter(is_installed).collect() }

/// Every family installed on this Mac, by name (the hidden system families excluded).
pub fn installed_families() -> Vec<FontFamily> {
    // SAFETY: returns an array of CFStrings.
    let names = unsafe { CTFontManagerCopyAvailableFontFamilyNames() };
    // SAFETY: as above.
    let names = unsafe { names.cast_unchecked::<CFString>() };
    let mut families: Vec<(String, FontFamily)> = names
        .iter()
        .map(|n| n.to_string())
        .filter(|n| !n.starts_with('.'))
        .map(|n| {
            let family = FontFamily::new(n);
            (display_name(&family).to_lowercase(), family)
        })
        .collect();
    families.sort_by(|a, b| a.0.cmp(&b.0));
    families.dedup_by(|a, b| a.1 == b.1);
    families.into_iter().map(|(_, f)| f).collect()
}

/// Whether the family's font can write `sample` (symbol fonts can't: their names are shown in
/// SF Pro).
pub fn can_write(sample: &str, family: &FontFamily) -> bool {
    if family.system_design().is_some() {
        return true;
    }
    let font = face(family, FontWeight::Regular, false).font(13.0);
    let mut characters: Vec<u16> = sample.encode_utf16().collect();
    if characters.is_empty() {
        return true;
    }
    let mut glyphs: Vec<CGGlyph> = vec![0; characters.len()];
    let count = characters.len() as CFIndex;
    // SAFETY: both buffers hold `count` elements.
    unsafe {
        font.glyphs_for_characters(NonNull::new_unchecked(characters.as_mut_ptr()), NonNull::new_unchecked(glyphs.as_mut_ptr()), count)
    }
}

// MARK: - Shaping

fn shape_line(text: &str, font: &CTFont, kern: f64) -> ShapedLine {
    // SAFETY: immutable static attribute names.
    let (font_key, kern_key): (&CFString, &CFString) = unsafe { (kCTFontAttributeName, kCTKernAttributeName) };
    let kern_value = CFNumber::new_f64(kern);
    let font_value: &CFType = font.as_ref();
    let attributes = if kern != 0.0 {
        CFDictionary::<CFString, CFType>::from_slices(&[font_key, kern_key], &[font_value, kern_value.as_ref()])
    } else {
        CFDictionary::<CFString, CFType>::from_slices(&[font_key], &[font_value])
    };
    let string = CFString::from_str(text);
    // SAFETY: a CFString and a dictionary of Core Text attributes.
    let Some(attributed) = (unsafe { CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque())) }) else {
        return ShapedLine::default();
    };
    // SAFETY: a valid attributed string.
    let line = unsafe { CTLine::with_attributed_string(&attributed) };
    // SAFETY: a valid line; null out-pointers are allowed.
    let width = unsafe { line.typographic_bounds(null_mut(), null_mut(), null_mut()) };
    // SAFETY: a valid line.
    let trailing_whitespace = unsafe { line.trailing_whitespace_width() };
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut glyphs = Vec::new();
    // SAFETY: a valid line; its runs are CTRuns.
    let runs = unsafe { line.glyph_runs() };
    // SAFETY: as above.
    let runs: &CFArray<CTRun> = unsafe { runs.cast_unchecked::<CTRun>() };
    for run in runs.iter() {
        shape_run(&run, font, &utf16, &mut glyphs);
    }
    ShapedLine { width, trailing_whitespace, glyphs }
}

fn shape_run(run: &CTRun, font: &CTFont, utf16: &[u16], out: &mut Vec<ShapedGlyph>) {
    // SAFETY: a valid run.
    let count = unsafe { run.glyph_count() };
    if count <= 0 {
        return;
    }
    let n = count as usize;
    let mut ids: Vec<CGGlyph> = vec![0; n];
    let mut positions: Vec<CGPoint> = vec![CGPoint::new(0.0, 0.0); n];
    let mut indices: Vec<CFIndex> = vec![0; n];
    let all = CFRange::new(0, count);
    // SAFETY: each buffer holds `count` elements.
    unsafe {
        run.glyphs(all, NonNull::new_unchecked(ids.as_mut_ptr()));
        run.positions(all, NonNull::new_unchecked(positions.as_mut_ptr()));
        run.string_indices(all, NonNull::new_unchecked(indices.as_mut_ptr()));
    }
    // SAFETY: a valid run; its attributes have CFString keys.
    let attributes = unsafe { run.attributes() };
    // SAFETY: as above.
    let attributes = unsafe { attributes.cast_unchecked::<CFString, CFType>() };
    // SAFETY: an immutable static key.
    let run_font = attributes.get(unsafe { kCTFontAttributeName }).and_then(|f| f.downcast::<CTFont>().ok());
    let run_font: &CTFont = run_font.as_deref().unwrap_or(font);
    // SAFETY: a valid run.
    let run_end = unsafe { run.string_range() };
    let run_end = (run_end.location + run_end.length) as usize;
    for i in 0..n {
        let (glyph, position) = (ids[i], positions[i]);
        // SAFETY: a valid font and glyph, no matrix.
        if let Some(outline) = unsafe { run_font.path_for_glyph(glyph, null()) } {
            out.push(ShapedGlyph::Outline { x: position.x, y: position.y, path: path_ops(&outline).into() });
        } else if !is_blank(glyph, run_font) {
            let start = (indices[i].max(0) as usize).min(utf16.len());
            let end = indices.get(i + 1).map_or(run_end, |e| (*e).max(0) as usize).clamp(start, utf16.len());
            let text = String::from_utf16_lossy(&utf16[start..end.max(start)]);
            // SAFETY: a valid font.
            let size = unsafe { run_font.size() };
            out.push(ShapedGlyph::Bitmap { x: position.x, y: position.y, text, size });
        }
    }
}

/// Spaces have no outline and draw nothing.
fn is_blank(glyph: CGGlyph, font: &CTFont) -> bool {
    let mut glyph = glyph;
    let mut rect = CGRect::default();
    // SAFETY: one glyph, one rect.
    unsafe { font.bounding_rects_for_glyphs(CTFontOrientation::Default, NonNull::from(&mut glyph), &mut rect, 1) };
    rect.size.width <= 0.0 || rect.size.height <= 0.0
}

/// A glyph's outline as path steps (glyph space, y up).
fn path_ops(path: &CGPath) -> Vec<PathOp> {
    let mut ops: Vec<PathOp> = Vec::new();
    unsafe extern "C-unwind" fn collect(info: *mut c_void, element: NonNull<CGPathElement>) {
        // SAFETY: `info` is the `Vec<PathOp>` passed to `CGPath::apply` below, alive for the call.
        let ops = unsafe { &mut *info.cast::<Vec<PathOp>>() };
        // SAFETY: Core Graphics passes a valid element for the call's duration.
        let element = unsafe { element.as_ref() };
        let point = |i: usize| {
            // SAFETY: each element type has the number of points read here.
            let p = unsafe { *element.points.as_ptr().add(i) };
            Point::new(p.x, p.y)
        };
        match element.r#type {
            CGPathElementType::MoveToPoint => ops.push(PathOp::Move(point(0))),
            CGPathElementType::AddLineToPoint => ops.push(PathOp::Line(point(0))),
            CGPathElementType::AddQuadCurveToPoint => ops.push(PathOp::Quad(point(0), point(1))),
            CGPathElementType::AddCurveToPoint => ops.push(PathOp::Cubic(point(0), point(1), point(2))),
            CGPathElementType::CloseSubpath => ops.push(PathOp::Close),
            _ => {}
        }
    }
    // SAFETY: `collect` only touches `ops` through `info` during the call.
    unsafe { CGPath::apply(Some(path), (&mut ops as *mut Vec<PathOp>).cast(), Some(collect)) };
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(family: FontFamily, weight: FontWeight, italic: bool) -> FontRequest { FontRequest { family, weight, italic, size: 24.0 } }

    #[test]
    fn system_fonts_shape_into_outlines() {
        let engine = CoreTextEngine;
        let font = request(FontFamily::system(), FontWeight::Bold, false);
        let metrics = engine.metrics(&font);
        assert!(metrics.ascent > 15.0 && metrics.descent > 3.0, "{metrics:?}");
        let line = engine.shape("Hi there ", &font, 0.0);
        assert!(line.width > 60.0 && line.trailing_whitespace > 2.0, "{line:?}");
        let outlines = line.glyphs.iter().filter(|g| matches!(g, ShapedGlyph::Outline { .. })).count();
        assert_eq!(outlines, 7);
        // Letter spacing widens the line.
        assert!(engine.shape("Hi there", &font, 4.0).width > engine.shape("Hi there", &font, 0.0).width + 20.0);
    }

    #[test]
    fn emoji_are_drawn_as_text() {
        let line = CoreTextEngine.shape("A😀", &request(FontFamily::system(), FontWeight::Regular, false), 0.0);
        assert!(line.glyphs.iter().any(|g| matches!(g, ShapedGlyph::Bitmap { text, .. } if text == "😀")), "{line:?}");
    }

    #[test]
    fn missing_families_fall_back_and_italics_are_found() {
        assert!(!is_installed(&FontFamily::new("No Such Family 123")));
        assert!(is_installed(&FontFamily::system_rounded()));
        let fallback = CoreTextEngine.metrics(&request(FontFamily::new("No Such Family 123"), FontWeight::Regular, false));
        assert!(fallback.ascent > 15.0);
        // SF Pro has italics; Marker Felt doesn't (when installed).
        assert!(!CoreTextEngine.metrics(&request(FontFamily::system(), FontWeight::Regular, true)).slants_italic);
        if is_installed(&FontFamily::new("Marker Felt")) {
            assert!(CoreTextEngine.metrics(&request(FontFamily::new("Marker Felt"), FontWeight::Regular, true)).slants_italic);
        }
        assert_eq!(display_name(&FontFamily::system_serif()), "New York");
        assert!(available_weights(&FontFamily::system()).len() >= 6);
        assert!(curated_families().len() >= 4);
        assert!(installed_families().iter().all(|f| !f.raw().starts_with('.')));
        assert!(can_write("Aa", &FontFamily::new("Helvetica")));
    }
}
