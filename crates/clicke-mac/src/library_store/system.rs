//! The system services the history uses: the user's time zone and date formats, the Trash,
//! backups, and whether the Mac wants to save energy.

use std::path::{Path, PathBuf};

use clicke_core::library::search::DateNames;
use clicke_core::library::time::Zone;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use clicke_core::image::Bitmap;
use objc2_app_kit::{NSPasteboard, NSPasteboardWriting, NSWorkspace};
use objc2_foundation::{NSArray, NSDate, NSDateFormatter, NSDateFormatterStyle, NSFileManager, NSLocale, NSNumber, NSProcessInfo, NSProcessInfoThermalState, NSString, NSTimeZone, NSURL, NSURLIsExcludedFromBackupKey};

/// The user's time zone, as `Calendar.current` follows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemZone;

impl Zone for SystemZone {
    fn offset_at(&self, instant: f64) -> i64 {
        NSTimeZone::localTimeZone().secondsFromGMTForDate(&NSDate::dateWithTimeIntervalSince1970(instant)) as i64
    }
}

/// The locale dates are written in: the app's language (`fr` or `en`) with the user's region,
/// as a localized app's `Locale.current` is.
pub fn locale_identifier(french: bool) -> String {
    let region = NSLocale::currentLocale().regionCode().map(|c| c.to_string());
    let language = if french { "fr" } else { "en" };
    match region {
        Some(region) if !region.is_empty() => format!("{language}_{region}"),
        _ => language.to_string(),
    }
}

fn formatter(locale: &str) -> Retained<NSDateFormatter> {
    let formatter = NSDateFormatter::new();
    formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str(locale))));
    formatter.setTimeZone(Some(&NSTimeZone::localTimeZone()));
    formatter
}

/// A formatter per locale and format, kept for this thread (cards and menus format many dates).
fn cached(locale: &str, template: Option<&str>, f: impl FnOnce(&NSDateFormatter) -> String) -> String {
    thread_local! {
        static FORMATTERS: std::cell::RefCell<std::collections::HashMap<(String, String), Retained<NSDateFormatter>>> = Default::default();
    }
    FORMATTERS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let key = (locale.to_string(), template.unwrap_or("").to_string());
        let formatter = cache.entry(key).or_insert_with(|| {
            let formatter = formatter(locale);
            match template {
                Some(template) => formatter.setLocalizedDateFormatFromTemplate(&NSString::from_str(template)),
                None => {
                    formatter.setDateStyle(NSDateFormatterStyle::NoStyle);
                    formatter.setTimeStyle(NSDateFormatterStyle::ShortStyle);
                }
            }
            formatter
        });
        // The user may change time zones while Clické runs.
        formatter.setTimeZone(Some(&NSTimeZone::localTimeZone()));
        f(formatter)
    })
}

/// The time of `instant` as the user reads it ("10:12 AM", "10:12"): `.shortened` time.
pub fn format_time(instant: f64, locale: &str) -> String {
    cached(locale, None, |f| f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(instant)).to_string())
}

/// `instant` written from a template of `DateFormatter` ("EEEE" → "Monday", "EEEEMMMMd" →
/// "Monday, October 12", "MMMMdy" → "October 12, 2025", "MMMdjmm" → "Oct 12, 9:41 PM").
pub fn format_template(instant: f64, template: &str, locale: &str) -> String {
    cached(locale, Some(template), |f| f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(instant)).to_string())
}

/// The names of weekdays and months in `locale`, as the formats "EEEE", "EEE", "MMMM" and
/// "MMM" write them.
pub fn date_names(locale: &str) -> Option<DateNames> {
    let formatter = formatter(locale);
    let strings = |array: Retained<NSArray<NSString>>| array.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Some(DateNames {
        weekdays: strings(formatter.weekdaySymbols()).try_into().ok()?,
        short_weekdays: strings(formatter.shortWeekdaySymbols()).try_into().ok()?,
        months: strings(formatter.monthSymbols()).try_into().ok()?,
        short_months: strings(formatter.shortMonthSymbols()).try_into().ok()?,
    })
}

