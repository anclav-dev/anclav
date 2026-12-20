#![allow(unsafe_code)]
//! Audited Win32 NTFS reparse-point tag inspection, owner-only file DACLs,
//! named vault-ready mutex, and safe HKCU default `REG_SZ` registry helpers.

use std::ffi::c_void;
use std::io::ErrorKind;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::time::Duration;
use std::{fmt, fs, io, ptr};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
    SetNamedSecurityInfoW, SetSecurityInfo, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetTokenInformation, NO_INHERITANCE,
    PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FindClose,
    FindFirstFileW, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegGetValueW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};

const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
const IO_REPARSE_TAG_CLOUD_MASK: u32 = 0x0000_F000;
const IO_REPARSE_TAG_ONEDRIVE: u32 = 0x8000_0021;
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001B;
const WRITE_DAC_RIGHT: u32 = 0x0004_0000;
/// Win32 desired-access mask for creating private key files whose DACL is set via live `HANDLE`.
pub(crate) const OWNER_KEY_FILE_ACCESS: u32 =
    FILE_GENERIC_READ | FILE_GENERIC_WRITE | WRITE_DAC_RIGHT;
const VAULT_READY_MUTEX_NAME: &str = r"Local\anclav-desktop-vault-ready";
const WIDE_BACKSLASH: u16 = 0x005C;
const WIDE_SLASH: u16 = 0x002F;
const WIDE_COLON: u16 = 0x003A;
const EXTENDED_PREFIX: [u16; 4] = [WIDE_BACKSLASH, WIDE_BACKSLASH, 0x003F, WIDE_BACKSLASH];
const MAX_REG_VALUE_BYTES: u32 = 64 * 1024;
const MAX_TOKEN_USER_BYTES: u32 = 64 * 1024;
const RENAME_RETRIES: usize = 4;
const RENAME_RETRY_DELAY: Duration = Duration::from_millis(40);
const ERROR_ACCESS_DENIED_RAW: i32 = 5;
const ERROR_SHARING_VIOLATION_RAW: i32 = 32;

fn to_wide_null(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

fn last_err() -> u32 {
    // SAFETY: `GetLastError` is always safe to call on Windows.
    unsafe { GetLastError() }
}

/// Allows only `OneDrive` / Windows Cloud Files tags (`IO_REPARSE_TAG_CLOUD`..`CLOUD_F`
/// via `IO_REPARSE_TAG_CLOUD_MASK` and legacy `IO_REPARSE_TAG_ONEDRIVE`).
pub(crate) fn is_allowed_reparse_tag(tag: u32) -> bool {
    (tag & !IO_REPARSE_TAG_CLOUD_MASK) == IO_REPARSE_TAG_CLOUD || tag == IO_REPARSE_TAG_ONEDRIVE
}

struct FindHandleGuard(HANDLE);
impl Drop for FindHandleGuard {
    // SAFETY: `self.0` was returned by `FindFirstFileW` and has not been closed.
    fn drop(&mut self) { if self.0 != INVALID_HANDLE_VALUE { unsafe { let _ = FindClose(self.0); } } }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    // SAFETY: `self.0` is an owned Win32 kernel handle closed once here.
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = CloseHandle(self.0); } } }
}

struct LocalAclGuard(*mut ACL);
impl Drop for LocalAclGuard {
    // SAFETY: `self.0` was allocated by `SetEntriesInAclW` and must be freed via `LocalFree`.
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = LocalFree(self.0.cast::<c_void>()); } } }
}

struct RegKeyGuard(HKEY);
impl Drop for RegKeyGuard {
    // SAFETY: `self.0` was opened by `RegCreateKeyExW` and has not been closed.
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = RegCloseKey(self.0); } } }
}

