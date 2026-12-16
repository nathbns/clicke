<p align="center">
  <img src="public/logo.png" width="128" height="128" alt="Clické">
</p>

# Clické

A macOS menu bar app to capture screenshots and make them look great: backgrounds, frames, shadows, annotations, and privacy tools to hide sensitive information before you share.

Clické is **free and open source**: no account, no license, no analytics. Since 4.0 it is written in Rust.

![The Studio](public/studio.png)

## Features

- **Capture** an area, a window or the full screen with global shortcuts, from the menu bar or from the **notch**: hover it to capture, find your recent captures and drop images on it.
- **Floating preview** after each capture: edit, copy, save, or drag the screenshot straight into another app.
- **The Studio**, one window with five modes:
  - **Style**: generated backgrounds, macOS wallpapers, your desktop wallpaper, your own image, colors and gradients; glass, border or macOS window frames; shadows, corners, padding, rotation and tilt; canvas sizes for social networks and standard ratios.
  - **Annotate**: arrows, shapes, text, highlights, numbered steps, spotlight, blur and more.
  - **Crop** any image of the canvas, without losing the original.
  - **Redact**: pixelate, blur or cover any area. **Find Sensitive Information** spots email addresses, phone numbers, card numbers, IBANs, keys and tokens.
  - **Text**: select and copy the text in the image.
- **Templates**: ready-made layouts whose words can be written for your screenshot by Apple Intelligence or Ollama, on your Mac.
- **History**: your recent captures, searchable by the text inside them, with favorites. Kept a month by default, or as long as you choose.
- **More tools**: Capture Text (the text of an area goes straight to the clipboard), Scan QR Code, Scrolling Capture for long pages, Capture Previous Area, Pin to Screen.
- Export as PNG or JPEG, copy to the clipboard, or drag the result out of the Studio. Undo and redo everything.
- English and French.

## Privacy

- **Your screenshots never leave your Mac.** Text recognition and sensitive-information detection use Apple's on-device frameworks. There's no analytics and no account.
- The only connection Clické makes on its own is the update check, once you allow it: it asks GitHub for the latest release. See [PRIVACY.md](PRIVACY.md).
- Global shortcuts use the system hot key API: Clické **doesn't monitor your keyboard** and doesn't need the Accessibility permission.

## Requirements

- macOS 26.1 or later
- The **Screen Recording** permission (System Settings > Privacy & Security > Screen & System Audio Recording). Clické asks for it the first time you capture.

## Installation

Download the latest version from the [Releases](https://github.com/nathbns/clicke/releases/latest) page and drag the app to your Applications folder.

Clické isn't notarized by Apple, so macOS blocks it the first time. Open it once, then go to System Settings > Privacy & Security and click **Open Anyway** next to the Clické message. Updates don't ask again.

## Usage

### Global shortcuts

| Action | Default |
|--------|---------|
| Capture area | ⌥⇧4 |
| Capture window | ⌥⇧T |
| Capture full screen | ⌥⇧3 |
| Capture text | ⌥⇧1 |
| Scrolling capture | ⌥⇧S |
| Capture an area and annotate it | ⌥⇧E |

Shortcuts can be changed in Settings. If another app already uses one, Settings tells you.

### In the Studio

| Action | Shortcut |
|--------|----------|
| Style, Annotate, Crop, Redact, Text | ⌘1 to ⌘5 |
| Crop the selected image | ⌘K |
| Select the text in the image | ⇧⌘T |
| Copy the image | ⌘C |
| Save | ⌘S |
| Undo / Redo | ⌘Z / ⇧⌘Z |
| Move the selected image | Arrow keys (⇧ for 10 pt) |
| Delete the selected image | ⌫ |

Drop images onto the canvas to add them as layers.

## Building from Source

Clické is written in Rust with the [Rune](https://github.com/anomalyco/rune) UI framework.

### Prerequisites

- macOS 26.1 or later, Xcode 26 command line tools (the Apple Intelligence bridge is a small Swift file)
- [rustup](https://rustup.rs): the toolchain in `rust-toolchain.toml` installs itself

### Steps

```bash
git clone https://github.com/nathbns/clicke.git
cd clicke
cargo test -p clicke-core -p clicke-mac -p clicke-ai -p clicke
scripts/bundle.sh          # build/bundle/Clické Dev.app
```

`cargo run -p clicke` also runs it, unbundled (grant Screen Recording to your terminal). Headless
checks: `target/debug/clicke --snap out.png --scene <name> --scale 2`. See
[scripts/README.md](scripts/README.md) for the app bundle and signing.

## Project Structure

```
crates/
├── clicke-core/   Platform-free model: settings, styles, documents, annotations, redaction,
│                  templates, history index, island state. Unit-tested, no unsafe code.
├── clicke-mac/    macOS services through objc2: capture, Vision, pasteboard, preferences…
├── clicke-ai/     Words for templates: Apple Intelligence, Ollama, Claude (your own key)
└── clicke/        The app: windows, overlays, Studio, Settings, notch, history
scripts/           App bundle and signing
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Copyright © 2025–2026 Nathan Ben Soussan.

Clické is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 3 or (at your option) any later version. See [LICENSE](LICENSE).

In short: you can use, study, change and share Clické. Anyone who distributes it, changed or not, must do so under the same license and with the full source code.

Versions up to 4.0.0 were released under the MIT License.

### Name and logo

The license covers the code, not the Clické name or its logo. Forks are welcome under another name and with another icon, but they may not be published or sold as Clické.