/// Low Power Mode is on, or the Mac is hot: background work waits.
pub fn wants_to_save_energy() -> bool {
    let info = NSProcessInfo::processInfo();
    info.isLowPowerModeEnabled() || info.thermalState().0 >= NSProcessInfoThermalState::Serious.0
}

/// Moves a file to the Trash. Returns where it went.
pub fn trash(path: &Path) -> Option<PathBuf> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut resulting: Option<Retained<NSURL>> = None;
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting)).ok()?;
    resulting.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string()))
}

/// Keeps a folder out of Time Machine backups.
pub fn exclude_from_backup(path: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let yes = NSNumber::numberWithBool(true);
    // SAFETY: the key's value is a boolean NSNumber, as the key expects.
    let _ = unsafe { url.setResourceValue_forKey_error(Some(&yes), NSURLIsExcludedFromBackupKey) };
}

/// Whether a folder is kept out of backups (tests).
pub fn is_excluded_from_backup(path: &Path) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut value = None;
    // SAFETY: `value` receives an NSNumber (or nothing) for this key.
    let ok = unsafe { url.getResourceValue_forKey_error(&mut value, NSURLIsExcludedFromBackupKey) }.is_ok();
    ok && value.and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|n| n.boolValue())
}

/// Puts files on the clipboard (Finder pastes them, Mail attaches them). `false`, the clipboard
/// untouched, when there's none.
pub fn copy_files(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let urls: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
        .iter()
        .map(|p| ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))))
        .collect();
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    pasteboard.writeObjects(&NSArray::from_retained_slice(&urls))
}

/// An app's name as the Finder shows it, without ".app" (`LibraryApps.name`). `None` when the
/// app isn't on this Mac.
pub fn app_name(bundle_id: &str) -> Option<String> {
    let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
    let path = url.path()?;
    let name = NSFileManager::defaultManager().displayNameAtPath(&path).to_string();
    let name = name.strip_suffix(".app").unwrap_or(&name).to_string();
    (!name.is_empty()).then_some(name)
}

/// An app's icon, at most `pixels` square (`LibraryApps.icon`). `None` when the app isn't on
/// this Mac.
pub fn app_icon(bundle_id: &str, pixels: u32) -> Option<Bitmap> {
    let workspace = NSWorkspace::sharedWorkspace();
    let url = workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))?;
    let path = url.path()?;
    let icon = workspace.iconForFile(&path);
    let tiff = icon.TIFFRepresentation()?;
    let decoded = crate::imageio::decode(&tiff.to_vec()).ok()?;
    crate::capture::thumbnail(&decoded, pixels)
}

/// Whether process `pid` is still running (another copy of Clické).
pub fn process_is_running(pid: i32) -> bool {
    if pid == std::process::id() as i32 {
        return true;
    }
    // SAFETY: signal 0 only checks that the process exists and may be signalled.
    let result = unsafe { libc::kill(pid, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_dates() {
        // Monday 12 October 2026, 9:41 here.
        let local = clicke_core::library::time::instant_of(2026, 10, 12, 9, 41, &SystemZone);
        assert_eq!(format_template(local, "EEEE", "en_US"), "Monday");
        assert_eq!(format_template(local, "EEEEMMMMd", "en_US"), "Monday, October 12");
        assert_eq!(format_template(local, "MMMMdy", "en_US"), "October 12, 2026");
        assert!(format_time(local, "en_US").starts_with("9:41"));
        let french = date_names("fr_FR").unwrap();
        assert_eq!(french.weekdays[1], "lundi");
        assert_eq!(french.months[0], "janvier");
    }

    #[test]
    fn this_process_is_running() {
        assert!(process_is_running(std::process::id() as i32));
        assert!(!process_is_running(999_999));
    }
}
