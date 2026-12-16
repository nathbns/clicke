//! The general pasteboard: images (PNG + TIFF, as Clické 3 wrote them), text, files.
//! Main thread or not: NSPasteboard is thread-safe for these calls.

use clicke_core::image::Bitmap;
use clicke_core::style::{ExportFormat, file_url_to_path, path_to_file_url};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardTypeTIFF};
use objc2_foundation::{NSData, NSString};

use crate::imageio;

fn general() -> objc2::rc::Retained<NSPasteboard> { NSPasteboard::generalPasteboard() }

/// Puts an image on the clipboard as PNG and TIFF. `false` if it couldn't be encoded.
pub fn write_image(bitmap: &Bitmap) -> bool {
    let Ok(png) = imageio::encode(bitmap, ExportFormat::Png, 1.0) else { return false };
    write_png(&png, imageio::to_tiff(bitmap).as_deref())
}

/// Puts already-encoded PNG bytes (and optionally TIFF) on the clipboard.
pub fn write_png(png: &[u8], tiff: Option<&[u8]>) -> bool {
    let pb = general();
    pb.clearContents();
    // SAFETY: valid static pasteboard types.
    let ok = pb.setData_forType(Some(&NSData::with_bytes(png)), unsafe { NSPasteboardTypePNG });
    if let Some(tiff) = tiff {
        // SAFETY: valid static pasteboard type.
        pb.setData_forType(Some(&NSData::with_bytes(tiff)), unsafe { NSPasteboardTypeTIFF });
    }
    ok
}

pub fn write_text(text: &str) -> bool {
    let pb = general();
    pb.clearContents();
    // SAFETY: valid static pasteboard type.
    pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
}

/// Puts a file on the clipboard (Finder pastes the file).
pub fn write_file(path: &std::path::Path) -> bool {
    let pb = general();
    pb.clearContents();
    let url = path_to_file_url(&path.to_string_lossy());
    // SAFETY: valid static pasteboard type.
    pb.setString_forType(&NSString::from_str(&url), unsafe { NSPasteboardTypeFileURL })
}

/// Increases each time anything changes the clipboard.
pub fn change_count() -> isize { general().changeCount() }

/// Whether the clipboard holds an image or an image file (types only, nothing decoded).
pub fn has_image() -> bool {
    let pb = general();
    // SAFETY: valid static pasteboard types.
    let direct = unsafe { pb.dataForType(NSPasteboardTypePNG).is_some() || pb.dataForType(NSPasteboardTypeTIFF).is_some() };
    direct || image_file().is_some()
}

/// The first file on the clipboard, if it's an image file (Finder also puts the file's icon
/// as TIFF: the file itself is what the user means).
pub fn image_file() -> Option<std::path::PathBuf> {
    // SAFETY: valid static pasteboard type.
    let url = general().stringForType(unsafe { NSPasteboardTypeFileURL })?.to_string();
    let path = std::path::PathBuf::from(file_url_to_path(&url));
    let head = std::fs::read(&path).ok()?;
    imageio::is_image_data(&head).then_some(path)
}

/// The clipboard image: an image file's contents first, else PNG, else TIFF data.
pub fn read_image() -> Option<Bitmap> {
    if let Some(path) = image_file() {
        return imageio::decode_file(&path).ok();
    }
    let pb = general();
    // SAFETY: valid static pasteboard types.
    let data = unsafe { pb.dataForType(NSPasteboardTypePNG).or_else(|| pb.dataForType(NSPasteboardTypeTIFF)) }?;
    imageio::decode(&data.to_vec()).ok()
}

pub fn read_text() -> Option<String> {
    // SAFETY: valid static pasteboard type.
    general().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string())
}

/// Puts `bytes` on the clipboard as the private type `kind` (a reverse-DNS type, such as
/// `com.clicke.annotations`), replacing what was there.
pub fn write_data(kind: &str, bytes: &[u8]) -> bool {
    let pb = general();
    pb.clearContents();
    pb.setData_forType(Some(&NSData::with_bytes(bytes)), &NSString::from_str(kind))
}

/// The clipboard's data of the private type `kind`, if it has some.
pub fn read_data(kind: &str) -> Option<Vec<u8>> { general().dataForType(&NSString::from_str(kind)).map(|d| d.to_vec()) }

// MARK: - PNG now, TIFF when asked

use objc2_app_kit::{NSPasteboardItem, NSPasteboardItemDataProvider, NSPasteboardType};
use objc2::DefinedClass;
use objc2_foundation::{NSObject, NSObjectProtocol};

struct LazyTiffIvars {
    bitmap: Bitmap,
}

objc2::define_class!(
    /// Hands the TIFF of a capture out only when an app asks for it (encoding a 5K capture as
    /// TIFF takes a while, and most apps take the PNG).
    #[unsafe(super(NSObject))]
    #[name = "ClickeLazyTIFFProvider"]
    #[ivars = LazyTiffIvars]
    struct LazyTiffProvider;

    unsafe impl NSObjectProtocol for LazyTiffProvider {}

    unsafe impl NSPasteboardItemDataProvider for LazyTiffProvider {
        #[unsafe(method(pasteboard:item:provideDataForType:))]
        fn provide(&self, _pasteboard: Option<&NSPasteboard>, item: &NSPasteboardItem, kind: &NSPasteboardType) {
            if let Some(tiff) = imageio::to_tiff(&self.ivars().bitmap) {
                item.setData_forType(&NSData::with_bytes(&tiff), kind);
            }
        }

        #[unsafe(method(pasteboardFinishedWithDataProvider:))]
        fn finished(&self, _pasteboard: &NSPasteboard) {
            PROVIDERS.with(|p| p.borrow_mut().retain(|kept| !std::ptr::eq(&**kept, self)));
        }
    }
);

thread_local! {
    /// Providers the pasteboard still uses (it doesn't retain them).
    static PROVIDERS: std::cell::RefCell<Vec<objc2::rc::Retained<LazyTiffProvider>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Puts a capture on the clipboard: its PNG now, a TIFF made from `bitmap` only if an app asks
/// for one. Main thread (the pasteboard asks there); elsewhere the TIFF is made right away.
pub fn write_png_lazy_tiff(png: &[u8], bitmap: &Bitmap) -> bool {
    if objc2::MainThreadMarker::new().is_none() {
        return write_png(png, imageio::to_tiff(bitmap).as_deref());
    }
    use objc2::AllocAnyThread;
    let provider = LazyTiffProvider::alloc().set_ivars(LazyTiffIvars { bitmap: bitmap.clone() });
    // SAFETY: `NSObject`'s `init` on a freshly allocated instance with its ivars set.
    let provider: objc2::rc::Retained<LazyTiffProvider> = unsafe { objc2::msg_send![super(provider), init] };
    let item = NSPasteboardItem::new();
    // SAFETY: valid static pasteboard types.
    let (png_type, tiff_type) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeTIFF) };
    let wrote_png = item.setData_forType(&NSData::with_bytes(png), png_type);
    let types = objc2_foundation::NSArray::from_slice(&[tiff_type]);
    let wrote_tiff = item.setDataProvider_forTypes(objc2::runtime::ProtocolObject::from_ref(&*provider), &types);
    let pb = general();
    pb.clearContents();
    let item = objc2::runtime::ProtocolObject::from_retained(item);
    let wrote = wrote_png && pb.writeObjects(&objc2_foundation::NSArray::from_retained_slice(&[item]));
    if wrote && wrote_tiff {
        PROVIDERS.with(|p| p.borrow_mut().push(provider));
    }
    wrote
}