/// Purely lexical Windows path guard (ZERO syscalls) delegating to
/// [`anclav_win_host::validate_win_path_lexical`] and returning the UTF-16 units
/// with trailing separators trimmed for `FindFirstFileW` / Win32 APIs.
pub(crate) fn validate_win_path_lexical(path: &Path) -> Result<Vec<u16>, String> {
    anclav_win_host::validate_win_path_lexical(path)?;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    while matches!(wide.last().copied(), Some(WIDE_BACKSLASH | WIDE_SLASH)) {
        wide.pop();
    }
    Ok(wide)
}

fn is_stripped_drive_root(wide: &[u16]) -> bool {
    let body = wide.strip_prefix(&EXTENDED_PREFIX).unwrap_or(wide);
    body.len() == 2 && body[1] == WIDE_COLON
}

fn check_reparse_point_with(path: &Path, allow_tag: fn(u32) -> bool) -> Result<(), String> {
    let mut wide = validate_win_path_lexical(path)?;
    if is_stripped_drive_root(&wide) {
        return Ok(());
    }
    wide.push(0);

    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: `wide` is NUL-terminated UTF-16 and `data` is valid writable storage.
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &raw mut data) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!("FindFirstFileW failed (err={})", last_err()));
    }
    let _guard = FindHandleGuard(handle);
    if (data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 && !allow_tag(data.dwReserved0) {
        return match data.dwReserved0 {
            IO_REPARSE_TAG_SYMLINK => Err("symlinks are not allowed".into()),
            IO_REPARSE_TAG_MOUNT_POINT => Err("NTFS directory junctions are not allowed".into()),
            tag => Err(format!("reparse point (tag=0x{tag:08X}) is not allowed")),
        };
    }
    Ok(())
}

/// Inspects `path` via `FindFirstFileW` and rejects non-cloud reparse points
/// (symlinks, NTFS junctions) after [`validate_win_path_lexical`] passes.
pub(crate) fn check_reparse_point_safe(path: &Path) -> Result<(), String> {
    check_reparse_point_with(path, is_allowed_reparse_tag)
}

/// Inspects an App Execution Alias (such as `%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`),
/// permitting only a regular file or `IO_REPARSE_TAG_APPEXECLINK` while rejecting symlinks/junctions.
pub(crate) fn check_app_exec_link_safe(path: &Path) -> Result<(), String> {
    check_reparse_point_with(path, |tag| tag == IO_REPARSE_TAG_APPEXECLINK)
}

fn build_owner_only_acl() -> Result<LocalAclGuard, String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `GetCurrentProcess` returns a valid pseudo-handle; `token` receives the opened token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(format!("OpenProcessToken failed (err={})", last_err()));
    }
    let token_guard = HandleGuard(token);

    let mut needed: u32 = 0;
    // SAFETY: null output buffer with length 0 queries the required `TOKEN_USER` byte size.
    let probe = unsafe { GetTokenInformation(token_guard.0, TokenUser, ptr::null_mut(), 0, &raw mut needed) };
    if probe == 0 && last_err() != ERROR_INSUFFICIENT_BUFFER {
        return Err(format!("GetTokenInformation(size) failed (err={})", last_err()));
    }
    if (needed as usize) < size_of::<TOKEN_USER>() || needed > MAX_TOKEN_USER_BYTES {
        return Err(format!("unexpected TOKEN_USER buffer size ({needed})"));
    }
    let mut buf = vec![0usize; (needed as usize).div_ceil(size_of::<usize>())];
    let buf_bytes = buf
        .len()
        .checked_mul(size_of::<usize>())
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "TOKEN_USER buffer overflow".to_owned())?;
    // SAFETY: `buf` is `usize`-aligned (sufficient for `TOKEN_USER`) and holds `buf_bytes` writable bytes.
    if unsafe {
        GetTokenInformation(token_guard.0, TokenUser, buf.as_mut_ptr().cast::<c_void>(), buf_bytes, &raw mut needed)
    } == 0
    {
        return Err(format!("GetTokenInformation(TokenUser) failed (err={})", last_err()));
    }
    // SAFETY: `GetTokenInformation` succeeded with at least `size_of::<TOKEN_USER>()` initialized bytes.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    if sid.is_null() {
        return Err("current process token returned null user SID".into());
    }

    let ea = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE,
        grfAccessMode: SET_ACCESS,
        grfInheritance: NO_INHERITANCE,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: sid.cast::<u16>(),
        },
    };
    let mut new_acl: *mut ACL = ptr::null_mut();
    // SAFETY: `ea` holds a valid SID pointing into `buf`; `new_acl` is freed by `LocalAclGuard`.
    let acl_status = unsafe { SetEntriesInAclW(1, &raw const ea, ptr::null(), &raw mut new_acl) };
    if acl_status != ERROR_SUCCESS || new_acl.is_null() {
        return Err(format!("SetEntriesInAclW failed (err={acl_status})"));
    }
    Ok(LocalAclGuard(new_acl))
}

