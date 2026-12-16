//! Opens things for result panels (Swift `ToolHandoff`), and the private temporary files handed
//! to other apps (the hand-off part of `CaptureTemporaryStorage`). Nothing is opened without a
//! click; tests never call the functions that open.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use clicke_core::codes::url::encode_query_item;
use clicke_core::codes::{CALENDAR_BUNDLE_ID, CONTACTS_BUNDLE_ID, CalendarEvent, Url, ics_for_event};
use objc2_app_kit::{NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSArray, NSString, NSURL, NSUUID};

use crate::dates::{SystemTimeZones, now};

/// The schemes `open` accepts: web, mail, phone, messages and FaceTime.
pub const ALLOWED_SCHEMES: [&str; 6] = ["http", "https", "mailto", "tel", "sms", "facetime"];

/// Whether [`open`] opens `url`.
pub fn is_allowed(url: &Url) -> bool { url.scheme().is_some_and(|s| ALLOWED_SCHEMES.contains(&s.to_lowercase().as_str())) }

/// Opens `url` in the default app. Only web, mail, phone, messages and Maps links; `false` for
/// any other, or when nothing opened it.
pub fn open(url: &Url) -> bool {
    if !is_allowed(url) {
        return false;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url.as_str())) else { return false };
    NSWorkspace::sharedWorkspace().openURL(&url)
}

/// The Maps link of `query` (an address or coordinates).
pub fn maps_url(query: &str) -> Option<Url> { Url::parse(&format!("https://maps.apple.com/?q={}", encode_query_item(query))) }

/// Opens Maps on `query`.
pub fn show_in_maps(query: &str) -> bool { maps_url(query).is_some_and(|url| open(&url)) }

/// Writes `contents` to a temporary file and opens it with the app `bundle_id` (Calendar for
/// `.ics`, Contacts for `.vcf`), which shows its own import window: no permission needed. The
/// file lives in Clické's private temporary folder. On error the caller shows "Couldn’t Open
/// the File".
pub fn open_file(name: &str, contents: &str, bundle_id: &str) -> io::Result<()> {
    let path = write_handoff_file(contents.as_bytes(), name)?;
    let Some(path_text) = path.to_str() else { return Err(io::Error::other("file path isn't UTF-8")) };
    let file = NSURL::fileURLWithPath(&NSString::from_str(path_text));
    let workspace = NSWorkspace::sharedWorkspace();
    match workspace.URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id)) {
        Some(application) => {
            let configuration = NSWorkspaceOpenConfiguration::configuration();
            let files = NSArray::from_retained_slice(&[file]);
            workspace.openURLs_withApplicationAtURL_configuration_completionHandler(&files, &application, &configuration, None);
        }
        None => {
            workspace.openURL(&file);
        }
    }
    Ok(())
}

/// "Add to Calendar…": the event as `Event.ics`, opened with Calendar. `untitled` is
/// `tr("Event")`. `Ok(false)` when the event has no start.
pub fn add_to_calendar(event: &CalendarEvent, untitled: &str) -> io::Result<bool> {
    let Some(file) = ics_for_event(event, untitled, &SystemTimeZones, now(), &new_uuid()) else { return Ok(false) };
    open_file(clicke_core::codes::panel::EVENT_FILE_NAME, &file, CALENDAR_BUNDLE_ID).map(|()| true)
}

/// "Add to Contacts…": the card as `Contact.vcf`, opened with Contacts.
pub fn add_to_contacts(vcf: &str) -> io::Result<()> { open_file(clicke_core::codes::panel::CONTACT_FILE_NAME, vcf, CONTACTS_BUNDLE_ID) }

/// A new UUID string ("1B4E28BA-2FA1-11D2-883F-0016D3CCA427").
pub fn new_uuid() -> String { NSUUID::new().UUIDString().to_string() }

// MARK: Temporary files

/// Hand-off files must outlive the import (the receiving app may read them later).
const HANDED_OUT_FILE_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Clické's private temporary folder: `$TMPDIR/<bundle id>` (`Clicke` for a bare executable).
pub fn temporary_root() -> PathBuf { std::env::temp_dir().join(crate::prefs::main_bundle_id().unwrap_or_else(|| "Clicke".into())) }

/// Where hand-off files go.
pub fn handoff_root() -> PathBuf { temporary_root().join("Handoff") }

/// Writes a file to open with another app (an `.ics` event for Calendar, a `.vcf` card for
/// Contacts) in its own folder, and returns its path.
pub fn write_handoff_file(data: &[u8], name: &str) -> io::Result<PathBuf> { write_handed_out_file(data, name, &handoff_root()) }

