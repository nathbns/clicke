//! Background images that live on this Mac: the user's desktop picture, the wallpapers that come
//! with macOS, and decoding any of them at the size a canvas needs (`DesktopWallpaper.swift`,
//! `SystemWallpapers.swift`, the background half of `ImageLoadingService.swift`).
//!
//! Clické never copies nor bundles these pictures (they're Apple's or the user's): a style that
//! uses one remembers its path, and the image is read where it is.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use clicke_core::image::Bitmap;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWorkspace};
use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType, CFPropertyListCreateWithData};
use objc2_image_io::{
    CGImageMetadataTag, CGImageSource, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize,
};
use objc2_uniform_type_identifiers::{UTType, UTTypeImage};

use crate::imageio;

// MARK: - Desktop picture

/// What the Desktop Wallpaper tile can show without asking macOS for folder access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    /// A readable image.
    Available(PathBuf),
    /// An image in a folder macOS protects (Desktop, Documents, Downloads, iCloud Drive, other
    /// apps' containers, external volumes): reading it may show a permission prompt, so it's
    /// only read once the user picks the tile.
    Protected(PathBuf),
    /// A video or dynamic wallpaper without a still image, a folder, or a missing file.
    Unavailable,
}

/// The desktop picture of the screen under the pointer, as set in System Settings (main thread).
fn current_desktop_picture(mtm: MainThreadMarker) -> Option<PathBuf> {
    let pointer = NSEvent::mouseLocation();
    let screens = NSScreen::screens(mtm);
    let under_pointer = screens.iter().find(|s| {
        let f = s.frame();
        pointer.x >= f.origin.x && pointer.x < f.origin.x + f.size.width && pointer.y >= f.origin.y && pointer.y < f.origin.y + f.size.height
    });
    let screen = under_pointer.or_else(|| NSScreen::mainScreen(mtm)).or_else(|| screens.iter().next())?;
    let url = NSWorkspace::sharedWorkspace().desktopImageURLForScreen(&screen)?;
    url.path().map(|p| PathBuf::from(p.to_string()))
}

/// The image file of the current desktop picture, or `None` if it can't be used. May read a
/// file in a protected folder: only call it after a user action (or when the style asks for it).
/// Main thread only (`None` elsewhere).
pub fn desktop_picture() -> Option<PathBuf> {
    let mtm = MainThreadMarker::new()?;
    current_desktop_picture(mtm).and_then(|p| usable_image(&p, true, &default_asset_folders()))
}

/// What the tile can show right now, without reading files in protected folders. Main thread.
pub fn availability() -> Availability {
    let Some(mtm) = MainThreadMarker::new() else { return Availability::Unavailable };
    match current_desktop_picture(mtm).and_then(|p| usable_image(&p, false, &default_asset_folders())) {
        Some(path) if is_in_protected_folder(&path) => Availability::Protected(path),
        Some(path) => Availability::Available(path),
        None => Availability::Unavailable,
    }
}

/// The still image to use for a desktop picture, or `None` if there's none.
///
/// - System wallpapers are `.madesktop` descriptions: their full-size image is the one macOS
///   downloaded, if any (the description's thumbnail is far too small for a background).
/// - Dynamic HEIC files are fine: [`load_background`] picks their light or dark image.
/// - Folders (rotating pictures) and videos aren't usable.
pub fn usable_image(path: &Path, reads_protected_files: bool, asset_folders: &[PathBuf]) -> Option<PathBuf> {
    let mut candidate = path.to_path_buf();
    if extension(path) == "madesktop" {
        let description = WallpaperDescription::read(path)?;
        candidate = downloaded_images(asset_folders, Some(&HashSet::from([description.asset_id.clone()]))).remove(&description.asset_id)?;
    }
    if !is_image_extension(&candidate) {
        return None;
    }
    if is_in_protected_folder(&candidate) && !reads_protected_files {
        return Some(candidate);
    }
    let meta = std::fs::metadata(&candidate).ok()?;
    (meta.is_file() && std::fs::File::open(&candidate).is_ok()).then_some(candidate)
}

/// Where macOS keeps the wallpapers it downloads.
pub fn default_asset_folders() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("/System/Library/AssetsV2/com_apple_MobileAsset_DesktopPicture")];
    if let Some(home) = std::env::var_os("HOME") {
        folders.push(PathBuf::from(home).join("Library/Application Support/com.apple.mobileAssetDesktop"));
    }
    folders
}

