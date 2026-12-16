//! The app's preferences (`UserDefaults` domain), read and written with CFPreferences so the
//! domain doesn't depend on how the process was launched.
//!
//! The bundled app uses its bundle id (`nat.clicke-`): the same domain as the Swift app, so
//! users keep their settings. A dev build run from `cargo` uses `nat.clicke-.dev` and never
//! touches the real app's preferences. `CLICKE_PREFS_DOMAIN` overrides both.

use std::sync::OnceLock;

use objc2_core_foundation::{CFBoolean, CFData, CFNumber, CFPreferencesAppSynchronize, CFPreferencesCopyAppValue, CFPreferencesSetAppValue, CFRetained, CFString, CFType};

/// The bundle id of the Swift and Rust apps.
pub const BUNDLE_ID: &str = "nat.clicke-";

/// The preferences domain in use (see the module docs).
pub fn domain() -> &'static str {
    static DOMAIN: OnceLock<String> = OnceLock::new();
    DOMAIN.get_or_init(|| {
        if let Ok(d) = std::env::var("CLICKE_PREFS_DOMAIN") && !d.is_empty() {
            return d;
        }
        match main_bundle_id() {
            Some(id) => id,
            None => format!("{BUNDLE_ID}.dev"),
        }
    })
}

/// The main bundle's identifier, `None` for a bare executable.
pub fn main_bundle_id() -> Option<String> {
    let bundle = objc2_foundation::NSBundle::mainBundle();
    bundle.bundleIdentifier().map(|s| s.to_string())
}

fn value(key: &str) -> Option<CFRetained<CFType>> {
    CFPreferencesCopyAppValue(&CFString::from_str(key), &CFString::from_str(domain()))
}

fn set(key: &str, value: Option<&CFType>) {
    // SAFETY: valid CFString key and domain; `value` is a property-list type or None (remove).
    unsafe { CFPreferencesSetAppValue(&CFString::from_str(key), value, &CFString::from_str(domain())) };
}

/// Bytes stored under `key` (`Data` values, e.g. the JSON-encoded settings).
pub fn data(key: &str) -> Option<Vec<u8>> {
    value(key)?.downcast_ref::<CFData>().map(CFData::to_vec)
}

pub fn set_data(key: &str, bytes: &[u8]) {
    let d = CFData::from_bytes(bytes);
    set(key, Some(&d));
}

pub fn bool(key: &str) -> Option<bool> {
    let v = value(key)?;
    if let Some(b) = v.downcast_ref::<CFBoolean>() {
        return Some(b.as_bool());
    }
    v.downcast_ref::<CFNumber>().and_then(|n| n.as_i64()).map(|n| n != 0)
}

pub fn set_bool(key: &str, flag: bool) {
    set(key, Some(CFBoolean::new(flag)));
}

pub fn string(key: &str) -> Option<String> {
    value(key)?.downcast_ref::<CFString>().map(ToString::to_string)
}

pub fn set_string(key: &str, s: &str) {
    let v = CFString::from_str(s);
    set(key, Some(&v));
}

pub fn number(key: &str) -> Option<f64> {
    value(key)?.downcast_ref::<CFNumber>().and_then(|n| n.as_f64())
}

pub fn set_number(key: &str, n: f64) {
    let v = CFNumber::new_f64(n);
    set(key, Some(&v));
}

pub fn remove(key: &str) {
    set(key, None);
}

/// Writes pending changes to disk (CFPreferences also does it on its own, soon after a write).
pub fn sync() {
    CFPreferencesAppSynchronize(&CFString::from_str(domain()));
}

/// Settings stored as JSON `Data` (as Swift's `JSONEncoder` wrote them).
pub fn load_settings() -> clicke_core::settings::AppSettings {
    data(clicke_core::settings::SETTINGS_KEY).map_or_else(Default::default, |b| clicke_core::settings::AppSettings::decode(&b))
}

pub fn save_settings(settings: &clicke_core::settings::AppSettings) {
    set_data(clicke_core::settings::SETTINGS_KEY, &settings.encode());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_in_a_test_domain() {
        // SAFETY of the test: the domain is fixed before first use.
        unsafe { std::env::set_var("CLICKE_PREFS_DOMAIN", "nat.clicke-.tests") };
        set_data("t.data", b"{\"a\":1}");
        set_bool("t.bool", true);
        set_string("t.string", "Clické");
        set_number("t.number", 0.25);
        assert_eq!(data("t.data").as_deref(), Some(&b"{\"a\":1}"[..]));
        assert_eq!(bool("t.bool"), Some(true));
        assert_eq!(string("t.string").as_deref(), Some("Clické"));
        assert_eq!(number("t.number"), Some(0.25));
        for k in ["t.data", "t.bool", "t.string", "t.number"] { remove(k); }
        assert_eq!(bool("t.bool"), None);
        sync();
    }
}
