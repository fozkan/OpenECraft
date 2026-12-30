use super::{CredentialError, Operation};
use std::ffi::{c_int, c_void};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::{ptr, slice};
use zeroize::{Zeroize, Zeroizing};

type OSStatus = i32;
type SecKeychainRef = *mut c_void;
type SecKeychainItemRef = *mut c_void;
type SecRandomRef = *const c_void;

const ERR_SEC_SUCCESS: OSStatus = 0;
const ERR_SEC_DUPLICATE_ITEM: OSStatus = -25299;
const ERR_SEC_ITEM_NOT_FOUND: OSStatus = -25300;
const ERR_SEC_PARAM: OSStatus = -50;
const ERR_SEC_DECODE: OSStatus = -26275;
const MAX_CREDENTIAL_BYTES: usize = 64 * 1024;
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const ETIMEDOUT: u32 = 60;
/// How long another program may hold a lock, as on Windows.
const LOCK_WAIT: Duration = Duration::from_secs(30);

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecRandomDefault: SecRandomRef;
    fn SecRandomCopyBytes(rnd: SecRandomRef, count: usize, bytes: *mut u8) -> OSStatus;
    fn SecKeychainFindGenericPassword(
        keychain_or_array: *const c_void,
        service_name_length: u32,
        service_name: *const u8,
        account_name_length: u32,
        account_name: *const u8,
        password_length: *mut u32,
        password_data: *mut *mut c_void,
        item_ref: *mut SecKeychainItemRef,
    ) -> OSStatus;
    fn SecKeychainAddGenericPassword(
        keychain: SecKeychainRef,
        service_name_length: u32,
        service_name: *const u8,
        account_name_length: u32,
        account_name: *const u8,
        password_length: u32,
        password_data: *const c_void,
        item_ref: *mut SecKeychainItemRef,
    ) -> OSStatus;
    fn SecKeychainItemModifyAttributesAndData(
        item_ref: SecKeychainItemRef,
        attr_list: *const c_void,
        length: u32,
        data: *const c_void,
    ) -> OSStatus;
    fn SecKeychainItemDelete(item_ref: SecKeychainItemRef) -> OSStatus;
    fn SecKeychainItemFreeContent(attr_list: *const c_void, data: *mut c_void) -> OSStatus;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
}

extern "C" {
    fn flock(fd: c_int, operation: c_int) -> c_int;
}

fn sec_error(operation: Operation, status: OSStatus) -> CredentialError {
    CredentialError { operation, code: status as u32 }
}

fn io_error(operation: Operation, err: std::io::Error) -> CredentialError {
    CredentialError { operation, code: err.raw_os_error().unwrap_or(1) as u32 }
}

struct FileLock {
    _file: File,
}

impl FileLock {
    fn acquire(name: &str, operation: Operation) -> Result<Self, CredentialError> {
        let path: PathBuf = std::env::temp_dir().join(format!("{name}.lock"));
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| io_error(operation, e))?;
        let started = Instant::now();
        loop {
            let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
            if rc == 0 {
                return Ok(Self { _file: file });
            }
            let err = std::io::Error::last_os_error();
            match err.kind() {
                std::io::ErrorKind::Interrupted => {}
                std::io::ErrorKind::WouldBlock if started.elapsed() >= LOCK_WAIT => {
                    return Err(CredentialError { operation, code: ETIMEDOUT });
                }
                std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(5)),
                _ => return Err(io_error(operation, err)),
            }
        }
    }
}

struct TargetLock {
    _target: FileLock,
    _store: FileLock,
}

impl TargetLock {
    fn acquire(target: &str, operation: Operation) -> Result<Self, CredentialError> {
        let hash = crate::update::sha256(target.to_ascii_lowercase().as_bytes());
        let store = FileLock::acquire("openecraft-credentials-store", operation)?;
        let target = FileLock::acquire(&format!("openecraft-credentials-{hash}"), operation)?;
        Ok(Self { _target: target, _store: store })
    }
}

/// Held while a sign-in with Cloudflare Access is renewed, by every program of the user.
pub struct RenewalLock {
    _lock: FileLock,
}

pub fn renewal_lock(target: &str) -> Result<RenewalLock, CredentialError> {
    let hash = crate::update::sha256(target.to_ascii_lowercase().as_bytes());
    Ok(RenewalLock { _lock: FileLock::acquire(&format!("openecraft-renew-{hash}"), Operation::Save)? })
}

struct KeychainData {
    ptr: *mut c_void,
    len: usize,
}

impl Drop for KeychainData {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() {
                if self.len > 0 {
                    slice::from_raw_parts_mut(self.ptr.cast::<u8>(), self.len).zeroize();
                }
                SecKeychainItemFreeContent(ptr::null(), self.ptr);
            }
        }
    }
}

struct KeychainItem(SecKeychainItemRef);

impl Drop for KeychainItem {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                CFRelease(self.0.cast());
            }
        }
    }
}

pub fn load(target: &str) -> Result<Option<String>, CredentialError> {
    let _lock = TargetLock::acquire(target, Operation::Read)?;
    load_unlocked(target)
}

