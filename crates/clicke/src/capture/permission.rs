//! What happens when Clické can't record the screen (port of
//! `ScreenRecordingPermission.handleMissingAccess`): macOS's own prompt the first time, then
//! an alert pointing to System Settings.

use rune::{MessageButton, MessageDialog, Tx};

use crate::app::Clicke;
use crate::i18n::tr;

/// Asks for the Screen Recording permission: macOS's prompt the first time; afterwards (macOS
/// doesn't ask twice) an alert explaining where to turn it on, which opens System Settings.
pub fn handle_missing_access(s: &mut Clicke, tx: &mut Tx) {
    let _ = (s, tx);
    if !clicke_mac::permission::was_requested() {
        clicke_mac::permission::request();
        return;
    }
    clicke_mac::workspace::activate_from(clicke_mac::workspace::frontmost_other_app());
    let alert = MessageDialog::warning(tr("Allow Clické to Record Your Screen"))
        .detail(tr("Clické needs Screen Recording permission to take screenshots. Turn on Clické in System Settings > Privacy & Security > Screen & System Audio Recording. macOS may ask you to quit and reopen Clické."))
        .button(MessageButton::default_action(tr("Open System Settings")))
        .button(MessageButton::cancel(tr("Not Now")));
    if alert.show() == Some(0) {
        clicke_mac::permission::request();
    }
}