/// The images macOS downloaded for its wallpaper descriptions, by asset identifier (the image's
/// base name). The first folder wins when several have the same asset.
pub fn downloaded_images(asset_folders: &[PathBuf], asset_ids: Option<&HashSet<String>>) -> HashMap<String, PathBuf> {
    let mut images = HashMap::new();
    for folder in asset_folders {
        let mut pending = vec![folder.clone()];
        while let Some(dir) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            entries.sort();
            for path in entries {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if name.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    // Packages (bundles) are files to the user: don't look inside.
                    if path.extension().is_none() {
                        pending.push(path);
                    }
                    continue;
                }
                let Some(asset_id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
                if images.contains_key(&asset_id) || asset_ids.is_some_and(|ids| !ids.contains(&asset_id)) || !is_image_extension(&path) {
                    continue;
                }
                images.insert(asset_id, path);
            }
        }
    }
    images
}

/// Whether macOS asks the user before an app reads files at `path`.
pub fn is_in_protected_folder(path: &Path) -> bool {
    let path = path.to_string_lossy();
    if path.starts_with("/Volumes/") {
        return true;
    }
    let Some(home) = std::env::var_os("HOME") else { return false };
    let home = home.to_string_lossy().trim_end_matches('/').to_string();
    ["Desktop", "Documents", "Downloads", "Library/Mobile Documents", "Library/CloudStorage", "Library/Containers", "Library/Group Containers"]
        .iter()
        .any(|folder| path.starts_with(&format!("{home}/{folder}/")))
}

/// A `.madesktop` file: the property list macOS installs for each of its wallpapers, whose image
/// is downloaded on demand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallpaperDescription {
    /// The downloaded image's base name.
    pub asset_id: String,
    /// A small picture of the wallpaper, always installed.
    pub thumbnail: Option<PathBuf>,
}

impl WallpaperDescription {
    pub fn read(path: &Path) -> Option<WallpaperDescription> {
        let plist = read_plist(&std::fs::read(path).ok()?)?;
        let dict = as_dict(&plist)?;
        let asset_id = dict_string(dict, "mobileAssetID").filter(|s| !s.is_empty())?;
        Some(WallpaperDescription { asset_id, thumbnail: dict_string(dict, "thumbnailPath").map(PathBuf::from) })
    }
}

// MARK: - System wallpapers

/// A wallpaper that comes with macOS.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SystemWallpaper {
    /// The file's name, as macOS shows it.
    pub name: String,
    /// The full-resolution image, used as the background.
    pub image: PathBuf,
    /// A small picture for the grid tile, if macOS has one.
    pub thumbnail: Option<PathBuf>,
}

/// Where to look (the standard places, or test folders).
#[derive(Clone, Debug)]
pub struct Locations {
    /// Folders of pictures and `.madesktop` descriptions.
    pub picture_folders: Vec<PathBuf>,
    /// Where macOS keeps the images it downloaded for the descriptions.
    pub asset_folders: Vec<PathBuf>,
    /// Folders of app extensions, some of which are wallpapers.
    pub extension_folders: Vec<PathBuf>,
}

impl Locations {
    pub fn standard() -> Locations {
        Locations {
            picture_folders: vec![PathBuf::from("/System/Library/Desktop Pictures"), PathBuf::from("/Library/Desktop Pictures")],
            asset_folders: default_asset_folders(),
            extension_folders: vec![PathBuf::from("/System/Library/ExtensionKit/Extensions")],
        }
    }

    fn all_folders(&self) -> impl Iterator<Item = &PathBuf> { self.picture_folders.iter().chain(&self.asset_folders).chain(&self.extension_folders) }
}

/// Smallest long side, in pixels, of an extension's image that counts as a wallpaper.
pub const MINIMUM_EXTENSION_IMAGE_SIZE: u32 = 2048;

/// The usable wallpapers, newest macOS first, then in the order System Settings shows them.
/// Names are unique (the first one found wins). Reads a few small files: call it off the UI thread.
pub fn discover(locations: &Locations) -> Vec<SystemWallpaper> {
    let mut downloads: Option<HashMap<String, PathBuf>> = None;
    let mut found = extension_stills(&locations.extension_folders);
    for folder in &locations.picture_folders {
        found.extend(pictures(folder, &mut || downloads.get_or_insert_with(|| downloaded_images(&locations.asset_folders, None)).clone()));
    }
    let mut names = HashSet::new();
    found.retain(|w| names.insert(w.name.to_lowercase()));
    found
}

