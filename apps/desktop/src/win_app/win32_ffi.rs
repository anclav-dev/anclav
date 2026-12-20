#![allow(unsafe_code)]
//! Audited Win32 FFI boundary for the thin Windows desktop shell (DPAPI, clipboard, DWM, registry, shell).

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::{ptr, slice, time::Duration};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError, GlobalFree, HGLOBAL, HWND, LocalFree, S_FALSE, S_OK};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW};
use windows_sys::Win32::UI::Shell::{DragQueryFileW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use zeroize::{Zeroize, Zeroizing};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const MAX_CLIPBOARD_FILES: u32 = 64;
const MAX_CLIPBOARD_PATH_CHARS: u32 = 32_768;
const MAX_CLIPBOARD_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const CLIPBOARD_OPEN_ATTEMPTS: usize = 8;
const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(10);
const CURRENT_VERSION_SUBKEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const CURRENT_BUILD_VALUE: &str = "CurrentBuildNumber";
const AUTOSTART_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CLIP_FMT_EXCLUDE_MONITOR: &str = "ExcludeClipboardContentFromMonitorProcessing";
const CLIP_FMT_HISTORY: &str = "CanIncludeInClipboardHistory";
const CLIP_FMT_CLOUD: &str = "CanUploadToCloudClipboard";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ClipboardPastePayload { Files(Vec<PathBuf>), Png(Vec<u8>), Dib(Vec<u8>), Empty }

fn to_wide_null(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

/// Pre-allocates `s.len() + 1` UTF-16 units (upper bound for UTF-8) so secrets never reallocate.
fn to_wide_null_zeroizing(s: &str) -> Zeroizing<Vec<u16>> {
    let mut out = Zeroizing::new(Vec::with_capacity(s.len().saturating_add(1)));
    out.extend(s.encode_utf16());
    out.push(0);
    out
}

fn last_err() -> u32 { /* SAFETY: always safe on Windows. */ unsafe { GetLastError() } }

struct LocalBufGuard { ptr: *mut u8, len: usize, zeroize: bool }
impl Drop for LocalBufGuard {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            // SAFETY: `self.ptr` was allocated by DPAPI with `self.len` writable bytes; zeroize if requested then `LocalFree`.
            unsafe {
                if self.zeroize && self.len > 0 { slice::from_raw_parts_mut(self.ptr, self.len).zeroize(); }
                let _ = LocalFree(self.ptr.cast::<c_void>());
            }
        }
    }
}

struct ClipboardGuard;
impl ClipboardGuard {
    fn open() -> Result<Self, String> {
        for attempt in 0..CLIPBOARD_OPEN_ATTEMPTS {
            // SAFETY: null HWND associates the open clipboard with the current task.
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 { return Ok(Self); }
            if attempt + 1 < CLIPBOARD_OPEN_ATTEMPTS { std::thread::sleep(CLIPBOARD_RETRY_DELAY); }
        }
        Err(format!("OpenClipboard failed (err={})", last_err()))
    }
}
impl Drop for ClipboardGuard {
    // SAFETY: only constructed after a matching `OpenClipboard`.
    fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } }
}

struct GlobalLockGuard { handle: HGLOBAL, ptr: *mut c_void }
impl GlobalLockGuard {
    fn lock(handle: HGLOBAL) -> Result<Self, String> {
        // SAFETY: `handle` is a valid Win32 global memory handle.
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() { return Err(format!("GlobalLock failed (err={})", last_err())); }
        Ok(Self { handle, ptr })
    }
}
impl Drop for GlobalLockGuard {
    // SAFETY: `self.handle` was locked in `GlobalLockGuard::lock`.
    fn drop(&mut self) { unsafe { let _ = GlobalUnlock(self.handle); } }
}

struct RegKeyGuard(HKEY);
impl Drop for RegKeyGuard {
    // SAFETY: `self.0` was opened by `RegOpenKeyExW` or `RegCreateKeyExW`.
    fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = RegCloseKey(self.0); } } }
}

struct ComStaGuard(bool);
impl ComStaGuard {
    fn enter() -> Self {
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).cast_unsigned();
        // SAFETY: null reserved ptr initializes COM STA on this thread; uninit strictly on `S_OK`/`S_FALSE`.
        let hr = unsafe { CoInitializeEx(ptr::null(), flags) };
        Self(hr == S_OK || hr == S_FALSE)
    }
}
impl Drop for ComStaGuard {
    // SAFETY: pairs strictly with a `S_OK` / `S_FALSE` `CoInitializeEx` on this thread.
    fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() }; } }
}

