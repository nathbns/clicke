//! Text measured in a font with Core Text, as Annotate lays its texts out
//! (`AnnotationTextLayout.box`): the templates size their words' boxes with it. Fonts are the
//! system font at a weight, or a family by name ("Noteworthy"). Safe from any thread.

use objc2::rc::Retained;
use objc2_app_kit::{NSFont, NSFontWeight, NSFontWeightBlack, NSFontWeightBold, NSFontWeightHeavy, NSFontWeightLight, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold};
use objc2_core_foundation::{CFAttributedString, CFDictionary, CFNumber, CFString, CFType};
use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName, kCTKernAttributeName};
use objc2_foundation::NSString;

/// The font: `family` (`None`: the system font) at a CSS-like `weight` (400 regular … 800
/// heavy) and `size` points.
fn font(family: Option<&str>, weight: f64, size: f64) -> Retained<NSFont> {
    if let Some(family) = family {
        // A family's bold face is "<Family>-Bold" (Noteworthy-Bold); else its regular face.
        let names = if weight >= 650.0 { vec![format!("{family}-Bold"), family.to_owned()] } else { vec![family.to_owned()] };
        for name in names {
            if let Some(font) = NSFont::fontWithName_size(&NSString::from_str(&name), size) {
                return font;
            }
        }
    }
    NSFont::systemFontOfSize_weight(size, system_weight(weight))
}

fn system_weight(weight: f64) -> NSFontWeight {
    // SAFETY: the font weight constants are immutable statics AppKit exports.
    unsafe {
        match weight {
            w if w >= 850.0 => NSFontWeightBlack,
            w if w >= 750.0 => NSFontWeightHeavy,
            w if w >= 650.0 => NSFontWeightBold,
            w if w >= 550.0 => NSFontWeightSemibold,
            w if w >= 450.0 => NSFontWeightMedium,
            w if w >= 350.0 => NSFontWeightRegular,
            _ => NSFontWeightLight,
        }
    }
}

/// `font` as a Core Text font (toll-free bridged).
fn ct(font: &NSFont) -> &CTFont {
    // SAFETY: NSFont and CTFont are toll-free bridged: an NSFont pointer is a valid CTFontRef
    // for as long as the NSFont lives (the returned reference borrows it).
    unsafe { &*(font as *const NSFont as *const CTFont) }
}

/// The typographic width of one line of `text`, `kern` points after each letter, trailing
/// spaces left out.
pub fn line_width(text: &str, family: Option<&str>, weight: f64, size: f64, kern: f64) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let font = font(family, weight, size);
    let kern = CFNumber::new_f64(kern);
    // SAFETY: immutable static attribute names.
    let keys: [&CFString; 2] = unsafe { [kCTFontAttributeName, kCTKernAttributeName] };
    let values: [&CFType; 2] = [ct(&font).as_ref(), kern.as_ref()];
    let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
    // SAFETY: a CFString and a dictionary of Core Text attributes.
    let Some(string) = (unsafe { CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(attributes.as_opaque())) }) else { return 0.0 };
    // SAFETY: a valid attributed string.
    let line = unsafe { CTLine::with_attributed_string(&string) };
    // SAFETY: a valid line; null out-pointers are allowed.
    let (width, trailing) = unsafe { (line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()), line.trailing_whitespace_width()) };
    (width - trailing).max(0.0)
}

/// The font's line height: its ascent, descent and leading.
pub fn line_height(family: Option<&str>, weight: f64, size: f64) -> f64 {
    let font = font(family, weight, size);
    let font = ct(&font);
    // SAFETY: plain reads of a valid font's metrics.
    unsafe { font.ascent() + font.descent() + font.leading() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_lines_in_their_font() {
        let regular = line_width("Templates", None, 400.0, 20.0, 0.0);
        let heavy = line_width("Templates", None, 800.0, 20.0, 0.0);
        assert!(regular > 60.0 && heavy > regular, "{regular} {heavy}");
        // Letter spacing adds up; trailing spaces don't count.
        assert!(line_width("Templates", None, 400.0, 20.0, 2.0) > regular + 15.0);
        assert_eq!(line_width("Templates  ", None, 400.0, 20.0, 0.0), regular);
        // A family by name (Noteworthy ships with macOS), bold when asked.
        assert!(line_width("Look here", Some("Noteworthy"), 700.0, 20.0, 0.0) > 50.0);
        let height = line_height(None, 600.0, 20.0);
        assert!(height > 20.0 && height < 30.0, "{height}");
        assert_eq!(line_width("", None, 400.0, 20.0, 0.0), 0.0);
    }
}