/// Whether `path` is in one of the places macOS installs its wallpapers.
pub fn is_system_wallpaper(path: &Path, locations: &Locations) -> bool { locations.all_folders().any(|f| path.starts_with(f) && path != f) }

/// The wallpapers of a Desktop Pictures folder, in the order of its `.orderedPictures.plist` (if
/// any), then by name.
fn pictures(folder: &Path, downloaded: &mut dyn FnMut() -> HashMap<String, PathBuf>) -> Vec<SystemWallpaper> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let thumbnails = folder.join(".thumbnails");
    let mut items: Vec<(String, SystemWallpaper)> = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if file_name.starts_with('.') {
            continue;
        }
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let tile = existing(thumbnails.join(format!("{name}.heic")));
        if extension(&path) == "madesktop" {
            let Some(description) = WallpaperDescription::read(&path) else { continue };
            let Some(image) = downloaded().get(&description.asset_id).cloned() else { continue };
            let thumbnail = description.thumbnail.and_then(existing).or(tile);
            items.push((file_name, SystemWallpaper { name, image, thumbnail }));
        } else if is_image_file(&path) {
            items.push((file_name, SystemWallpaper { name, image: path, thumbnail: tile }));
        }
    }
    // Wallpapers in their own hidden folder, next to their videos and thumbnails.
    if let Ok(bundles) = std::fs::read_dir(folder.join(".wallpapers")) {
        for bundle in bundles.flatten().map(|e| e.path()) {
            let name = bundle.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let Ok(files) = std::fs::read_dir(&bundle) else { continue };
            let mut files: Vec<String> = files.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            files.sort();
            let Some(still) = files.iter().find(|f| !f.to_lowercase().contains("thumbnail") && is_image_file(&bundle.join(f))) else { continue };
            let thumbnail = [format!("{name} Thumbnail@2x.png"), format!("{name} Thumbnail.png")].into_iter().find_map(|f| existing(bundle.join(f)));
            items.push((name.clone(), SystemWallpaper { name, image: bundle.join(still), thumbnail }));
        }
    }
    let order = ordered_file_names(folder);
    items.sort_by(|(a_file, a), (b_file, b)| {
        let (l, r) = (order.get(a_file).copied().unwrap_or(usize::MAX), order.get(b_file).copied().unwrap_or(usize::MAX));
        l.cmp(&r).then_with(|| natural_cmp(&a.name, &b.name))
    });
    items.into_iter().map(|(_, w)| w).collect()
}

/// Case-insensitive comparison where digit runs compare as numbers (like `localizedStandardCompare`).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| {
        let mut parts: Vec<(String, u64)> = Vec::new();
        let mut text = String::new();
        let mut digits = String::new();
        for c in s.to_lowercase().chars() {
            if c.is_ascii_digit() {
                digits.push(c);
            } else {
                if !digits.is_empty() {
                    parts.push((std::mem::take(&mut text), digits.parse().unwrap_or(0)));
                    digits.clear();
                }
                text.push(c);
            }
        }
        parts.push((text, digits.parse().unwrap_or(0)));
        parts
    };
    key(a).cmp(&key(b))
}

/// The position of each file in the folder's `.orderedPictures.plist` (System Settings' order).
fn ordered_file_names(folder: &Path) -> HashMap<String, usize> {
    let mut order = HashMap::new();
    let Some(plist) = std::fs::read(folder.join(".orderedPictures.plist")).ok().and_then(|d| read_plist(&d)) else { return order };
    let Some(array) = plist.downcast_ref::<objc2_core_foundation::CFArray>() else { return order };
    // SAFETY: a property list array holds CF objects.
    let array: &objc2_core_foundation::CFArray<CFType> = unsafe { array.cast_unchecked() };
    for (index, value) in array.iter().enumerate() {
        if let Some(name) = value.downcast_ref::<CFString>() {
            order.entry(name.to_string()).or_insert(index);
        }
    }
    order
}

/// The large still images in the resources of macOS's wallpaper extensions.
fn extension_stills(folders: &[PathBuf]) -> Vec<SystemWallpaper> {
    let mut stills = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".appex")).collect();
        names.sort();
        for name in names {
            let contents = folder.join(name).join("Contents");
            if !is_wallpaper_extension(&contents.join("Info.plist")) {
                continue;
            }
            let resources = contents.join("Resources");
            let mut files: Vec<String> = std::fs::read_dir(&resources).map(|e| e.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            files.sort();
            for file in files.iter().filter(|f| !f.to_lowercase().starts_with("thumbnail")) {
                let path = resources.join(file);
                if !is_image_file(&path) || pixel_size(&path).map_or(0, |(w, h)| w.max(h)) < MINIMUM_EXTENSION_IMAGE_SIZE {
                    continue;
                }
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                stills.push(SystemWallpaper { name: display_name_for_resource(&stem), image: path, thumbnail: None });
            }
        }
    }
    stills
}

