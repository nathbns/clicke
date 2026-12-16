//! Generic passwords in the login keychain, under one service name (the Swift
//! `KeychainItemStore`): the license is stored here.
//!
//! The app isn't sandboxed and has no keychain access group, so it uses the file-based login
//! keychain, whose access list is bound to the app's code signature. Reads never show any UI:
//! a locked keychain fails instead of asking for the password (at launch, after a wake).

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, rc::Retained};
use objc2_core_foundation::{CFData, CFDictionary, CFRetained, CFString, CFType};

type OSStatus = i32;
const ERR_SEC_SUCCESS: OSStatus = 0;
const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: Option<&'static CFString>;
    static kSecClassGenericPassword: Option<&'static CFString>;
    static kSecAttrService: Option<&'static CFString>;
    static kSecAttrAccount: Option<&'static CFString>;
    static kSecAttrLabel: Option<&'static CFString>;
    static kSecValueData: Option<&'static CFString>;
    static kSecReturnData: Option<&'static CFString>;
    static kSecMatchLimit: Option<&'static CFString>;
    static kSecMatchLimitOne: Option<&'static CFString>;
    static kSecUseAuthenticationContext: Option<&'static CFString>;
    fn SecItemCopyMatching(query: &CFDictionary, result: *mut *const c_void) -> OSStatus;
    fn SecItemAdd(attributes: &CFDictionary, result: *mut *const c_void) -> OSStatus;
    fn SecItemUpdate(query: &CFDictionary, attributes: &CFDictionary) -> OSStatus;
    fn SecItemDelete(query: &CFDictionary) -> OSStatus;
}

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

/// A keychain call failed with this `OSStatus` (never "no item").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeychainError(pub i32);

/// The keychain constants (all present on every supported macOS).
fn key(k: Option<&'static CFString>) -> &'static CFString {
    k.expect("Security framework constant")
}

/// An `LAContext` with `interactionNotAllowed`, so a locked keychain fails instead of prompting.
fn no_ui_context() -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"LAContext")?;
    // SAFETY: `+new` on LAContext returns a retained instance; `setInteractionNotAllowed:` takes
    // a BOOL and exists since macOS 10.11.
    unsafe {
        let context: Retained<AnyObject> = msg_send![class, new];
        let _: () = msg_send![&*context, setInteractionNotAllowed: Bool::YES];
        Some(context)
    }
}

/// Builds the base query of `(service, account)`, plus `extra` pairs.
fn query(service: &str, account: &str, allows_ui: bool, extra: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let service = CFString::from_str(service);
    let account = CFString::from_str(account);
    // SAFETY: reading framework constants (immutable statics set by the dynamic linker).
    let (class_key, class_value, service_key, account_key, context_key) =
        unsafe { (key(kSecClass), key(kSecClassGenericPassword), key(kSecAttrService), key(kSecAttrAccount), key(kSecUseAuthenticationContext)) };
    let mut keys: Vec<&CFString> = vec![class_key, service_key, account_key];
    let mut values: Vec<&CFType> = vec![class_value, &service, &account];
    let context = if allows_ui { None } else { no_ui_context() };
    if let Some(context) = &context {
        keys.push(context_key);
        // SAFETY: an Objective-C object is a valid CFType for CFRetain/CFRelease (the dictionary
        // only retains and releases it).
        values.push(unsafe { &*(Retained::as_ptr(context) as *const CFType) });
    }
    for (k, v) in extra {
        keys.push(k);
        values.push(v);
    }
    CFDictionary::from_slices(&keys, &values)
}

/// The item's data, or `None` when there is none. Fails when the keychain can't be read right
/// now (locked, access denied). Never shows any UI.
pub fn read(service: &str, account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
    // SAFETY: framework constants.
    let (return_data, match_limit, limit_one) = unsafe { (key(kSecReturnData), key(kSecMatchLimit), key(kSecMatchLimitOne)) };
    let yes = objc2_core_foundation::CFBoolean::new(true);
    let q = query(service, account, false, &[(return_data, yes), (match_limit, limit_one)]);
    let mut result: *const c_void = std::ptr::null();
    // SAFETY: valid query dictionary and out pointer; on success `result` is a +1 CFData.
    let status = unsafe { SecItemCopyMatching(q.as_opaque(), &mut result) };
    match status {
        ERR_SEC_SUCCESS => {
            let Some(ptr) = NonNull::new(result.cast_mut().cast::<CFType>()) else { return Err(KeychainError(-26275)) };
            // SAFETY: `SecItemCopyMatching` returns a retained object we now own.
            let object = unsafe { CFRetained::from_raw(ptr) };
            object.downcast_ref::<CFData>().map(|d| Some(d.to_vec())).ok_or(KeychainError(-26275))
        }
        ERR_SEC_ITEM_NOT_FOUND => Ok(None),
        other => Err(KeychainError(other)),
    }
}

/// Writes (or deletes, for `None`) the item. `allows_ui`: the keychain may ask the user to unlock
/// it, only for changes the user asked for.
pub fn write(service: &str, account: &str, label: &str, data: Option<&[u8]>, allows_ui: bool) -> Result<(), KeychainError> {
    let Some(data) = data else {
        let q = query(service, account, allows_ui, &[]);
        // SAFETY: valid query dictionary.
        let status = unsafe { SecItemDelete(q.as_opaque()) };
        return if matches!(status, ERR_SEC_SUCCESS | ERR_SEC_ITEM_NOT_FOUND) { Ok(()) } else { Err(KeychainError(status)) };
    };
    let bytes = CFData::from_bytes(data);
    // SAFETY: framework constants.
    let (value_key, label_key) = unsafe { (key(kSecValueData), key(kSecAttrLabel)) };
    let q = query(service, account, allows_ui, &[]);
    let update = CFDictionary::<CFString, CFType>::from_slices(&[value_key], &[&bytes]);
    // SAFETY: valid query and attribute dictionaries.
    let mut status = unsafe { SecItemUpdate(q.as_opaque(), update.as_opaque()) };
    if status == ERR_SEC_ITEM_NOT_FOUND {
        let label = CFString::from_str(label);
        let item = query(service, account, allows_ui, &[(value_key, &bytes), (label_key, &label)]);
        // SAFETY: valid attributes dictionary; no result requested.
        status = unsafe { SecItemAdd(item.as_opaque(), std::ptr::null_mut()) };
    }
    if status == ERR_SEC_SUCCESS { Ok(()) } else { Err(KeychainError(status)) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_item_is_none() {
        // Read-only: tests never write to the user's keychain.
        assert_eq!(super::read("nat.clicke-.tests.missing", "license"), Ok(None));
    }
}
