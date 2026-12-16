# Clické → Rust + Rune

Branch `rune`. The Swift app (`clické/`, `ClickeTests/`) was the reference during the port and
is now removed from this branch (see `main` for it). Goal of the move: performance (launch, memory,
editor fluidity) on macOS. Mac only.

## Decisions

- **Free and open source** (owner, 2026-12-15). No license, no activation window, no Pro pane,
  no `clicke://` links (they only activated keys): every feature is on. The old single paid
  edition is gone with `license/`, core `license`, clicke-mac `machine` and the `unlocked` feature.
- **Same bundle id `nat.clicke-`, same preferences.** Settings, styles, island/library settings
  are read and written in the same `UserDefaults` domain with the same keys and JSON shapes as
  the Swift app, so existing users keep everything. Dev builds (not bundled) use the domain
  `nat.clicke-.dev` so they never touch the real app's preferences.
- **Rune pinned** to `0e988b0e7bc0f449b7cfe67303786c0209634c3e` (the `dev` head at the time,
  09489d7, did not compile). Bump deliberately, see `crates/rune/README.md` "Bumping Rune" in Rune.
- **Toolchain** 1.99.1 (Rune's). Use `~/.cargo/bin/cargo` (Homebrew's cargo ignores
  `rust-toolchain.toml`): `export PATH=$HOME/.cargo/bin:$PATH`.
- **Apple APIs** through `objc2` 0.6 + `objc2-*` 0.3 framework crates (same versions as Rune),
  only in `crates/clicke-mac`. `FoundationModels` has no Objective-C API: a tiny Swift shim
  compiled by `build.rs` (`crates/clicke-ai/swift/`) exposes `@_cdecl` functions; it is the only
  Swift left.
- **Hidden features stay hidden**: screen recording (`isRecordingOffered = false`) and Posts
  (off until enabled) are ported last.
- **OpenCode's look** (owner, 2026-12-15: "oublie le style Mac"): `rune-theme-opencode` (Rune's
  crate with OpenCode's tokens, Inter, IBM Plex Mono and icons) through `ui::kit` / `ui::tone` /
  `ui::overlay`: flat greys, 1 px hairlines, small radii, mono for values and keys, no glass on
  chrome. The Studio has a top bar and a docked inspector, Settings a sidebar, History a grid.
  The capture's own styles (wallpapers, glass frames on the exported image) are unchanged.
- **Product rules carried over** (owner feedback): sober motion (no bloom/bounce/spring-press
  outside the notch and onboarding), system window backgrounds for the editor and Settings
  (glass only on floating chrome/controls), fixed editor layout (no sidebar, fixed inspector,
  canvas fits, no pan/zoom except Annotate/Redact), no fake mini-previews in choices (glyph tiles
  or real close-ups), every capture opens with the default look.

## Workspace

```
crates/
  clicke-core/   pure Rust (#![forbid(unsafe_code)]): settings, hotkeys, styles, documents,
                 geometry, undo, license verification, library index, annotation/redaction
                 models, text patterns, templates plans. Unit-tested. No rune, no objc2.
  clicke-mac/    macOS services through objc2: preferences, screen capture (ScreenCaptureKit),
                 windows list, displays/notch, permissions, pasteboard, sounds, files/workspace,
                 Vision (OCR, barcodes, saliency), wallpapers, login item, keychain, notifications.
                 Blocking functions; callers run them off the UI thread (`rune::task::spawn`).
  clicke-ai/     LLM clients (Ollama, Claude) + FoundationModels shim. (later)
  clicke/        the Rune app: state, tray, shortcuts, windows, overlays, views.
```

Inside `crates/clicke/src/` each feature is a module that owns its state struct, its views and
its handlers. `app.rs` holds `Clicke` (the app state) with one field per feature; features talk
to each other through functions on `Clicke`, never through globals.

Windows (shared windows over `Clicke`): Studio (the editor, the primary window), Settings,
History, Onboarding, License activation. Overlays (own state, `AppHandle::overlay`): area
selection (one per display), island (notch), capture preview card, toasts/HUD, pins, scrolling
panel.

Rust files stay under ~800 lines; tests in `tests.rs` / `*_tests.rs` or `#[cfg(test)]` modules.

## Checking work

- `cargo test -p clicke-core`, `cargo test -p clicke`.
- Headless: `target/debug/clicke --snap out.png --scene <scene> [--window <key>] --scale 2` and
  `--tree tree.json`. Every window/overlay registers scenes with demo data so it can be checked
  without capturing the screen (Rune docs: `crates/rune/README.md` "Agent tooling").
- Real run: `scripts/bundle.sh` makes `build/bundle/Clické Dev.app` (bundle id `nat.clicke-.dev`,
  own preferences, history and Screen Recording permission; see `scripts/README.md`). Quit the
  installed Clické first: both use the same shortcuts. `cargo run -p clicke` also works, with the
  Screen Recording permission granted to the terminal.