fn is_wallpaper_extension(info: &Path) -> bool {
    let Some(plist) = std::fs::read(info).ok().and_then(|d| read_plist(&d)) else { return false };
    let attributes = as_dict(&plist).and_then(|d| dict_get(d, "EXAppExtensionAttributes"));
    attributes.as_deref().and_then(as_dict).and_then(|a| dict_string(a, "EXExtensionPointIdentifier")).as_deref() == Some("com.apple.wallpaper")
}

/// "TahoeLight" → "Tahoe Light" (resource names have no spaces; names with spaces are kept).
pub fn display_name_for_resource(name: &str) -> String {
    if name.contains(' ') {
        return name.to_string();
    }
    let mut result = String::new();
    let mut previous: Option<char> = None;
    for c in name.chars() {
        if let Some(p) = previous
            && c.is_uppercase()
            && (p.is_lowercase() || p.is_numeric())
        {
            result.push(' ');
        }
        result.push(c);
        previous = Some(c);
    }
    result
}

// MARK: - Decoding backgrounds

/// Pixel size of an image file, read from its header (no decoding), EXIF orientation applied.
pub fn pixel_size(path: &Path) -> Option<(u32, u32)> {
    let data = CFData::from_bytes(&std::fs::read(path).ok()?);
    // SAFETY: valid CFData, no options.
    let source = unsafe { CGImageSource::with_data(&data, None) }?;
    header_size(&source)
}

fn header_size(source: &CGImageSource) -> Option<(u32, u32)> {
    // SAFETY: valid source; index 0 is checked by ImageIO (None when missing).
    let props = unsafe { source.properties_at_index(0, None) }?;
    // SAFETY: the properties dictionary's keys are CFStrings and its values CF objects.
    let props: &CFDictionary<CFString, CFType> = unsafe { props.cast_unchecked() };
    let number = |key: &CFString| props.get(key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64()));
    // SAFETY: ImageIO's constant keys are valid statics.
    let (w, h) = unsafe { (number(kCGImagePropertyPixelWidth)?, number(kCGImagePropertyPixelHeight)?) };
    // SAFETY: as above.
    let orientation = unsafe { number(kCGImagePropertyOrientation) }.unwrap_or(1);
    let (w, h) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    Some(if orientation >= 5 { (h, w) } else { (w, h) })
}

/// The `max_pixel_size` to decode so that an image of `source` pixels covers `target` pixels
/// aspect-fill (never more than the image's own size).
pub fn cover_pixel_size(source: (u32, u32), target: [f64; 2]) -> u32 {
    if source.0 == 0 || source.1 == 0 {
        return target[0].max(target[1]).ceil() as u32;
    }
    let scale = (target[0] / source.0 as f64).max(target[1] / source.1 as f64);
    (source.0.max(source.1) as f64 * scale.min(1.0)).ceil() as u32
}

/// Decodes a background image just large enough to cover `target` pixels aspect-fill. For a
/// macOS dynamic wallpaper, the light or the dark image (`dark`). Synchronous: off the UI thread.
pub fn load_background(path: &Path, target: [f64; 2], dark: bool) -> Option<Bitmap> {
    let data = CFData::from_bytes(&std::fs::read(path).ok()?);
    // SAFETY: valid CFData, no options.
    let source = unsafe { CGImageSource::with_data(&data, None) }?;
    // SAFETY: valid source.
    if unsafe { source.count() } == 0 {
        return None;
    }
    let size = header_size(&source)?;
    let max = cover_pixel_size(size, target).clamp(1, imageio::MAX_PIXEL_SIZE);
    let index = preferred_image_index(&source, dark);
    let max = CFNumber::new_i64(max as i64);
    // SAFETY: ImageIO's constant keys are valid statics.
    let options = unsafe {
        crate::import::thumbnail_options(&[
            (kCGImageSourceCreateThumbnailFromImageAlways, CFBoolean::new(true)),
            (kCGImageSourceCreateThumbnailWithTransform, CFBoolean::new(true)),
            (kCGImageSourceShouldCacheImmediately, CFBoolean::new(true)),
            (kCGImageSourceThumbnailMaxPixelSize, &max),
        ])
    };
    // SAFETY: valid source, index within `count`, valid options dictionary.
    let image = unsafe { source.thumbnail_at_index(index, Some(options.as_ref())) }?;
    imageio::from_cg_image(&image, 1.0)
}

