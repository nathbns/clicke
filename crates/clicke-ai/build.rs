//! Compiles the Apple Intelligence shim (`swift/AppleIntelligence.swift`) into a static library
//! with Xcode's `swiftc`, and links it with the Swift runtime (in macOS). Without Xcode, or off
//! macOS, the crate builds without it: Apple Intelligence then reports itself unavailable.

use std::path::{Path, PathBuf};
use std::process::Command;

fn output(command: &mut Command) -> Option<String> {
    let out = command.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    println!("cargo::rustc-check-cfg=cfg(apple_shim)");
    println!("cargo:rerun-if-changed=swift/AppleIntelligence.swift");
    println!("cargo:rerun-if-env-changed=CLICKE_AI_NO_APPLE");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") || std::env::var_os("CLICKE_AI_NO_APPLE").is_some() {
        return;
    }
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => return,
    };
    // The macOS SDK (the Command Line Tools' one may lack FoundationModels).
    let Some(sdk) = output(Command::new("xcrun").args(["--sdk", "macosx", "--show-sdk-path"])) else { return };
    let Some(swiftc) = output(Command::new("xcrun").args(["--sdk", "macosx", "--find", "swiftc"])) else { return };
    if !Path::new(&sdk).join("System/Library/Frameworks/FoundationModels.framework").exists() {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let library = out.join("libclicke_ai_apple.a");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("swift/AppleIntelligence.swift");
    let built = Command::new(&swiftc)
        .args(["-emit-library", "-static", "-parse-as-library", "-swift-version", "5", "-O", "-module-name", "ClickeAIApple"])
        .args(["-target", &format!("{arch}-apple-macosx26.0"), "-sdk", &sdk])
        .arg("-module-cache-path")
        .arg(out.join("module-cache"))
        .arg(&source)
        .arg("-o")
        .arg(&library)
        .status()
        .is_ok_and(|s| s.success());
    if !built {
        return;
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=clicke_ai_apple");
    // The Swift runtime and overlays, from the SDK's stubs only: they name the copies in
    // /usr/lib/swift (the toolchain's back-deployment copies would need an rpath). Built for
    // macOS 26, the shim needs no compatibility library.
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    // Linked for macOS 11 (Rust's default), the SDK names Swift Concurrency `@rpath/…` (its
    // back-deployed copy): the system's is found through this rpath. The app's binary (another
    // package) adds the same rpath in its own build script.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    println!("cargo:rustc-link-lib=framework=FoundationModels");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-cfg=apple_shim");
}
