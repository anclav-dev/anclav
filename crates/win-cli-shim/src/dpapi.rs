#![allow(unsafe_code)]
//! Minimal audited Win32 boundary for the standalone Windows CLI shim
//! (`anclav.exe`): DPAPI unprotect for vault unlock, `Ctrl+C` forwarding,
//! desktop vault-ready mutex probe, and native user `PATH` / autostart registry
//! hooks (zero `PowerShell` in NSIS).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{ptr, slice};

use anclav_win_host::MasterKeyProtector;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, GetLastError, LocalFree,
};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
};
use windows_sys::Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows_sys::core::BOOL;
use zeroize::{Zeroize, Zeroizing};

use crate::path_edit::update_path_string;

const DESKTOP_VAULT_READY_MUTEX: &str = r"Local\anclav-desktop-vault-ready";
const ENV_SUBKEY: &str = "Environment";
const PATH_VALUE: &str = "Path";
const AUTOSTART_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE: &str = "anclav";
const BROADCAST_TIMEOUT_MS: u32 = 3000;
const MAX_REG_PATH_BYTES: u32 = 64 * 1024;

static IGNORE_CTRL_C: AtomicBool = AtomicBool::new(false);

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn console_ctrl_handler(ctrl_type: u32) -> BOOL {
    i32::from(ctrl_type == CTRL_C_EVENT && IGNORE_CTRL_C.load(Ordering::Acquire))
}

/// Ignores `CTRL_C_EVENT` in the Windows shim process while awaiting child `wsl.exe`
/// so `Ctrl+C` forwards cleanly to the guest (`anclav ssh`, etc.) without skipping `Drop`.
pub(crate) struct IgnoreCtrlCGuard {
    installed: bool,
}

impl IgnoreCtrlCGuard {
    pub(crate) fn install() -> Self {
        IGNORE_CTRL_C.store(true, Ordering::Release);
        // SAFETY: `console_ctrl_handler` matches `PHANDLER_ROUTINE` and touches only an atomic.
        let ok = unsafe { SetConsoleCtrlHandler(Some(console_ctrl_handler), 1) };
        Self { installed: ok != 0 }
    }
}

impl Drop for IgnoreCtrlCGuard {
    fn drop(&mut self) {
        IGNORE_CTRL_C.store(false, Ordering::Release);
        if self.installed {
            // SAFETY: Unregisters the exact handler registered in `install`.
            unsafe {
                let _ = SetConsoleCtrlHandler(Some(console_ctrl_handler), 0);
            }
        }
    }
}

struct LocalBufGuard {
    ptr: *mut u8,
    len: usize,
}

impl Drop for LocalBufGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: `self.ptr` was allocated by `CryptUnprotectData` with `self.len`
            // writable plaintext bytes; zeroize before releasing once via `LocalFree`.
            unsafe {
                if self.len > 0 {
                    slice::from_raw_parts_mut(self.ptr, self.len).zeroize();
                }
                let _ = LocalFree(self.ptr.cast::<c_void>());
            }
        }
    }
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was opened by `RegOpenKeyExW` or `RegCreateKeyExW`.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Unseals DPAPI `CurrentUser` ciphertext into a `Zeroizing<Vec<u8>>` buffer,
/// zeroizing the Win32-allocated plaintext buffer before `LocalFree`.
pub(crate) fn dpapi_unprotect(blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    let cb_in = u32::try_from(blob.len()).map_err(|_| "dpapi input exceeds u32::MAX".to_owned())?;
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cb_in,
        pbData: blob.as_ptr().cast_mut(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: `in_blob` references valid `blob` bytes; `out_blob` receives an owned
    // `LocalAlloc` buffer zeroized and freed by `LocalBufGuard`.
    let ok = unsafe {
        CryptUnprotectData(
            &raw const in_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut out_blob,
        )
    };
    if ok == 0 {
        // SAFETY: `GetLastError` is always safe to call on Windows.
        let code = unsafe { GetLastError() };
        return Err(format!("CryptUnprotectData failed (err={code})"));
    }
    let len = out_blob.cbData as usize;
    let guard = LocalBufGuard {
        ptr: out_blob.pbData,
        len,
    };
    if guard.ptr.is_null() && len > 0 {
        return Err("dpapi returned null buffer".into());
    }
    let data = if len == 0 {
        Vec::new()
    } else {
        // SAFETY: `guard.ptr` points to `len` initialized bytes returned by DPAPI.
        unsafe { slice::from_raw_parts(guard.ptr, len) }.to_vec()
    };
    Ok(Zeroizing::new(data))
}

/// Returns `true` when `anclav-desktop.exe` currently holds the named mutex
/// indicating its canonical WSL2 `vault-key.sock` is live and serving keys.
pub(crate) fn is_desktop_vault_ready() -> bool {
    let wide = to_wide_null(DESKTOP_VAULT_READY_MUTEX);
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string; non-null handle is closed immediately.
    let handle = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide.as_ptr()) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: `handle` is a valid non-null mutex handle returned by `OpenMutexW`.
    unsafe {
        let _ = CloseHandle(handle);
    }
    true
}