/// The image to show from a file that holds several: for macOS dynamic wallpapers (HEIC with
/// `apple_desktop` metadata), the light or dark one; otherwise the first image.
fn preferred_image_index(source: &CGImageSource, dark: bool) -> usize {
    // SAFETY: valid source.
    let count = unsafe { source.count() };
    if count < 2 {
        return 0;
    }
    match dynamic_appearance_indexes(source) {
        Some((light, dark_index)) => {
            let index = if dark { dark_index } else { light };
            if index < count { index } else { 0 }
        }
        None => 0,
    }
}

/// The light and dark image indexes of a dynamic wallpaper. Appearance-based files store them in
/// `apple_desktop:apr` (`l`, `d`); time-based ones under `ap` in `apple_desktop:h24` or
/// `apple_desktop:solar`. The values are base64-encoded property lists.
fn dynamic_appearance_indexes(source: &CGImageSource) -> Option<(usize, usize)> {
    // SAFETY: valid source, index 0 exists (count ≥ 2).
    let metadata = unsafe { source.metadata_at_index(0, None) }?;
    // SAFETY: valid metadata.
    let tags = unsafe { metadata.tags() }?;
    // SAFETY: the array of a metadata's tags holds CGImageMetadataTags.
    let tags: &objc2_core_foundation::CFArray<CGImageMetadataTag> = unsafe { tags.cast_unchecked() };
    for tag in tags.iter() {
        // SAFETY: valid tag.
        let (prefix, name, value) = unsafe { (tag.prefix(), tag.name(), tag.value()) };
        if prefix.map(|p| p.to_string()).as_deref() != Some("apple_desktop") {
            continue;
        }
        let Some(name) = name.map(|n| n.to_string()).filter(|n| ["apr", "h24", "solar"].contains(&n.as_str())) else { continue };
        let Some(text) = value.as_deref().and_then(|v| v.downcast_ref::<CFString>()).map(|s| s.to_string()) else { continue };
        let Some(plist) = base64_decode(&text).and_then(|d| read_plist(&d)) else { continue };
        let Some(dict) = as_dict(&plist) else { continue };
        let appearance = if name == "apr" { Some(plist.clone()) } else { dict_get(dict, "ap") };
        let Some(appearance) = appearance.as_deref().and_then(as_dict) else { continue };
        if let (Some(l), Some(d)) = (dict_number(appearance, "l"), dict_number(appearance, "d")) {
            return Some((l.max(0) as usize, d.max(0) as usize));
        }
    }
    None
}

/// Whether the system appearance is Dark (`AppleInterfaceStyle` in the global domain), which
/// picks the dark image of a dynamic wallpaper. Read-only.
pub fn system_is_dark() -> bool {
    let value = objc2_core_foundation::CFPreferencesCopyAppValue(&CFString::from_str("AppleInterfaceStyle"), &CFString::from_str(".GlobalPreferences"));
    value.and_then(|v| v.downcast_ref::<CFString>().map(|s| s.to_string())).is_some_and(|s| s.eq_ignore_ascii_case("dark"))
}

// MARK: - Helpers

fn extension(path: &Path) -> String { path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

/// Whether the file's extension is an image type.
pub fn is_image_extension(path: &Path) -> bool {
    let ext = extension(path);
    if ext.is_empty() {
        return false;
    }
    // SAFETY: `UTTypeImage` is a valid static.
    let image = unsafe { UTTypeImage };
    UTType::typeWithFilenameExtension(&objc2_foundation::NSString::from_str(&ext)).is_some_and(|t| t.conformsToType(image))
}

fn is_image_file(path: &Path) -> bool { is_image_extension(path) && path.is_file() }

fn existing(path: PathBuf) -> Option<PathBuf> { path.exists().then_some(path) }

fn read_plist(bytes: &[u8]) -> Option<CFRetained<CFType>> {
    let data = CFData::from_bytes(bytes);
    // SAFETY: valid data; format and error out-pointers may be null.
    unsafe { CFPropertyListCreateWithData(None, Some(&data), 0, std::ptr::null_mut(), std::ptr::null_mut()) }
}

fn as_dict(value: &CFType) -> Option<&CFDictionary<CFString, CFType>> {
    let dict = value.downcast_ref::<CFDictionary>()?;
    // SAFETY: property list dictionaries have string keys and CF values.
    Some(unsafe { dict.cast_unchecked() })
}

fn dict_get(dict: &CFDictionary<CFString, CFType>, key: &str) -> Option<CFRetained<CFType>> { dict.get(&CFString::from_str(key)) }

fn dict_string(dict: &CFDictionary<CFString, CFType>, key: &str) -> Option<String> {
    dict_get(dict, key).and_then(|v| v.downcast_ref::<CFString>().map(|s| s.to_string()))
}

fn dict_number(dict: &CFDictionary<CFString, CFType>, key: &str) -> Option<i64> { dict_get(dict, key).and_then(|v| v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64())) }

