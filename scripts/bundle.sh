#!/bin/bash
#
# Builds the Rust app (crates/clicke) and wraps it in a signed macOS app bundle:
#
#   cargo build → Contents/MacOS/clicke, Info.plist (+ en/fr InfoPlist.strings),
#   AppIcon.icns, the guide's films → codesign → verify
#
# By default it makes "Clické Dev.app" (bundle id nat.clicke-.dev): its own preferences, history
# and Screen Recording permission, so it runs next to the installed Clické without touching it.
# --official makes "Clické.app" (nat.clicke-), which shares everything with the installed app.
#
# Usage: scripts/bundle.sh [--official] [--debug] [--universal] [--help]

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUTPUT_DIR="${OUTPUT_DIR:-$ROOT/build/bundle}"
MIN_MACOS="26.1"

OFFICIAL=0
PROFILE=release
UNIVERSAL=0

usage() {
    sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
    cat <<'EOF'

Options:
  --official    Bundle id nat.clicke- and name "Clické": the real app's preferences and history.
  --debug       Debug build (faster to build, slower to run).
  --universal   Apple silicon + Intel (needs: rustup target add x86_64-apple-darwin).
  --help        Show this help.

Environment:
  CLICKE_SIGN_IDENTITY  Signing identity ("-": ad hoc). Default: $DEVELOPER_ID_APPLICATION if
                        set; else, for --official, the self-signed "Clické" identity (required:
                        see scripts/README.md); else the first "Apple Development" identity in
                        the keychain, else ad hoc. A stable signature keeps the Screen Recording
                        permission across builds.
  OUTPUT_DIR            Where the app goes (default: build/bundle).
EOF
}

for argument in "$@"; do
    case "$argument" in
        --official) OFFICIAL=1 ;;
        --debug) PROFILE=debug ;;
        --universal) UNIVERSAL=1 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown option: $argument (see --help)" >&2; exit 64 ;;
    esac
done

step() { printf '\n\033[1m▸ %s\033[0m\n' "$*"; }
info() { printf '  %s\n' "$*"; }
fail() { printf '\n\033[31merror:\033[0m %s\n' "$*" >&2; exit 1; }

[[ "$(uname -s)" == "Darwin" ]] || fail "The app is built on macOS."
for tool in codesign iconutil plutil git; do
    command -v "$tool" >/dev/null 2>&1 || fail "Missing tool: $tool (install Xcode's command line tools)."
done

# Rune's toolchain (rust-toolchain.toml): rustup's cargo, not Homebrew's.
export PATH="$HOME/.cargo/bin:$PATH"
command -v cargo >/dev/null 2>&1 || fail "cargo not found: install Rust with rustup."

if [[ $OFFICIAL == 1 ]]; then
    BUNDLE_ID="nat.clicke-"
    NAME="Clické"
else
    BUNDLE_ID="nat.clicke-.dev"
    NAME="Clické Dev"
fi
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
BUILD="$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)"
APP="$OUTPUT_DIR/$NAME.app"

# MARK: - Build

PROFILE_ARGS=()
[[ $PROFILE == release ]] && PROFILE_ARGS+=(--release)
# MACOSX_DEPLOYMENT_TARGET stays unset: setting it would rebuild every crate apart from plain
# `cargo build`; LSMinimumSystemVersion is what keeps the app off older systems.

# A public build doesn't carry this Mac's paths (they'd show the user name): its source paths
# are remapped, in a target directory of its own so the everyday builds keep their cache.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
if [[ $OFFICIAL == 1 ]]; then
    TARGET_DIR="$ROOT/target/official"
    export CARGO_TARGET_DIR="$TARGET_DIR"
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"$'\x1f'"--remap-path-prefix=$ROOT=/clicke"
fi

build_for() {
    local target="$1"
    cargo build -p clicke --target "$target" ${PROFILE_ARGS[@]+"${PROFILE_ARGS[@]}"} \
        || fail "The build failed for $target."
    echo "$TARGET_DIR/$target/$PROFILE/clicke"
}

step "Building ($PROFILE)"
cd "$ROOT"
if [[ $UNIVERSAL == 1 ]]; then
    ARM="$(build_for aarch64-apple-darwin | tail -1)"
    INTEL="$(build_for x86_64-apple-darwin | tail -1)"
    BINARY="$OUTPUT_DIR/clicke-universal"
    mkdir -p "$OUTPUT_DIR"
    lipo -create "$ARM" "$INTEL" -output "$BINARY"
else
    cargo build -p clicke ${PROFILE_ARGS[@]+"${PROFILE_ARGS[@]}"} || fail "The build failed."
    BINARY="$TARGET_DIR/$PROFILE/clicke"
fi
[[ -x "$BINARY" ]] || fail "No binary at $BINARY."
info "$(lipo -archs "$BINARY") · $(du -h "$BINARY" | cut -f1)"

# MARK: - Bundle

step "Assembling $NAME.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/clicke"

