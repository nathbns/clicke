//! Clické: a menu bar app that captures the screen and makes screenshots look good.
//!
//! The app is windowless at launch (a status item and global shortcuts); the Studio (editor) is
//! its primary window, every other window shares the same `Clicke` state, and overlays (area
//! selection, the notch island, toasts…) carry their own state. See MIGRATION.md.

mod alert;
mod annotate;
mod app;
mod capture;
mod editor;
mod history;
mod i18n;
mod island;
mod onboarding;
mod pin;
mod preview;
mod privacy;
mod redact;
mod scrolling;
mod settings;
mod shortcuts;
mod templates;
mod toast;
mod tools;
mod tray;
mod ui;
mod updates;

fn main() {
    rune::prewarm_gpu();
    app::run();
}