/// Read-only [`MasterKeyProtector`] backed by Windows DPAPI `CurrentUser`.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct DpapiReadOnlyProtector;

impl MasterKeyProtector for DpapiReadOnlyProtector {
    fn protect(&self, _plaintext: &[u8]) -> Result<Vec<u8>, String> {
        Err("CLI shim DPAPI protector is read-only".into())
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
        dpapi_unprotect(ciphertext)
    }
}

fn checked_reg_path_units(cb_data: u32) -> Result<usize, String> {
    if cb_data > MAX_REG_PATH_BYTES {
        return Err(format!(
            "HKCU\\Environment\\Path exceeds {MAX_REG_PATH_BYTES} bytes ({cb_data})"
        ));
    }
    Ok((cb_data as usize).div_ceil(2).saturating_add(1))
}

fn read_reg_path(hkey: HKEY) -> Result<String, String> {
    let val_name = to_wide_null(PATH_VALUE);
    let mut reg_type: REG_VALUE_TYPE = 0;
    let mut cb_data: u32 = 0;
    // SAFETY: `hkey` is open with `KEY_QUERY_VALUE`; null data ptr queries required byte size.
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            ptr::null(),
            &raw mut reg_type,
            ptr::null_mut(),
            &raw mut cb_data,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    if status != ERROR_SUCCESS {
        return Err(format!("RegQueryValueExW(size) failed (err={status})"));
    }
    if cb_data == 0 {
        return Ok(String::new());
    }
    if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
        return Err(format!("unexpected HKCU\\Environment\\Path type ({reg_type})"));
    }
    let mut buf = vec![0u16; checked_reg_path_units(cb_data)?];
    for _ in 0..4 {
        let mut avail = u32::try_from(buf.len().saturating_mul(2))
            .map_err(|_| "registry Path exceeds u32::MAX bytes".to_owned())?;
        // SAFETY: `buf` has `avail` writable bytes; `hkey` is valid.
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                ptr::null(),
                &raw mut reg_type,
                buf.as_mut_ptr().cast::<u8>(),
                &raw mut avail,
            )
        };
        if rc == ERROR_MORE_DATA {
            buf.resize(checked_reg_path_units(avail)?, 0);
            continue;
        }
        if rc == ERROR_FILE_NOT_FOUND {
            return Ok(String::new());
        }
        if rc != ERROR_SUCCESS {
            return Err(format!("RegQueryValueExW(data) failed (err={rc})"));
        }
        if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
            return Err(format!("unexpected HKCU\\Environment\\Path type ({reg_type})"));
        }
        let units = (avail as usize / 2).min(buf.len());
        let end = buf[..units].iter().position(|&c| c == 0).unwrap_or(units);
        return Ok(String::from_utf16_lossy(&buf[..end]));
    }
    Err("RegQueryValueExW(data) raced repeatedly".into())
}