fn dpapi_roundtrip(input: &[u8], unprotect: bool) -> Result<Zeroizing<Vec<u8>>, String> {
    let cb_in = u32::try_from(input.len()).map_err(|_| "dpapi input exceeds u32::MAX".to_owned())?;
    let in_blob = CRYPT_INTEGER_BLOB { cbData: cb_in, pbData: input.as_ptr().cast_mut() };
    let mut out_blob = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
    // SAFETY: `in_blob` references valid `input` bytes; `out_blob` receives an owned `LocalAlloc`
    // buffer freed (and zeroized when decrypting) by `LocalBufGuard`.
    let ok = unsafe {
        if unprotect {
            CryptUnprotectData(&raw const in_blob, ptr::null_mut(), ptr::null(), ptr::null(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &raw mut out_blob)
        } else {
            CryptProtectData(&raw const in_blob, ptr::null(), ptr::null(), ptr::null(), ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &raw mut out_blob)
        }
    };
    if ok == 0 {
        let op = if unprotect { "CryptUnprotectData" } else { "CryptProtectData" };
        return Err(format!("{op} failed (err={})", last_err()));
    }
    let len = out_blob.cbData as usize;
    let guard = LocalBufGuard { ptr: out_blob.pbData, len, zeroize: unprotect };
    if guard.ptr.is_null() && len > 0 { return Err("dpapi returned null buffer".into()); }
    // SAFETY: `guard.ptr` points to `len` initialized bytes returned by DPAPI.
    let data = if len == 0 { Vec::new() } else { unsafe { slice::from_raw_parts(guard.ptr, len) }.to_vec() };
    Ok(Zeroizing::new(data))
}

/// Seals `plain` with DPAPI `CurrentUser` (`CRYPTPROTECT_UI_FORBIDDEN`, null entropy).
pub(crate) fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> { Ok(std::mem::take(&mut *dpapi_roundtrip(plain, false)?)) }

/// Unseals DPAPI `CurrentUser` ciphertext into `Zeroizing<Vec<u8>>`, wiping output before `LocalFree`.
pub(crate) fn dpapi_unprotect(blob: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> { dpapi_roundtrip(blob, true) }

/// Reads UTF-8 text from the Windows clipboard (`CF_UNICODETEXT`), enforcing `max_bytes`.
pub(crate) fn clipboard_read_utf8(max_bytes: usize) -> Result<String, String> {
    let _clip = ClipboardGuard::open()?;
    // SAFETY: clipboard is currently open on this thread.
    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } == 0 { return Ok(String::new()); }
    // SAFETY: clipboard is open; returned handle is owned by the clipboard.
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if handle.is_null() { return Ok(String::new()); }
    // SAFETY: `handle` is a non-null clipboard global memory handle.
    let byte_len = unsafe { GlobalSize(handle) };
    if byte_len < 2 { return Ok(String::new()); }
    let lock = GlobalLockGuard::lock(handle)?;
    let total_units = byte_len / 2;
    let cap_units = total_units.min(max_bytes.saturating_add(2));
    let mut units = Zeroizing::new(Vec::with_capacity(cap_units.min(64 * 1024)));
    let base = lock.ptr.cast::<u16>();
    let mut found_nul = false;
    for i in 0..cap_units {
        // SAFETY: `i < cap_units <= byte_len / 2`, within the locked clipboard buffer.
        let ch = unsafe { ptr::read_unaligned(base.add(i)) };
        if ch == 0 { found_nul = true; break; }
        units.push(ch);
    }
    if !found_nul && total_units > cap_units { return Err("clipboard text exceeds limit".into()); }
    let text = String::from_utf16_lossy(&units);
    if text.len() > max_bytes { return Err("clipboard text exceeds limit".into()); }
    Ok(text)
}

fn read_clipboard_global(fmt: u32, max_bytes: usize, label: &str) -> Result<Option<Vec<u8>>, String> {
    // SAFETY: caller holds `ClipboardGuard`, so clipboard is open on this thread.
    if fmt == 0 || unsafe { IsClipboardFormatAvailable(fmt) } == 0 { return Ok(None); }
    // SAFETY: clipboard is open; returned handle is owned by the clipboard.
    let handle = unsafe { GetClipboardData(fmt) };
    if handle.is_null() { return Ok(None); }
    // SAFETY: `handle` is a non-null clipboard global memory handle.
    let byte_len = unsafe { GlobalSize(handle) };
    if byte_len > max_bytes { return Err(format!("clipboard {label} exceeds 20 MiB limit")); }
    if byte_len == 0 { return Ok(None); }
    let lock = GlobalLockGuard::lock(handle)?;
    // SAFETY: `lock.ptr` points to `byte_len` initialized bytes in the locked handle.
    Ok(Some(unsafe { slice::from_raw_parts(lock.ptr.cast::<u8>(), byte_len) }.to_vec()))
}

/// Reads dropped files (`CF_HDROP`, max 64), `"PNG"`, or `CF_DIB` (`PrtScn`/Paint, max 20 MiB).
pub(crate) fn clipboard_read_files_or_image() -> Result<ClipboardPastePayload, String> {
    let _clip = ClipboardGuard::open()?;
    // SAFETY: clipboard is currently open on this thread.
    if unsafe { IsClipboardFormatAvailable(CF_HDROP) } != 0 {
        // SAFETY: clipboard is open; returned `HDROP` is owned by the clipboard (never `DragFinish`).
        let handle = unsafe { GetClipboardData(CF_HDROP) };
        if !handle.is_null() {
            // SAFETY: `handle` is a valid `CF_HDROP` handle owned by the open clipboard.
            let count = unsafe { DragQueryFileW(handle, u32::MAX, ptr::null_mut(), 0) };
            let take = count.min(MAX_CLIPBOARD_FILES);
            let mut paths = Vec::with_capacity(take as usize);
            for i in 0..take {
                // SAFETY: `i < count`, querying UTF-16 length for dropped file `i`.
                let len = unsafe { DragQueryFileW(handle, i, ptr::null_mut(), 0) };
                if len == 0 || len > MAX_CLIPBOARD_PATH_CHARS { continue; }
                let mut buf = vec![0u16; (len as usize).saturating_add(1)];
                let Ok(cap) = u32::try_from(buf.len()) else { continue; };
                // SAFETY: `buf` has `cap` writable `u16` elements for file `i`.
                let copied = unsafe { DragQueryFileW(handle, i, buf.as_mut_ptr(), cap) };
                let n = (copied as usize).min(buf.len());
                if n > 0 { paths.push(PathBuf::from(OsString::from_wide(&buf[..n]))); }
            }
            if !paths.is_empty() { return Ok(ClipboardPastePayload::Files(paths)); }
        }
    }
    let wide = to_wide_null("PNG");
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let png_fmt = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    if let Some(bytes) = read_clipboard_global(png_fmt, MAX_CLIPBOARD_IMAGE_BYTES, "PNG")? {
        return Ok(ClipboardPastePayload::Png(bytes));
    }
    if let Some(bytes) = read_clipboard_global(CF_DIB, MAX_CLIPBOARD_IMAGE_BYTES, "DIB")? {
        return Ok(ClipboardPastePayload::Dib(bytes));
    }
    Ok(ClipboardPastePayload::Empty)
}

fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() { return Err("clipboard payload cannot be empty".into()); }
    // SAFETY: allocates a moveable global memory object of `bytes.len()` bytes.
    let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if hmem.is_null() { return Err(format!("GlobalAlloc failed (err={})", last_err())); }
    match GlobalLockGuard::lock(hmem) {
        Ok(lock) => {
            // SAFETY: `lock.ptr` points to `bytes.len()` writable bytes from `GlobalAlloc`.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), lock.ptr.cast::<u8>(), bytes.len()) };
        }
        Err(err) => {
            // SAFETY: `hmem` was not transferred to the clipboard.
            unsafe { let _ = GlobalFree(hmem); }
            return Err(err);
        }
    }
    // SAFETY: clipboard is open and `hmem` is unlocked; OS owns `hmem` on non-null return.
    if unsafe { SetClipboardData(format, hmem) }.is_null() {
        let err = last_err();
        if let Ok(lock) = GlobalLockGuard::lock(hmem) {
            // SAFETY: `lock.ptr` points to `bytes.len()` writable bytes from `GlobalAlloc`.
            unsafe { slice::from_raw_parts_mut(lock.ptr.cast::<u8>(), bytes.len()).zeroize() };
        }
        // SAFETY: `SetClipboardData` failed, so we retain ownership and must free `hmem`.
        unsafe { let _ = GlobalFree(hmem); }
        return Err(format!("SetClipboardData failed (err={err})"));
    }
    Ok(())
}

