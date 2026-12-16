# Contributing to Clické

## Ways to Contribute

- Report bugs by opening an issue
- Suggest features
- Improve documentation
- Submit code via pull requests

## Development Setup

### Prerequisites

- macOS 26.1 or later
- Xcode 26 command line tools
- [rustup](https://rustup.rs): the toolchain pinned in `rust-toolchain.toml` installs itself

### Getting Started

1. Fork the repository on GitHub, then clone your fork:
   ```bash
   git clone https://github.com/YOUR_USERNAME/clicke.git
   cd clicke
   ```

2. Run the tests:
   ```bash
   cargo test -p clicke-core -p clicke-mac -p clicke-ai -p clicke
   ```

3. Build the app and open it:
   ```bash
   scripts/bundle.sh --debug
   open "build/bundle/Clické Dev.app"
   ```

The development app has its own bundle identifier, preferences and history, so it never touches
an installed Clické.

## Code Guidelines

- `clicke-core` holds the model and stays free of macOS: put logic there, with unit tests.
- `clicke-mac` wraps the macOS APIs (through `objc2`); `clicke` is the UI, built with
  [Rune](https://github.com/anomalyco/rune).
- `cargo build` must stay free of warnings.
- User-facing strings are English literals passed through `tr("…")`; the French catalog
  translates them.
- Keep motion sober and the Studio's layout fixed: the inspector stays docked, the canvas fits
  the window.
- Headless snapshots help check a UI change without a screen:
  `target/debug/clicke --snap out.png --scene <name> --theme dark --scale 2`.

### Project Structure

```
crates/
├── clicke-core/   Platform-free model: settings, styles, documents, annotations, redaction,
│                  templates, history index, island state
├── clicke-mac/    macOS services: capture, Vision, pasteboard, preferences…
├── clicke-ai/     Words for templates: Apple Intelligence, Ollama, Claude
└── clicke/        The app: windows, overlays, Studio, Settings, notch, history
scripts/           App bundle and signing
```

### Commit Messages

Use clear, descriptive commit messages that say what changes for the user, for example
"Redact: blur keeps the image's edges".

## Pull Request Process

1. Create a branch for your change:
   ```bash
   git checkout -b your-change
   ```
2. Make your changes, run the tests and try the app.
3. Push to your fork and open a pull request on GitHub.

### PR Checklist

- Tests pass and the build has no warnings
- The change has been tried in the app on macOS
- Documentation updated if needed

## Reporting Issues

### Bug Reports

Include:
- macOS version and Clické version
- Steps to reproduce
- Expected vs actual behavior
- Screenshots if applicable

### Feature Requests

Include:
- Use case description
- Expected behavior
- Mockups if possible

## License

By contributing, you agree that your contributions will be licensed under the GNU General Public License, version 3 or later.