/// Removes the hand-off files, including the folder of earlier versions (when Clické quits, and
/// at launch after a crash).
pub fn remove_handoff_files() {
    for folder in [handoff_root(), std::env::temp_dir().join("Clicke Handoff")] {
        if folder.exists() {
            let _ = fs::remove_dir_all(&folder);
        }
    }
}

/// `data` in a new private folder (0700) of `parent`, named `name` (made a single path
/// component). Folders older than an hour are removed first.
pub fn write_handed_out_file(data: &[u8], name: &str, parent: &Path) -> io::Result<PathBuf> {
    if let Some(limit) = SystemTime::now().checked_sub(HANDED_OUT_FILE_LIFETIME) {
        remove_items_created_before(parent, limit);
    }
    let folder = parent.join(new_uuid());
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)?;
    let path = folder.join(safe_file_name(name));
    // Atomically, as `Data.write(to:options: .atomic)`.
    let partial = folder.join(format!(".{}.partial", new_uuid()));
    let mut file = fs::File::create(&partial)?;
    file.write_all(data)?;
    file.sync_all()?;
    fs::rename(&partial, &path)?;
    Ok(path)
}

/// Removes the visible items of `parent` created before `limit`.
fn remove_items_created_before(parent: &Path, limit: SystemTime) {
    let Ok(entries) = fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let created = entry.metadata().and_then(|m| m.created()).unwrap_or(SystemTime::UNIX_EPOCH);
        if created < limit {
            let path = entry.path();
            let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        }
    }
}

/// A single path component: a name containing "/" or ".." can't write outside its folder.
pub fn safe_file_name(name: &str) -> String {
    let name = name.replace(['/', ':'], "-");
    let name = name.trim();
    if name.is_empty() {
        return "Screenshot.png".into();
    }
    // Never "." or "..", nor a hidden file.
    if name.starts_with('.') { format!("Screenshot{name}") } else { name.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The permission bits of a folder.
    fn mode(path: &Path) -> u32 { fs::metadata(path).map(|m| m.permissions().mode() & 0o777).unwrap_or(0) }

    /// A folder of the tests' own, as the Swift tests' `ClickeTests-<pid>`, removed when dropped.
    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new(name: &str) -> TestRoot { TestRoot(std::env::temp_dir().join(format!("ClickeTests-{}-{name}", std::process::id()))) }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn only_some_schemes_open() {
        for allowed in ["https://clicke.app", "HTTP://x.fr", "mailto:a@b.fr", "tel:+336", "sms:+336", "facetime:a@b.fr"] {
            assert!(is_allowed(&Url::parse(allowed).unwrap()), "{allowed}");
        }
        for refused in ["file:///etc/passwd", "javascript:alert(1)", "x-apple.systempreferences:x", "ssh://host", "www.clicke.app"] {
            assert!(!is_allowed(&Url::parse(refused).unwrap()), "{refused}");
        }
    }

    #[test]
    fn maps_links() {
        assert_eq!(maps_url("48.8566,2.3522").unwrap().as_str(), "https://maps.apple.com/?q=48.8566,2.3522");
        assert_eq!(maps_url("12 rue & co").unwrap().as_str(), "https://maps.apple.com/?q=12%20rue%20%26%20co");
    }

    #[test]
    fn handoff_files_are_private() {
        let root = TestRoot::new("handoff");
        let parent = root.0.join("Handoff");
        let path = write_handed_out_file(b"BEGIN:VCARD", "Contact.vcf", &parent).unwrap();
        assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("Contact.vcf"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "BEGIN:VCARD");
        assert!(path.starts_with(&parent));
        let folder = path.parent().unwrap();
        assert_eq!(mode(folder), 0o700);
        // Only the file is left in its folder.
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        // Each file has its own folder; old ones are removed.
        let second = write_handed_out_file(b"x", "../Event.ics", &parent).unwrap();
        assert_ne!(second.parent(), path.parent());
        assert_eq!(second.file_name().and_then(|n| n.to_str()), Some("Screenshot..-Event.ics"));
        remove_items_created_before(&parent, SystemTime::now() + Duration::from_secs(1));
        assert!(!path.exists() && !second.exists());
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        assert_eq!(safe_file_name("a/b:c.ics"), "a-b-c.ics");
        assert_eq!(safe_file_name("  "), "Screenshot.png");
        assert_eq!(safe_file_name(".."), "Screenshot..");
        assert_eq!(safe_file_name(" .vcf "), "Screenshot.vcf");
        assert_eq!(safe_file_name("Event.ics"), "Event.ics");
    }

    #[test]
    fn uuids() {
        let uuid = new_uuid();
        assert_eq!(uuid.len(), 36);
        assert_ne!(uuid, new_uuid());
    }
}