fn set_clipboard_dword_marker(format_name: &str, value: u32) -> Result<(), String> {
    let wide = to_wide_null(format_name);
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 string.
    let fmt = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    if fmt == 0 { return Err(format!("RegisterClipboardFormatW({format_name}) failed (err={})", last_err())); }
    set_clipboard_bytes(fmt, &value.to_ne_bytes())
}

/// Writes UTF-8 text to the Windows clipboard, placing monitor/history/cloud exclusion
/// markers BEFORE `CF_UNICODETEXT` when `ephemeral == true`, and returns the post-close
/// `GetClipboardSequenceNumber()` (emptying the clipboard if any write step fails).
pub(crate) fn clipboard_write_utf8(text: &str, ephemeral: bool) -> Result<u32, String> {
    let clip = ClipboardGuard::open()?;
    // SAFETY: clipboard is currently open on this thread.
    if unsafe { EmptyClipboard() } == 0 { return Err(format!("EmptyClipboard failed (err={})", last_err())); }
    if !text.is_empty() {
        let write_res = (|| -> Result<(), String> {
            if ephemeral {
                set_clipboard_dword_marker(CLIP_FMT_EXCLUDE_MONITOR, 1)?;
                set_clipboard_dword_marker(CLIP_FMT_HISTORY, 0)?;
                set_clipboard_dword_marker(CLIP_FMT_CLOUD, 0)?;
            }
            let wide = to_wide_null_zeroizing(text);
            let mut raw = Zeroizing::new(Vec::with_capacity(wide.len().saturating_mul(2)));
            for unit in wide.iter() { raw.extend_from_slice(&unit.to_ne_bytes()); }
            set_clipboard_bytes(CF_UNICODETEXT, &raw)
        })();
        if let Err(err) = write_res {
            // SAFETY: clipboard is open; clear partial/unprotected data before closing.
            unsafe { let _ = EmptyClipboard(); }
            return Err(err);
        }
    }
    // SAFETY: `GetClipboardSequenceNumber` is always safe to call.
    let seq_before = unsafe { GetClipboardSequenceNumber() };
    // Close BEFORE reading final sequence number so Windows commits synthesized
    // formats (`CF_LOCALE`, `CF_TEXT`, `CF_OEMTEXT` — up to +3..+4 bumps).
    drop(clip);
    // SAFETY: `GetClipboardSequenceNumber` is always safe to call.
    let seq_after = unsafe { GetClipboardSequenceNumber() };
    Ok(if seq_after.wrapping_sub(seq_before) <= 4 { seq_after } else { seq_before })
}

