//! The macOS wallpapers for the templates (`MacWallpapers.swift`): the ones macOS installed on
//! this Mac, each with its main color, to pick the ones that go with a capture. They're read
//! where macOS keeps them, never copied (they're Apple's). The Mac finds and measures them
//! (`clicke_mac::wallpaper`); choosing is here.

use super::director::Mood;
use super::palette::{LookColor, ScreenshotPalette};

/// A wallpaper, measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub path: String,
    /// Its main color.
    pub color: LookColor,
    /// Its mean brightness (0…1).
    pub brightness: f64,
}

/// `count` wallpapers that go with `palette`, the closest in hue first, all different; `step`
/// moves to the next ones (other colors). The director's mood first, when enough have it.
pub fn matching(all: &[Candidate], palette: &ScreenshotPalette, count: usize, step: i64, mood: Option<Mood>) -> Vec<Candidate> {
    let moody: Vec<&Candidate> = all
        .iter()
        .filter(|c| match mood {
            Some(Mood::Dark) => c.brightness < 0.32,
            Some(Mood::Light) => c.brightness > 0.55,
            Some(Mood::Vivid) => c.color.saturation > 0.55 && c.brightness > 0.25,
            Some(Mood::Calm) => c.color.saturation < 0.45,
            None => true,
        })
        .collect();
    let candidates: Vec<&Candidate> = if moody.len() >= count { moody } else { all.iter().collect() };
    if candidates.is_empty() {
        return Vec::new();
    }
    let hue = palette.first().hue;
    let distance = |a: f64, b: f64| {
        let d = (a - b).abs();
        d.min(1.0 - d)
    };
    // Close in hue, or deep enough to carry any capture.
    let score = |c: &Candidate| distance(c.color.hue, hue) - if c.brightness < 0.3 { 0.08 } else { 0.0 };
    let mut ranked = candidates;
    ranked.sort_by(|a, b| score(a).total_cmp(&score(b)));
    let n = ranked.len() as i64;
    let start = (step * count as i64).rem_euclid(n.max(1)) as usize;
    (0..count.min(ranked.len())).map(|i| ranked[(start + i) % ranked.len()].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wallpaper(name: &str, hue: f64, saturation: f64, brightness: f64) -> Candidate {
        Candidate { path: name.to_owned(), color: LookColor::new(hue, saturation, brightness), brightness }
    }

    #[test]
    fn the_closest_hues_first_and_other_ones_at_the_next_step() {
        let all = [wallpaper("red", 0.0, 0.8, 0.6), wallpaper("blue", 0.62, 0.8, 0.6), wallpaper("green", 0.33, 0.8, 0.6), wallpaper("night", 0.75, 0.5, 0.1)];
        let palette = ScreenshotPalette { accents: vec![LookColor::new(0.6, 0.7, 0.8)], is_dark: false };
        let names = |list: Vec<Candidate>| list.into_iter().map(|c| c.path).collect::<Vec<_>>();
        assert_eq!(names(matching(&all, &palette, 2, 0, None)), ["blue", "night"]);
        assert_eq!(names(matching(&all, &palette, 2, 1, None)), ["green", "red"]);
        // Dark, when enough are.
        assert_eq!(names(matching(&all, &palette, 1, 0, Some(Mood::Dark))), ["night"]);
        assert!(matching(&[], &palette, 3, 0, None).is_empty());
    }
}