/// Applies a protected owner-only DACL directly to an open `fs::File` handle opened
/// with [`OWNER_KEY_FILE_ACCESS`], eliminating any close/reopen TOCTOU window.
pub(crate) fn set_owner_only_file_dacl_handle(file: &fs::File) -> Result<(), String> {
    let acl_guard = build_owner_only_acl()?;
    // SAFETY: `file.as_raw_handle()` is a live Win32 file handle and `acl_guard.0` is a valid ACL.
    let sec_status = unsafe {
        SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            acl_guard.0.cast_const(),
            ptr::null(),
        )
    };
    if sec_status != ERROR_SUCCESS {
        return Err(format!("SetSecurityInfo failed (err={sec_status})"));
    }
    Ok(())
}

/// Applies a protected owner-only DACL (`FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE`,
/// `SET_ACCESS`, `NO_INHERITANCE`) for the current process user SID on `path`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn set_owner_only_file_dacl(path: &Path) -> Result<(), String> {
    let mut wide = validate_win_path_lexical(path)?;
    if is_stripped_drive_root(&wide) {
        return Err("cannot set file DACL on a drive root".into());
    }
    wide.push(0);
    let acl_guard = build_owner_only_acl()?;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `acl_guard.0` is a valid ACL from `SetEntriesInAclW`.
    let sec_status = unsafe {
        SetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            acl_guard.0.cast_const(),
            ptr::null(),
        )
    };
    if sec_status != ERROR_SUCCESS {
        return Err(format!("SetNamedSecurityInfoW failed (err={sec_status})"));
    }
    Ok(())
}