iconutil -c icns "$ROOT/crates/clicke/assets/AppIcon.iconset" -o "$APP/Contents/Resources/AppIcon.icns"

# The guide's films (onboarding::video_path looks in Contents/Resources).
cp "$ROOT/crates/clicke/assets/films/"*.mov "$APP/Contents/Resources/"

# Info.plist: the Swift app's, without Sparkle (updates aren't ported yet).
PLIST="$APP/Contents/Info.plist"
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDisplayName</key>
	<string>$NAME</string>
	<key>CFBundleName</key>
	<string>$NAME</string>
	<key>CFBundleExecutable</key>
	<string>clicke</string>
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
	<key>CFBundleIdentifier</key>
	<string>$BUNDLE_ID</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$BUILD</string>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Image</string>
			<key>CFBundleTypeRole</key>
			<string>Viewer</string>
			<key>LSHandlerRank</key>
			<string>Alternate</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>public.image</string>
			</array>
		</dict>
	</array>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.productivity</string>
	<key>LSMinimumSystemVersion</key>
	<string>$MIN_MACOS</string>
	<key>LSUIElement</key>
	<true/>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>Clické uses the microphone only when you dictate or record your voice in a screen recording. Dictation is transcribed on this Mac.</string>
	<key>NSSpeechRecognitionUsageDescription</key>
	<string>Clické turns what you dictate into text on this Mac.</string>
	<key>NSHumanReadableCopyright</key>
	<string>Copyright © 2025–2026 Nathan Ben Soussan.</string>
	<key>NSPrincipalClass</key>
	<string>NSApplication</string>
</dict>
</plist>
EOF
plutil -lint -s "$PLIST" || fail "Info.plist isn't valid."
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Localized Info.plist strings (crates/clicke/strings/InfoPlist.xcstrings), so "Clické" and the permission texts
# show in French, and macOS lists French among the app's languages.
for lang in en fr; do
    mkdir -p "$APP/Contents/Resources/$lang.lproj"
    python3 -I - "$ROOT/crates/clicke/strings/InfoPlist.xcstrings" "$lang" "$NAME" > "$APP/Contents/Resources/$lang.lproj/InfoPlist.strings" <<'PY'
import json, sys
catalog, lang, name = sys.argv[1], sys.argv[2], sys.argv[3]
strings = json.load(open(catalog, encoding="utf-8"))["strings"]
def quote(s): return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'
for key, entry in sorted(strings.items()):
    value = entry.get("localizations", {}).get(lang, {}).get("stringUnit", {}).get("value")
    if value is None:
        continue
    if key in ("CFBundleName", "CFBundleDisplayName"):
        value = name
    print(f"{quote(key)} = {quote(value)};")
PY
    plutil -lint -s "$APP/Contents/Resources/$lang.lproj/InfoPlist.strings" || fail "$lang InfoPlist.strings isn't valid."
done

# MARK: - Sign

step "Signing"
IDENTITY="${CLICKE_SIGN_IDENTITY:-${DEVELOPER_ID_APPLICATION:-}}"
PUBLIC_IDENTITY="Clické"
if [[ -z "$IDENTITY" && $OFFICIAL == 1 ]]; then
    # Public builds: Clické's own self-signed certificate. It's untrusted (no -v), but its
    # signature is stable, so users keep the Screen Recording permission across updates, and it
    # names no one (an Apple Development certificate carries its owner's email).
    IDENTITY="$(security find-identity -p codesigning 2>/dev/null | awk -v name="\"$PUBLIC_IDENTITY\"" '$3 == name { print $2; exit }')"
    [[ -n "$IDENTITY" ]] || fail "No \"$PUBLIC_IDENTITY\" signing identity in the keychain (see scripts/README.md), or set CLICKE_SIGN_IDENTITY."
fi
if [[ -z "$IDENTITY" ]]; then
    IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -1)"
fi
SIGN_ARGS=(--force --options runtime)
if [[ -z "$IDENTITY" || "$IDENTITY" == "-" ]]; then
    IDENTITY="-"
    info "Ad hoc: macOS asks again for Screen Recording after each build."
elif [[ "$IDENTITY" == "Developer ID Application:"* ]]; then
    SIGN_ARGS+=(--timestamp)
    info "Developer ID"
elif [[ $OFFICIAL == 1 && -z "${CLICKE_SIGN_IDENTITY:-}" ]]; then
    SIGN_ARGS+=(--timestamp=none)
    info "Self-signed \"$PUBLIC_IDENTITY\" identity (not notarized: users open it once from System Settings)"
else
    SIGN_ARGS+=(--timestamp=none)
    info "Development identity"
fi
codesign "${SIGN_ARGS[@]}" --sign "$IDENTITY" "$APP" || fail "codesign failed."
codesign --verify --strict --verbose=1 "$APP" 2>&1 | sed 's/^/  /' || fail "The signature doesn't verify."

step "Done"
info "$APP"
info "Run it:  open \"$APP\""
