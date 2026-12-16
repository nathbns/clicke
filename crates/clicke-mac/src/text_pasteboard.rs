//! Text the tools copy (Swift `PasteboardWriter.writeText`): secrets copied concealed (this Mac
//! only, skipped by clipboard managers), and tables or Markdown with their typed flavor so
//! Numbers, Excel or editors paste them natively.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardContentsOptions, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSString};

/// Clipboard managers skip items with these types (nspasteboard.org).
const CONCEALED: &str = "org.nspasteboard.ConcealedType";
const TRANSIENT: &str = "org.nspasteboard.TransientType";

/// The typed flavor written next to plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    Tsv,
    Csv,
    Markdown,
}

impl Flavor {
    fn uti(self) -> &'static str {
        match self {
            Flavor::Tsv => "public.utf8-tab-separated-values-text",
            Flavor::Csv => "public.comma-separated-values-text",
            Flavor::Markdown => "net.daringfireball.markdown",
        }
    }
}

/// Replaces the clipboard with `text`. `concealed`: a secret, kept on this Mac (no Universal
/// Clipboard) and marked so clipboard managers skip it. `false` when it couldn't be written.
pub fn write_text(text: &str, concealed: bool) -> bool {
    let item = text_item(text);
    if concealed {
        item.setString_forType(&NSString::new(), &NSString::from_str(CONCEALED));
        item.setString_forType(&NSString::new(), &NSString::from_str(TRANSIENT));
    }
    let pasteboard = NSPasteboard::generalPasteboard();
    if concealed {
        pasteboard.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    } else {
        pasteboard.clearContents();
    }
    write(&pasteboard, item)
}

/// Replaces the clipboard with `text` as plain text plus `flavor`.
pub fn write_typed(text: &str, flavor: Option<Flavor>) -> bool {
    let item = text_item(text);
    if let Some(flavor) = flavor {
        item.setString_forType(&NSString::from_str(text), &NSString::from_str(flavor.uti()));
    }
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    write(&pasteboard, item)
}

fn text_item(text: &str) -> Retained<NSPasteboardItem> {
    let item = NSPasteboardItem::new();
    // SAFETY: a valid static pasteboard type.
    item.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
    item
}

fn write(pasteboard: &NSPasteboard, item: Retained<NSPasteboardItem>) -> bool {
    let objects = NSArray::from_retained_slice(&[ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)]);
    pasteboard.writeObjects(&objects)
}