fn write_reg_path_and_broadcast(hkey: HKEY, next: &str) -> Result<(), String> {
    let val_name = to_wide_null(PATH_VALUE);
    let wide = to_wide_null(next);
    let byte_len = wide
        .len()
        .checked_mul(2)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "Path exceeds u32::MAX bytes".to_owned())?;
    // SAFETY: `hkey` is open with `KEY_SET_VALUE`; `wide` is NUL-terminated UTF-16.
    let status = unsafe {
        RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_EXPAND_SZ,
            wide.as_ptr().cast::<u8>(),
            byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW(Path) failed (err={status})"));
    }
    let env_label = to_wide_null(ENV_SUBKEY);
    let mut msg_result: usize = 0;
    // SAFETY: `env_label` is valid NUL-terminated UTF-16 for the duration of the call.
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            env_label.as_ptr().addr().cast_signed(),
            SMTO_ABORTIFHUNG,
            BROADCAST_TIMEOUT_MS,
            &raw mut msg_result,
        );
    }
    Ok(())
}

fn remove_autostart_entry() -> Result<(), String> {
    let (subkey, name) = (to_wide_null(AUTOSTART_SUBKEY), to_wide_null(AUTOSTART_VALUE));
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the opened handle.
    let status = unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &raw mut hkey)
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if status != ERROR_SUCCESS {
        return Err(format!("RegOpenKeyExW(Run) failed (err={status})"));
    }
    let guard = RegKeyGuard(hkey);
    // SAFETY: `guard.0` is open with `KEY_SET_VALUE`; `name` is NUL-terminated UTF-16.
    let del = unsafe { RegDeleteValueW(guard.0, name.as_ptr()) };
    if del != ERROR_SUCCESS && del != ERROR_FILE_NOT_FOUND {
        return Err(format!("RegDeleteValueW(anclav) failed (err={del})"));
    }
    Ok(())
}

/// Adds `dir` to `HKCU\Environment\Path` (as `REG_EXPAND_SZ`, preserving
/// unexpanded `%...%` tokens and arbitrary length) and broadcasts `WM_SETTINGCHANGE`.
pub(crate) fn register_user_path(dir: &str) -> Result<(), String> {
    let subkey = to_wide_null(ENV_SUBKEY);
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the created/opened handle.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            ptr::null(),
            &raw mut hkey,
            ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW(Environment) failed (err={status})"));
    }
    let guard = RegKeyGuard(hkey);
    let current = read_reg_path(guard.0)?;
    if let Some(next) = update_path_string(&current, dir, true) {
        write_reg_path_and_broadcast(guard.0, &next)?;
    }
    Ok(())
}

/// Removes `dir` from `HKCU\Environment\Path` (preserving other entries and
/// `%...%` tokens), broadcasts `WM_SETTINGCHANGE`, and optionally deletes
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\anclav`.
pub(crate) fn unregister_user_path(dir: &str, remove_autostart: bool) -> Result<(), String> {
    let subkey = to_wide_null(ENV_SUBKEY);
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the opened handle.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &raw mut hkey,
        )
    };
    if status == ERROR_SUCCESS {
        let guard = RegKeyGuard(hkey);
        let current = read_reg_path(guard.0)?;
        if let Some(next) = update_path_string(&current, dir, false) {
            write_reg_path_and_broadcast(guard.0, &next)?;
        }
    } else if status != ERROR_FILE_NOT_FOUND {
        return Err(format!("RegOpenKeyExW(Environment) failed (err={status})"));
    }
    if remove_autostart {
        remove_autostart_entry()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_unprotect_rejects_corrupted_ciphertext() {
        assert!(dpapi_unprotect(b"not-valid-dpapi-ciphertext").is_err());
    }

    #[test]
    fn checked_reg_path_units_enforces_upper_bound() {
        assert_eq!(checked_reg_path_units(MAX_REG_PATH_BYTES), Ok(32 * 1024 + 1));
        assert!(checked_reg_path_units(MAX_REG_PATH_BYTES + 1).is_err());
        assert!(checked_reg_path_units(u32::MAX).is_err());
    }
}