fn load_unlocked(target: &str) -> Result<Option<String>, CredentialError> {
    let Ok(service_len) = u32::try_from(target.len()) else {
        return Err(sec_error(Operation::Read, ERR_SEC_PARAM));
    };
    let mut len: u32 = 0;
    let mut data: *mut c_void = ptr::null_mut();
    let status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null(),
            service_len,
            target.as_ptr(),
            0,
            ptr::null(),
            &mut len,
            &mut data,
            ptr::null_mut(),
        )
    };
    if status == ERR_SEC_ITEM_NOT_FOUND {
        return Ok(None);
    }
    if status != ERR_SEC_SUCCESS {
        return Err(sec_error(Operation::Read, status));
    }
    let guard = KeychainData { ptr: data, len: len as usize };
    if guard.len == 0 {
        return Ok(None);
    }
    if guard.ptr.is_null() || guard.len > MAX_CREDENTIAL_BYTES {
        return Err(sec_error(Operation::Read, ERR_SEC_DECODE));
    }
    let bytes = unsafe { slice::from_raw_parts(guard.ptr.cast::<u8>(), guard.len) };
    let token = std::str::from_utf8(bytes)
        .map_err(|_| sec_error(Operation::Read, ERR_SEC_DECODE))?
        .to_owned();
    Ok((!token.trim().is_empty()).then_some(token))
}

/// Fills the buffer from the random number generator of the system.
pub fn random(buffer: &mut [u8]) -> bool {
    unsafe { SecRandomCopyBytes(kSecRandomDefault, buffer.len(), buffer.as_mut_ptr()) == ERR_SEC_SUCCESS }
}

pub fn save(target: &str, token: &str, user: &str) -> Result<bool, CredentialError> {
    if token.len() > MAX_CREDENTIAL_BYTES {
        return Err(sec_error(Operation::Save, ERR_SEC_PARAM));
    }
    let Ok(service_len) = u32::try_from(target.len()) else {
        return Err(sec_error(Operation::Save, ERR_SEC_PARAM));
    };
    let Ok(account_len) = u32::try_from(user.len()) else {
        return Err(sec_error(Operation::Save, ERR_SEC_PARAM));
    };
    let _lock = TargetLock::acquire(target, Operation::Save)?;
    let secret = Zeroizing::new(token.as_bytes().to_vec());
    let mut item_ref: SecKeychainItemRef = ptr::null_mut();
    let find_status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null(),
            service_len,
            target.as_ptr(),
            0,
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut item_ref,
        )
    };
    if find_status == ERR_SEC_SUCCESS && !item_ref.is_null() {
        let item = KeychainItem(item_ref);
        let status = unsafe {
            SecKeychainItemModifyAttributesAndData(
                item.0,
                ptr::null(),
                secret.len() as u32,
                secret.as_ptr().cast(),
            )
        };
        return if status == ERR_SEC_SUCCESS { Ok(true) } else { Err(sec_error(Operation::Save, status)) };
    }
    if find_status != ERR_SEC_ITEM_NOT_FOUND {
        return Err(sec_error(Operation::Save, find_status));
    }
    let status = unsafe {
        SecKeychainAddGenericPassword(
            ptr::null_mut(),
            service_len,
            target.as_ptr(),
            account_len,
            user.as_ptr(),
            secret.len() as u32,
            secret.as_ptr().cast(),
            ptr::null_mut(),
        )
    };
    if status == ERR_SEC_DUPLICATE_ITEM {
        let mut dup_ref: SecKeychainItemRef = ptr::null_mut();
        let retry = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null(),
                service_len,
                target.as_ptr(),
                account_len,
                user.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut dup_ref,
            )
        };
        if retry == ERR_SEC_SUCCESS && !dup_ref.is_null() {
            let item = KeychainItem(dup_ref);
            let mod_status = unsafe {
                SecKeychainItemModifyAttributesAndData(
                    item.0,
                    ptr::null(),
                    secret.len() as u32,
                    secret.as_ptr().cast(),
                )
            };
            return if mod_status == ERR_SEC_SUCCESS { Ok(true) } else { Err(sec_error(Operation::Save, mod_status)) };
        }
    }
    if status == ERR_SEC_SUCCESS { Ok(true) } else { Err(sec_error(Operation::Save, status)) }
}

pub fn forget(target: &str) -> Result<bool, CredentialError> {
    let _lock = TargetLock::acquire(target, Operation::Forget)?;
    forget_unlocked(target)
}

fn forget_unlocked(target: &str) -> Result<bool, CredentialError> {
    let Ok(service_len) = u32::try_from(target.len()) else {
        return Err(sec_error(Operation::Forget, ERR_SEC_PARAM));
    };
    let mut item_ref: SecKeychainItemRef = ptr::null_mut();
    let find_status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null(),
            service_len,
            target.as_ptr(),
            0,
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut item_ref,
        )
    };
    if find_status == ERR_SEC_ITEM_NOT_FOUND {
        return Ok(false);
    }
    if find_status != ERR_SEC_SUCCESS || item_ref.is_null() {
        return Err(sec_error(Operation::Forget, find_status));
    }
    let item = KeychainItem(item_ref);
    let status = unsafe { SecKeychainItemDelete(item.0) };
    if status == ERR_SEC_SUCCESS { Ok(true) } else { Err(sec_error(Operation::Forget, status)) }
}

/// Compare and delete under the same cross-process lock used by all writes.
pub fn forget_if(target: &str, expected: &str) -> Result<bool, CredentialError> {
    let _lock = TargetLock::acquire(target, Operation::Forget)?;
    let current = load_unlocked(target)?.map(Zeroizing::new);
    if current.as_ref().map(|token| token.as_str()) != Some(expected) {
        return Ok(false);
    }
    forget_unlocked(target)
}

#[cfg(test)]
mod tests;