/// Empties the clipboard ONLY if `GetClipboardSequenceNumber() == expected_seq`.
pub(crate) fn clipboard_clear_if_seq(expected_seq: u32) -> bool {
    // SAFETY: `GetClipboardSequenceNumber` is always safe to call.
    if unsafe { GetClipboardSequenceNumber() } != expected_seq { return false; }
    let Ok(_clip) = ClipboardGuard::open() else { return false; };
    // SAFETY: clipboard is open; re-verify sequence number before emptying.
    if unsafe { GetClipboardSequenceNumber() } != expected_seq { return false; }
    // SAFETY: clipboard is open on this thread.
    unsafe { EmptyClipboard() != 0 }
}

/// Reads `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuildNumber` (`< 0.5ms`).
pub(crate) fn reg_read_current_build() -> Option<u32> {
    let (subkey, value) = (to_wide_null(CURRENT_VERSION_SUBKEY), to_wide_null(CURRENT_BUILD_VALUE));
    let mut buf = [0u16; 32];
    let mut cb_data = u32::try_from(size_of_val(&buf)).ok()?;
    // SAFETY: `subkey` and `value` are NUL-terminated UTF-16; `buf` holds `cb_data` bytes.
    let status = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), buf.as_mut_ptr().cast::<c_void>(), &raw mut cb_data) };
    if status != ERROR_SUCCESS { return None; }
    let unit_len = (cb_data as usize / 2).min(buf.len());
    let end = buf[..unit_len].iter().position(|&c| c == 0).unwrap_or(unit_len);
    String::from_utf16(&buf[..end]).ok()?.trim().parse().ok()
}