/// Standard base64 (padding optional, whitespace ignored).
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        acc = acc << 6 | value(c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths() {
        assert_eq!(display_name_for_resource("TahoeLight"), "Tahoe Light");
        assert_eq!(display_name_for_resource("Sequoia Sunrise"), "Sequoia Sunrise");
        assert_eq!(display_name_for_resource("Mac26Dark"), "Mac26 Dark");
        assert!(is_image_extension(Path::new("/a/b.HEIC")));
        assert!(!is_image_extension(Path::new("/a/b.mov")));
        assert!(!is_image_extension(Path::new("/a/b")));
        let home = std::env::var("HOME").unwrap();
        assert!(is_in_protected_folder(Path::new(&format!("{home}/Desktop/a.png"))));
        assert!(is_in_protected_folder(Path::new("/Volumes/Disk/a.png")));
        assert!(!is_in_protected_folder(Path::new("/System/Library/Desktop Pictures/a.heic")));
        assert_eq!(cover_pixel_size((4000, 2000), [1000.0, 1000.0]), 2000);
        assert_eq!(cover_pixel_size((400, 200), [1000.0, 1000.0]), 400);
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert!(natural_cmp("Image 2", "image 10").is_lt());
    }

    #[test]
    fn madesktop_descriptions_and_discovery() {
        let dir = std::env::temp_dir().join(format!("clicke-wallpaper-test-{}", std::process::id()));
        let pictures = dir.join("Pictures");
        let assets = dir.join("Assets/sub");
        std::fs::create_dir_all(&pictures).unwrap();
        std::fs::create_dir_all(&assets).unwrap();
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>mobileAssetID</key><string>Big-Sur-123</string></dict></plist>"#;
        std::fs::write(pictures.join("Big Sur.madesktop"), plist).unwrap();
        std::fs::write(pictures.join("Missing.madesktop"), plist.replace("Big-Sur-123", "Nope")).unwrap();
        std::fs::write(assets.join("Big-Sur-123.heic"), b"not decoded").unwrap();
        std::fs::write(pictures.join("Plain.png"), b"x").unwrap();
        std::fs::write(pictures.join(".orderedPictures.plist"), r#"<?xml version="1.0"?><plist version="1.0"><array><string>Plain.png</string></array></plist>"#).unwrap();
        let description = WallpaperDescription::read(&pictures.join("Big Sur.madesktop")).unwrap();
        assert_eq!(description.asset_id, "Big-Sur-123");
        let locations = Locations { picture_folders: vec![pictures.clone()], asset_folders: vec![dir.join("Assets")], extension_folders: vec![] };
        let found = discover(&locations);
        let names: Vec<&str> = found.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Plain", "Big Sur"]);
        assert_eq!(found[1].image, assets.join("Big-Sur-123.heic"));
        assert!(is_system_wallpaper(&found[1].image, &locations));
        assert_eq!(usable_image(&pictures.join("Big Sur.madesktop"), true, &[dir.join("Assets")]), Some(assets.join("Big-Sur-123.heic")));
        assert_eq!(usable_image(&pictures.join("Missing.madesktop"), true, &[dir.join("Assets")]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn decodes_a_background_covering_the_target() {
        let path = Path::new(clicke_core::style::SONOMA_LANDSCAPE);
        if !path.exists() {
            return;
        }
        assert_eq!(pixel_size(path), Some((3840, 2160)));
        let image = load_background(path, [800.0, 800.0], false).unwrap();
        assert!(image.width >= 800 && image.height >= 800, "{}×{}", image.width, image.height);
        assert!(image.width < 3840);
    }
}
