//! Builds the French table from the string catalogs in `strings/` (`*.xcstrings`, Xcode's format,
//! kept from the Swift app): English source
//! strings (or keys with an English value) → French. Plural variations take their "other" form.

use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    // clicke-ai's Apple Intelligence shim uses Swift Concurrency, linked as `@rpath/…` for
    // Rust's default macOS target: the system's copy is in /usr/lib/swift.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("strings");
    let catalogs = [root.join("Localizable.xcstrings"), root.join("Pro.xcstrings")];
    let mut en: BTreeMap<String, String> = BTreeMap::new();
    // The main catalog wins, as Swift's default table does; Pro's French for keys it translates
    // otherwise goes to FR_PRO, for screens ported from `Pro/` (Swift's `table: "Pro"`).
    let mut fr: BTreeMap<String, String> = BTreeMap::new();
    let mut fr_pro: BTreeMap<String, String> = BTreeMap::new();
    for (index, path) in catalogs.iter().enumerate() {
        println!("cargo:rerun-if-changed={}", path.display());
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
        let Some(strings) = json.get("strings").and_then(|s| s.as_object()) else { continue };
        for (key, entry) in strings {
            let locs = entry.get("localizations");
            if let Some(v) = locs.and_then(|l| l.get("en")).and_then(value) {
                if v != *key { en.insert(key.clone(), v); }
            }
            if let Some(v) = locs.and_then(|l| l.get("fr")).and_then(value) {
                if index == 0 {
                    fr.insert(key.clone(), v);
                } else if let Some(app) = fr.get(key) {
                    if *app != v {
                        fr_pro.insert(key.clone(), v);
                    }
                } else {
                    fr.insert(key.clone(), v);
                }
            }
        }
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("strings.rs");
    let mut code = String::from("pub static EN: &[(&str, &str)] = &[\n");
    for (k, v) in &en { code.push_str(&format!("    ({k:?}, {v:?}),\n")); }
    code.push_str("];\npub static FR: &[(&str, &str)] = &[\n");
    for (k, v) in &fr { code.push_str(&format!("    ({k:?}, {v:?}),\n")); }
    code.push_str("];\npub static FR_PRO: &[(&str, &str)] = &[\n");
    for (k, v) in &fr_pro { code.push_str(&format!("    ({k:?}, {v:?}),\n")); }
    code.push_str("];\n");
    std::fs::write(out, code).unwrap();
}

fn value(loc: &serde_json::Value) -> Option<String> {
    if let Some(v) = loc.pointer("/stringUnit/value").and_then(|v| v.as_str()) {
        return Some(v.to_string());
    }
    loc.pointer("/variations/plural/other/stringUnit/value").and_then(|v| v.as_str()).map(str::to_string)
}