/// Queries `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` for a non-empty `REG_SZ` `value_name`.
pub(crate) fn reg_query_autostart(value_name: &str) -> bool {
    if value_name.contains('\0') { return false; }
    let (subkey, name) = (to_wide_null(AUTOSTART_SUBKEY), to_wide_null(value_name));
    let mut cb_data: u32 = 0;
    // SAFETY: `subkey` and `name` are NUL-terminated UTF-16; null `pvdata` queries byte length.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, subkey.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), ptr::null_mut(), &raw mut cb_data) == ERROR_SUCCESS && cb_data > 2 }
}

/// Sets or removes `value_name` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub(crate) fn reg_set_autostart(value_name: &str, command: Option<&str>) -> Result<(), String> {
    if value_name.contains('\0') { return Err("autostart value name contains NUL".into()); }
    let (subkey, name) = (to_wide_null(AUTOSTART_SUBKEY), to_wide_null(value_name));
    let mut hkey: HKEY = ptr::null_mut();
    if let Some(cmd) = command {
        if cmd.contains('\0') { return Err("autostart command contains NUL".into()); }
        let wide_cmd = to_wide_null(cmd);
        let byte_len = wide_cmd.len().checked_mul(2).and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "autostart command too long".to_owned())?;
        // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the opened handle.
        let status = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, ptr::null(), &raw mut hkey, ptr::null_mut()) };
        if status != ERROR_SUCCESS { return Err(format!("RegCreateKeyExW failed (err={status})")); }
        let guard = RegKeyGuard(hkey);
        // SAFETY: `guard.0` is open with `KEY_SET_VALUE`; `wide_cmd` is NUL-terminated UTF-16.
        let set = unsafe { RegSetValueExW(guard.0, name.as_ptr(), 0, REG_SZ, wide_cmd.as_ptr().cast::<u8>(), byte_len) };
        return if set == ERROR_SUCCESS { Ok(()) } else { Err(format!("RegSetValueExW failed (err={set})")) };
    }
    // SAFETY: `subkey` is NUL-terminated UTF-16; `hkey` receives the opened handle.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &raw mut hkey) };
    if status == ERROR_FILE_NOT_FOUND { return Ok(()); }
    if status != ERROR_SUCCESS { return Err(format!("RegOpenKeyExW failed (err={status})")); }
    let guard = RegKeyGuard(hkey);
    // SAFETY: `guard.0` is open with `KEY_SET_VALUE`; `name` is NUL-terminated UTF-16.
    let del = unsafe { RegDeleteValueW(guard.0, name.as_ptr()) };
    if del != ERROR_SUCCESS && del != ERROR_FILE_NOT_FOUND { return Err(format!("RegDeleteValueW failed (err={del})")); }
    Ok(())
}

/// Opens a validated `http://` or `https://` URL using native `ShellExecuteW` under COM STA.
pub(crate) fn shell_open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) || url.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("refused non-http(s) or control-character URL".into());
    }
    let _com = ComStaGuard::enter();
    let (op, target) = (to_wide_null("open"), to_wide_null(url));
    // SAFETY: `op` and `target` are NUL-terminated UTF-16 strings; COM STA is initialized.
    let res = unsafe { ShellExecuteW(ptr::null_mut(), op.as_ptr(), target.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL) };
    if res.addr() <= 32 { return Err(format!("ShellExecuteW failed (code={})", res.addr())); }
    Ok(())
}

/// Applies Windows 11 dark immersive frame, rounded corners (`DWMWCP_ROUND`), and subtle dark border.
pub(crate) fn apply_dark_window_frame(hwnd: isize) {
    if hwnd == 0 { return; }
    let (h, dark, round, border): (HWND, i32, u32, u32) = (ptr::with_exposed_provenance_mut(hwnd.cast_unsigned()), 1, 2, 0x002A_2A2A);
    // SAFETY: `h` is a live top-level HWND; attribute pointers match their 4-byte sizes.
    unsafe {
        let _ = DwmSetWindowAttribute(h, 20, (&raw const dark).cast::<c_void>(), 4);
        let _ = DwmSetWindowAttribute(h, 33, (&raw const round).cast::<c_void>(), 4);
        let _ = DwmSetWindowAttribute(h, 34, (&raw const border).cast::<c_void>(), 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_zeroizing_preallocates_without_reallocation_and_rejects_empty_bytes() {
        let sample = "Привет мир 🔐 anclav UTF-8";
        let wide = to_wide_null_zeroizing(sample);
        assert_eq!(wide.capacity(), sample.len() + 1);
        assert_eq!(wide.last(), Some(&0));
        assert!(set_clipboard_bytes(CF_UNICODETEXT, &[]).is_err());
        apply_dark_window_frame(0);
    }
}
