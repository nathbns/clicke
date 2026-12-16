//! App-modal alerts, one at a time (the Swift `ModalAlert`): each runs as soon as the event loop
//! is free, after any alert already on screen, in front of the other apps (Clické may run
//! without a Dock icon). Uses Rune's `MessageDialog` (`NSAlert`).

use std::cell::RefCell;
use std::collections::VecDeque;

use rune::{MessageButton, MessageDialog, Tx};

use crate::app::Clicke;

/// What to do with the clicked button's index (`None`: dismissed, or no alerts in this run).
pub type Done = Box<dyn FnOnce(&mut Clicke, Option<usize>, &mut Tx)>;

struct Request {
    dialog: MessageDialog,
    done: Done,
}

thread_local! {
    static PENDING: RefCell<VecDeque<Request>> = const { RefCell::new(VecDeque::new()) };
    static RUNNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// An alert: a bold title, an informative message and buttons (the first is the default).
pub fn dialog(title: impl Into<String>, message: impl Into<String>, buttons: Vec<MessageButton>) -> MessageDialog {
    let message: String = message.into();
    let mut d = MessageDialog::new(title.into()).buttons(buttons);
    if !message.is_empty() {
        d = d.detail(message);
    }
    d
}

/// Shows `dialog` once the event loop is free, then calls `done` with the clicked button.
pub fn present(s: &mut Clicke, tx: &mut Tx, dialog: MessageDialog, done: impl FnOnce(&mut Clicke, Option<usize>, &mut Tx) + 'static) {
    let Some(handle) = s.handle.clone() else {
        // Tests and headless runs: no alerts.
        done(s, None, tx);
        return;
    };
    PENDING.with(|p| p.borrow_mut().push_back(Request { dialog, done: Box::new(done) }));
    handle.update(run_next);
}

fn run_next(s: &mut Clicke, tx: &mut Tx) {
    if RUNNING.get() {
        return;
    }
    let Some(request) = PENDING.with(|p| p.borrow_mut().pop_front()) else { return };
    RUNNING.set(true);
    clicke_mac::system::activate_app();
    let clicked = request.dialog.show();
    RUNNING.set(false);
    (request.done)(s, clicked, tx);
    if PENDING.with(|p| !p.borrow().is_empty())
        && let Some(handle) = &s.handle
    {
        handle.update(run_next);
    }
}