## Map (Swift → Rust) and status

| Swift (lines) | Rust | Wave | Status |
| --- | --- | --- | --- |
| Models/AppSettings, ScreenshotStyle, EditorLook | clicke-core `settings`, `hotkey`, `style` | 0 | done |
| clicke_App, AppDelegate, MenuController, HotkeyManager, ActivationPolicy | clicke `app`, `tray`, `shortcuts`, `settings/dock` | 0 | done |
| Capture/* (2.2k), Pro/Capture/Grab+Selection (3k) | core `selection`, `capture`; clicke-mac `capture`, `windows`, `displays`, `permission`, `sound`, `workspace`; clicke `capture/`, `preview/` | 1 | done; window mode keeps `screencapture -i -w` like Swift; bar's typed size fields not ported |
| Services (PasteboardWriter, ImageEncoder, ImageImport, ImageLoading) | clicke-mac `pasteboard`, `text_pasteboard`, `imageio`, `import`; core `document::import` | 1 | done; vector imports (PDF/SVG/EPS) not ported |
| Services/Wallpapers (1.7k), Pro/Templates/MacWallpapers | core `wallpaper`, `raster`; clicke-mac `wallpaper` | 1 | done (data + renderer); picker UI in the Studio wave; MacWallpapers with templates |
| Editor canvas: CanvasComposition, Geometry, Textures, LayerImage, LayerCrop, ScreenshotRenderer, LiquidGlass.metal | core `document`; clicke `editor/canvas`, `stage`, `render` (offscreen export), `shaders` (WGSL glass) | 1 | done; previews match exports (mean diff ≤ 0.53/255) |
| Editor UI: Studio*, StyleInspector, BackgroundInspector, CanvasInspector, Crop, EditorHistory, ViewModel (2.6k), ScreenshotEditorWindow | clicke `editor/` (studio, toolbar, inspector/, modes, crop, live_text, share, export_card) | 1b | done; tool results back into the layer and Pro share destinations not ported |
| Settings (2.4k), Onboarding (1.7k), Toast, CapturePreview | clicke `settings/`, `onboarding/`, `toast/`, `alert` + clicke-mac `keychain`, `login_item`, `system` | 1 | done; Migration out. Licensing (4.2k) was ported, then removed when Clické became free |
| Tools/Text, Platform/Services (OCR, codes, sensitive), Platform/Tools runtime | clicke-mac `vision`, `natural_language`, `data_detector`, `privacy_scan`; core `text`, `codes`, `tools`, `redact`, `privacy`; clicke `tools/` | 1 | done |
| Pro/Annotate (9.6k) | core `annotate`, `document::overlay`; clicke-mac `annotation_text`, `pasteboard::{write,read}_data`; clicke `annotate/` | 3 | done; whole image (document overlay) and layer scopes, the Annotate… tool (⌥⇧E); no render-ahead cache, no restart when the composition changes under a whole-image session |
| Editor Redaction (3k), Pro/Privacy (2k) | core `redact` (+ `region`, `effects`, `model`, `viewport`), `privacy`; clicke `redact/`, `privacy/` | 3 | done; Swift's unused FloatingPanel not ported; Undo/Redo stay enabled in the toolbar during Redact (beep) |
| Pro/Island (7k), Studio/IslandCenter | core `island`; clicke `island/`; clicke-mac `notch` | 2 | done; recording activities out |
| Pro/Library (5.9k), Studio/CaptureLibrary (1k) | core `library`; clicke-mac `library_store`; clicke `history/` | 2 | done; standalone History window (no Studio sidebar), no Quick Look |
| Pro/Capture Pin, Scrolling (2.6k) | core `pin`, `scrolling`; clicke-mac `events`, `scroll`, `spaces`; clicke `pin/`, `scrolling/` | 2 | done |
| Pro/Templates (3.5k) + director | core `templates`; clicke-ai (Ollama, Claude, Apple Intelligence via a Swift shim); clicke-mac `http`, `text_metrics`, `vision::salient_parts`; clicke `templates/` | 3 | done; the templates' words reach Annotate through `s.templates.annotations_hook` (set in `app::start`: Annotate's document overlay, in the template's undo step) |
| Pro/Posts (7k) | — | — | not ported: off in the Swift app; left out of the free app for now |
| Pro/Recording (18k) | — | — | not ported: hidden in the Swift app (`isRecordingOffered = false`); left out for now |
| Updates (Sparkle) | core `update`; clicke `updates/` | 4 | done without Sparkle: GitHub's latest release vs the running version, Check for Updates… (More Tools), daily automatic check (Settings ▸ General ▸ Updates, `SUEnableAutomaticChecks`, Sparkle's second-launch question); a newer version opens its release page, no install in place |
| Localizable.xcstrings (FR) | build-time FR table, `tr()` | 0 | done; the first preferred language the app has wins (like `Bundle.preferredLocalizations`) |
| Xcode target, Info.plist, InfoPlist.xcstrings, AppIcon, Onboarding/Videos | `scripts/bundle.sh`; `crates/clicke/{strings,assets}` | 3 | dev/official bundle, signed; no DMG or notarization step yet |

### Wave 1 notes (2026-12-14)

- Nothing has run on a real display yet: overlays, the selection, the HUD and the guide were
  checked headlessly only. First real run needs the Screen Recording permission.
- Hooks between areas: `s.capture.{present_hook, finished_hook, guided_hook}` (island, history,
  guide's first capture — wired), `tools::apply_shortcuts` (called by `shortcuts::apply`),
  `settings::dock::update` (editor, settings, guide, license window), `editor::document_changed`
  after any edit of `session.doc`, `onboarding::tour::{overlay, handle_key}` for the Studio.
- Packaging must copy the guide's films (`clické/…/*.mov`) into `Contents/Resources`.
- Keychain items written by the Swift-signed app may prompt when the Rust build reads them.

### Wave 2 notes (2026-12-14)

- French: `tr` = the main catalog (Swift's default table); `tr_pro` for strings Swift reads from
  `table: "Pro"` where the two catalogs disagree (23 keys). Check new code from `Pro/` for them.
- Island ↔ others: `s.capture.present_hook = island::present_hook`, toasts go to the notch first,
  `s.scrolling.activity_hook = island::scrolling_activity`, `island::capture_will_begin/did_end`
  around every grab, `s.island.hooks.show_history = history::show`. The shelf hooks go to
  `history::{shelf_items, shelf_action, add_to_shelf}` (Quick Look opens the editor instead).
- History: `s.capture.finished_hook = history::record_capture`; store under
  `~/Library/Application Support/<prefs domain>/History.noindex` (dev builds never touch the real
  app's). The Trash test is `#[ignore]` (it uses the real Trash).

### Wave 3 notes (2026-12-14)

- **Redact**: one `SESSION_MODES` line; leaving applies the areas off the UI thread as one undo
  step. `redact::review(s, item_id, source, crop, proposals, pixel_size, tx)` opens a review of
  proposed areas; nothing calls it yet (no tool hands one back, in Swift either).
  `effects::redact` returns `None` rather than an unredacted copy when rendering fails.
- **Smart Redaction**: `privacy::scan` / `privacy::check`; settings under `ProPrivacySettings` and
  `ProRedactionRules`. As in Swift, Copy/Share/Save/Export never run the check: only Redact's Find
  Sensitive Information (and the hidden Posts composer).
- ⌘1–⌘9 past the last mode goes on to the current mode (⌘9 is Redact's Zoom to Fit).
- **Templates**:
  - `clicke-ai` links a Swift shim for Apple Intelligence (FoundationModels, built by its
    `build.rs`); binaries that link it need `-Wl,-rpath,/usr/lib/swift` (set in `clicke-ai` and
    `clicke` build scripts) because Rust's 11.0 deployment target gives Swift Concurrency an
    `@rpath` install name.
  - Hooks: toolbar's Templates button and the gallery overlay (`templates::{toolbar_button, view}`
    in `editor/toolbar.rs`, `editor/studio.rs`), `ExportInput::{prepared_background, overlay}` in
    `editor/render.rs` for the previews, `s.templates.annotations_hook` for Annotate (the
    templates' words and marks as Swift's `AnnotationDocument` JSON; set in `app::start`).
  - No provider Settings: Swift's Claude key field is in Settings ▸ Posts, which Pro doesn't offer;
    the key is read from the keychain (`<domain>.posts` / `anthropic`), the engine choice is the
    gallery's "Ideas" picker (`TemplatesDirector`). Tests never reach a network or Ollama.

- **Annotate**:
  - Works on the whole image by default (Swift's canvas scope): `Document::overlays` holds
    Annotate's objects (`clicke_core::document::overlay`), drawn over the composition by
    `annotate::overlay::{view, export}` (hooks in `editor/stage.rs` and `ExportInput::new`).
    Hidden areas and magnifiers on the whole image read the composition they were applied over
    (kept with the overlay), not a fresh render as Swift does.
  - Hooks: `SESSION_MODES`, the inspector panel's Annotate page (popovers need the overlay
    layer), `editor::render::render_view` (full-resolution renders of a view), the island's drop
    targets test (Annotate's target is offered now).

### Done (2026-12-15)

The Swift sources, the Xcode project, the Swift tests, the license key tool and the Sparkle
release script are removed from this branch (they stay in `main`'s history). What the Rust app
still read from them moved into `crates/clicke`: `strings/` (the `.xcstrings` catalogs, Xcode's
format, still the source of the French table), `assets/AppIcon.iconset`, `assets/films`.

Left: a first real run on a Mac (`scripts/bundle.sh`, quit the installed Clické, grant Screen
Recording to "Clické Dev") and fixing what it shows; a DMG + notarization step for releases.