/// Renames `tmp` over `dst`, retrying up to 4 times on transient Windows sharing/access locks.
pub(crate) fn atomic_replace_with_retry(tmp: &Path, dst: &Path) -> io::Result<()> {
    let mut attempt = 0usize;
    loop {
        match fs::rename(tmp, dst) {
            Ok(()) => return Ok(()),
            Err(err)
                if attempt < RENAME_RETRIES
                    && (err.kind() == ErrorKind::PermissionDenied
                        || matches!(err.raw_os_error(), Some(ERROR_ACCESS_DENIED_RAW | ERROR_SHARING_VIOLATION_RAW))) =>
            {
                attempt += 1;
                std::thread::sleep(RENAME_RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Reads the `(Default)` `REG_SZ` string value of `HKCU\<subkey>`, if present.
pub(crate) fn reg_query_hkcu_default_sz(subkey: &str) -> Option<String> {
    if subkey.is_empty() || subkey.contains('\0') { return None; }
    let wide_subkey = to_wide_null(subkey);
    let mut cb_data: u32 = 0;
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16; null value name queries `(Default)`.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide_subkey.as_ptr(), ptr::null(), RRF_RT_REG_SZ, ptr::null_mut(), ptr::null_mut(), &raw mut cb_data)
    };
    if status != ERROR_SUCCESS || cb_data == 0 || cb_data > MAX_REG_VALUE_BYTES { return None; }
    let mut buf = vec![0u16; (cb_data as usize).div_ceil(2)];
    let mut out_bytes = u32::try_from(buf.len().checked_mul(2)?).ok()?;
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16 and `buf` holds `out_bytes` writable bytes.
    let read_status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, wide_subkey.as_ptr(), ptr::null(), RRF_RT_REG_SZ, ptr::null_mut(), buf.as_mut_ptr().cast::<c_void>(), &raw mut out_bytes)
    };
    if read_status != ERROR_SUCCESS { return None; }
    let unit_len = (out_bytes as usize / 2).min(buf.len());
    let end = buf[..unit_len].iter().position(|&c| c == 0).unwrap_or(unit_len);
    String::from_utf16(&buf[..end]).ok()
}

/// Creates `HKCU\<subkey>` (if missing) and sets its `(Default)` `REG_SZ` value.
pub(crate) fn reg_set_hkcu_default_sz(subkey: &str, value: &str) -> Result<(), String> {
    if subkey.is_empty() || subkey.contains('\0') { return Err("registry subkey is empty or contains NUL".into()); }
    if value.contains('\0') { return Err("registry value contains NUL".into()); }
    let (wide_subkey, wide_val) = (to_wide_null(subkey), to_wide_null(value));
    let byte_len = wide_val.len().checked_mul(2).and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "registry value too long".to_owned())?;
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16; `hkey` receives the opened handle.
    let status = unsafe {
        RegCreateKeyExW(HKEY_CURRENT_USER, wide_subkey.as_ptr(), 0, ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, ptr::null(), &raw mut hkey, ptr::null_mut())
    };
    if status != ERROR_SUCCESS { return Err(format!("RegCreateKeyExW failed (err={status})")); }
    let guard = RegKeyGuard(hkey);
    // SAFETY: `guard.0` is open with `KEY_SET_VALUE`; null value name writes `(Default)`.
    let set = unsafe { RegSetValueExW(guard.0, ptr::null(), 0, REG_SZ, wide_val.as_ptr().cast::<u8>(), byte_len) };
    if set != ERROR_SUCCESS { return Err(format!("RegSetValueExW failed (err={set})")); }
    Ok(())
}

/// Deletes `HKCU\<subkey>` via `RegDeleteKeyW`, treating `ERROR_FILE_NOT_FOUND` as success.
pub(crate) fn reg_delete_hkcu_key(subkey: &str) -> Result<(), String> {
    if subkey.is_empty() || subkey.contains('\0') { return Err("registry subkey is empty or contains NUL".into()); }
    let wide_subkey = to_wide_null(subkey);
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16.
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide_subkey.as_ptr()) };
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("RegDeleteKeyW failed (err={status})")) }
}

/// RAII Win32 named mutex (`Local\anclav-desktop-vault-ready`) held while the daemon is unlocked.
pub(crate) struct VaultReadyMutex(HANDLE);
impl fmt::Debug for VaultReadyMutex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_struct("VaultReadyMutex").finish_non_exhaustive() }
}
// SAFETY: kernel mutex created with `bInitialOwner = 0` (no thread affinity); closed once in `Drop`.
unsafe impl Send for VaultReadyMutex {}
// SAFETY: exposes no shared mutable operations on the underlying handle.
unsafe impl Sync for VaultReadyMutex {}

impl VaultReadyMutex {
    pub(crate) fn acquire() -> Result<Self, String> {
        let wide = to_wide_null(VAULT_READY_MUTEX_NAME);
        // SAFETY: `wide` is NUL-terminated UTF-16; null security attrs uses default DACL.
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        if handle.is_null() { return Err(format!("CreateMutexW failed (err={})", last_err())); }
        Ok(Self(handle))
    }
}
impl Drop for VaultReadyMutex {
    // SAFETY: `self.0` was returned by `CreateMutexW` and is closed once here.
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = CloseHandle(self.0); } } }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "win32_fs_tests.rs"]
mod tests;
