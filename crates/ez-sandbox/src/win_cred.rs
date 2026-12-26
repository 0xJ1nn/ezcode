//! Windows Credential Manager entries for generic secrets.

use std::ffi::c_void;
use std::ptr;
use std::slice;

const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const ERROR_NOT_FOUND: i32 = 1168;
const MAX_BLOB_BYTES: usize = 5 * 512;

#[repr(C)]
struct FileTime {
    low: u32,
    high: u32,
}

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target_name: *mut u16,
    comment: *mut u16,
    last_written: FileTime,
    credential_blob_size: u32,
    credential_blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    target_alias: *mut u16,
    user_name: *mut u16,
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn CredReadW(target: *const u16, kind: u32, flags: u32, credential: *mut *mut Credential) -> i32;
    fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(buffer: *mut c_void);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// Reads the secret saved under `target`. `None` when nothing is saved there.
pub fn read(target: &str) -> Result<Option<String>, String> {
    let target = wide(target);
    let mut raw: *mut Credential = ptr::null_mut();
    // SAFETY: target is NUL-terminated UTF-16 and raw is a valid out pointer; CredReadW writes a CredFree-owned credential or leaves raw null.
    let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
    if ok == 0 {
        let error = last_error();
        if error == ERROR_NOT_FOUND {
            return Ok(None);
        }
        return Err(format!(
            "Windows Credential Manager could not read the key (error {error})"
        ));
    }
    if raw.is_null() {
        return Err("Windows Credential Manager returned no key".to_owned());
    }
    // SAFETY: raw came from a successful CredReadW and is non-null; the credential is freed once below.
    let credential = unsafe { &*raw };
    let size = credential.credential_blob_size as usize;
    let blob = if credential.credential_blob.is_null() || size == 0 {
        &[][..]
    } else {
        // SAFETY: CredReadW returned a blob of credential_blob_size bytes at credential_blob.
        unsafe { slice::from_raw_parts(credential.credential_blob, size) }
    };
    let secret = String::from_utf8(blob.to_vec()).map_err(|_| "the saved key is not valid UTF-8".to_owned());
    // SAFETY: raw came from CredReadW and has not been freed yet.
    unsafe { CredFree(raw.cast()) };
    let secret = secret?;
    Ok((!secret.is_empty()).then_some(secret))
}

/// Saves `secret` under `target` for the current user.
pub fn write(target: &str, user: &str, secret: &str) -> Result<(), String> {
    let blob = secret.as_bytes();
    if blob.len() > MAX_BLOB_BYTES {
        return Err("the key is too long for Windows Credential Manager".to_owned());
    }
    let target = wide(target);
    let user = wide(user);
    let credential = Credential {
        flags: 0,
        kind: CRED_TYPE_GENERIC,
        target_name: target.as_ptr().cast_mut(),
        comment: ptr::null_mut(),
        last_written: FileTime { low: 0, high: 0 },
        credential_blob_size: blob.len() as u32,
        credential_blob: blob.as_ptr().cast_mut(),
        persist: CRED_PERSIST_LOCAL_MACHINE,
        attribute_count: 0,
        attributes: ptr::null_mut(),
        target_alias: ptr::null_mut(),
        user_name: user.as_ptr().cast_mut(),
    };
    // SAFETY: every pointer in credential points to a live buffer for the duration of the call.
    let ok = unsafe { CredWriteW(&credential, 0) };
    if ok == 0 {
        let error = last_error();
        return Err(format!(
            "Windows Credential Manager could not save the key (error {error})"
        ));
    }
    Ok(())
}

/// Removes `target`. Removing one that is not there succeeds.
pub fn delete(target: &str) -> Result<(), String> {
    let target = wide(target);
    // SAFETY: target is NUL-terminated UTF-16.
    let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok == 0 {
        let error = last_error();
        if error == ERROR_NOT_FOUND {
            return Ok(());
        }
        return Err(format!(
            "Windows Credential Manager could not remove the key (error {error})"
        ));
    }
    Ok(())
}
