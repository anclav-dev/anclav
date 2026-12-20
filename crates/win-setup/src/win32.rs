#![allow(unsafe_code)]
//! Audited Win32 FFI layer for the Windows installer (registry, COM `.lnk` shortcuts,
//! DWM dark frame, process shutdown, disk space, known folders, dialogs, and WSL cleanup).

use std::path::Path;

/// Installed `anclav` version and directory detected from Registry or `%LOCALAPPDATA%`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledRecord { pub version: String, pub install_dir: String }

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lang_id_to_code(lang_id: u16) -> &'static str {
    match lang_id & 0x03FF { 0x19 => "ru", 0x0A => "es", 0x04 => "zh", 0x11 => "ja", 0x12 => "ko", _ => "en" }
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn clean_reg_dir(raw: &str) -> String { raw.trim().trim_matches('"').trim().to_owned() }
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_valid_local_app_data(path: &Path) -> bool {
    if anclav_win_host::validate_win_path_lexical(path).is_err() { return false; }
    let s = path.to_string_lossy();
    let trimmed = s.trim();
    let body = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    body.get(3..).is_some_and(|r| r.split(['\\', '/']).any(|seg| !seg.is_empty() && seg != "."))
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn path_within_any_dir(exe_path: &str, dirs: &[&Path]) -> bool {
    let norm = |s: &str| {
        let t = s.trim();
        t.strip_prefix(r"\\?\").unwrap_or(t).replace('/', "\\").trim_end_matches('\\').to_lowercase()
    };
    let exe = norm(exe_path);
    !exe.is_empty() && dirs.iter().any(|d| {
        let base = norm(&d.to_string_lossy());
        !base.is_empty() && exe.starts_with(&base) && exe.as_bytes().get(base.len()) == Some(&b'\\')
    })
}

pub use imp::{
    attach_parent_console, create_shortcut, default_install_dir, delete_installed_record, desktop_shortcut_path,
    disk_free_bytes, launch_detached, local_app_data_dir, query_autostart, read_installed_record, run_hidden_exe,
    set_autostart, show_error_dialog, start_menu_shortcut_path, stop_running_anclav, unregister_wsl_engine,
    user_ui_lang, wait_for_pid_exit, write_installed_record,
};
#[cfg(windows)]
pub use imp::apply_dark_frame;

#[cfg(not(windows))]
#[allow(clippy::unnecessary_wraps)]
mod imp {
    use super::InstalledRecord;
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    pub fn attach_parent_console() {}
    pub fn show_error_dialog(_: &str, _: &str) {}
    pub fn wait_for_pid_exit(_: u32, _: Duration) {}
    pub fn read_installed_record() -> Option<InstalledRecord> { None }
    pub fn write_installed_record(_: &str, _: &Path, _: &Path, _: u32) -> Result<(), String> { Err("Windows only".into()) }
    pub fn delete_installed_record() -> Result<(), String> { Err("Windows only".into()) }
    pub fn disk_free_bytes(_: &Path) -> Option<u64> { None }
    pub fn default_install_dir() -> Result<PathBuf, String> { Err("Windows only".into()) }
    pub fn user_ui_lang() -> &'static str { "en" }
    pub fn create_shortcut(_: &Path, _: &Path, _: &str, _: &Path) -> Result<(), String> { Err("Windows only".into()) }
    pub fn start_menu_shortcut_path() -> Option<PathBuf> { None }
    pub fn desktop_shortcut_path() -> Option<PathBuf> { None }
    pub fn stop_running_anclav(_: &[&Path], _: Duration) -> Result<(), String> { Ok(()) }
    pub fn launch_detached(_: &Path, _: &[&str]) -> Result<(), String> { Err("Windows only".into()) }
    pub fn run_hidden_exe(_: &Path, _: &[&str]) -> Result<(), String> { Err("Windows only".into()) }
    pub fn set_autostart(_: &Path, _: bool) -> Result<(), String> { Err("Windows only".into()) }
    pub fn query_autostart() -> bool { false }
    pub fn unregister_wsl_engine() -> Result<(), String> { Err("Windows only".into()) }
    pub fn local_app_data_dir() -> Option<PathBuf> { None }
}

#[cfg(windows)]
mod imp {
    use super::{InstalledRecord, clean_reg_dir, is_valid_local_app_data, lang_id_to_code, path_within_any_dir};
    use std::ffi::{OsStr, OsString, c_void};
    use std::os::windows::{ffi::{OsStrExt, OsStringExt}, process::CommandExt};
    use std::{fs, path::{Path, PathBuf}, process::{Command, Stdio}, ptr, time::{Duration, Instant}};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, S_FALSE, S_OK};
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, SHGetKnownFolderPath};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, MB_ICONERROR, MB_OK, MessageBoxW, PostMessageW, WM_CLOSE};
    use windows_sys::core::GUID;

    const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\anclav";
    const AUTOSTART_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const AUTOSTART_VAL: &str = "anclav";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_FLAGS: u32 = 0x0000_0008 | 0x0000_0200;
    static CLSID_SHELL_LINK: GUID = GUID::from_u128(0x0002_1401_0000_0000_c000_0000_0000_0046);
    static IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x0002_14f9_0000_0000_c000_0000_0000_0046);
    static IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000_010b_0000_0000_c000_0000_0000_0046);
    fn wide_str(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn wide_os(s: &OsStr) -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() }
    struct RegGuard(HKEY);
    impl Drop for RegGuard { fn drop(&mut self) { if !self.0.is_null() { /* SAFETY: open HKEY. */ unsafe { let _ = RegCloseKey(self.0); } } } }
    struct HandleGuard(HANDLE);
    impl Drop for HandleGuard { fn drop(&mut self) { if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE { /* SAFETY: owned HANDLE. */ unsafe { let _ = CloseHandle(self.0); } } } }
    struct ComStaGuard(bool);
    impl ComStaGuard {
        fn enter() -> Self {
            // SAFETY: null reserved ptr initializes COM STA; paired with `CoUninitialize` on S_OK/S_FALSE.
            let hr = unsafe { CoInitializeEx(ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).cast_unsigned()) };
            Self(hr == S_OK || hr == S_FALSE)
        }
    }
    impl Drop for ComStaGuard { fn drop(&mut self) { if self.0 { /* SAFETY: balances CoInitializeEx. */ unsafe { CoUninitialize(); } } } }
    #[repr(C)]
    struct UnknownVtbl { query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32, _add_ref: usize, release: unsafe extern "system" fn(*mut c_void) -> u32 }
    #[repr(C)]
    struct ShellLinkVtbl {
        unk: UnknownVtbl, _pad0: [usize; 4],
        set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32, _get_workdir: usize,
        set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32, _pad1: [usize; 7],
        set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32, _pad2: [usize; 2],
        set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    }
    #[repr(C)]
    struct PersistFileVtbl { unk: UnknownVtbl, _pad: [usize; 3], save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 }
    struct ComObj(*mut c_void);
    impl Drop for ComObj {
        fn drop(&mut self) { /* SAFETY: valid COM ptr with vtable. */ if !self.0.is_null() { unsafe { ((*(*self.0.cast::<*const UnknownVtbl>())).release)(self.0); } } }
    }

    pub fn attach_parent_console() {
        // SAFETY: attaching to parent console is safe; returns 0 when launched without a console.
        unsafe { let _ = AttachConsole(ATTACH_PARENT_PROCESS); }
    }
    pub fn show_error_dialog(title: &str, message: &str) {
        let (wt, wm) = (wide_str(title), wide_str(message));
        // SAFETY: `wm` and `wt` are NUL-terminated UTF-16; null HWND creates a top-level modal dialog.
        unsafe { let _ = MessageBoxW(ptr::null_mut(), wm.as_ptr(), wt.as_ptr(), MB_OK | MB_ICONERROR); }
    }
    pub fn wait_for_pid_exit(pid: u32, timeout: Duration) {
        if pid == 0 { return; }
        // SAFETY: opens target process strictly with `PROCESS_SYNCHRONIZE` to wait for exit.
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if h.is_null() { return; }
        let _guard = HandleGuard(h);
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: `h` is an owned process handle opened with `PROCESS_SYNCHRONIZE`.
        unsafe { let _ = WaitForSingleObject(h, ms); }
    }

    fn reg_create_hkcu(subkey: &str) -> Result<RegGuard, String> {
        let (sk, mut hkey) = (wide_str(subkey), ptr::null_mut());
        // SAFETY: `sk` is NUL-terminated UTF-16; `hkey` receives handle with `KEY_SET_VALUE`.
        let st = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, ptr::null(), &raw mut hkey, ptr::null_mut()) };
        if st == ERROR_SUCCESS { Ok(RegGuard(hkey)) } else { Err(format!("RegCreateKeyExW({subkey}) failed ({st})")) }
    }
    fn reg_read_sz(subkey: &str, name: &str) -> Option<String> {
        let (sk, nm, mut cb) = (wide_str(subkey), wide_str(name), 0u32);
        // SAFETY: `sk` and `nm` are NUL-terminated UTF-16; null data queries required byte count.
        let st = unsafe { RegGetValueW(HKEY_CURRENT_USER, sk.as_ptr(), nm.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), ptr::null_mut(), &raw mut cb) };
        if st != ERROR_SUCCESS || !(2..=65_536).contains(&cb) { return None; }
        let mut buf = vec![0u16; (cb as usize).div_ceil(2)];
        // SAFETY: `buf` has at least `cb` writable bytes.
        if unsafe { RegGetValueW(HKEY_CURRENT_USER, sk.as_ptr(), nm.as_ptr(), RRF_RT_REG_SZ, ptr::null_mut(), buf.as_mut_ptr().cast::<c_void>(), &raw mut cb) } != ERROR_SUCCESS { return None; }
        let n = (cb as usize / 2).min(buf.len());
        let end = buf[..n].iter().position(|&c| c == 0).unwrap_or(n);
        String::from_utf16(&buf[..end]).ok()
    }
    fn reg_set_raw(hkey: HKEY, name: &str, ty: REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
        let nm = wide_str(name);
        let cb = u32::try_from(data.len()).map_err(|_| "registry value too long".to_owned())?;
        // SAFETY: `hkey` is open for writing; `nm` is NUL-terminated UTF-16 and `data` has `cb` bytes.
        let st = unsafe { RegSetValueExW(hkey, nm.as_ptr(), 0, ty, data.as_ptr(), cb) };
        if st == ERROR_SUCCESS { Ok(()) } else { Err(format!("RegSetValueExW({name}) failed ({st})")) }
    }
    fn reg_set_sz(hkey: HKEY, name: &str, val: &str) -> Result<(), String> {
        let wv = wide_str(val);
        // SAFETY: `wv` is a valid contiguous `Vec<u16>` slice reinterpreted as `wv.len() * 2` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(wv.as_ptr().cast::<u8>(), wv.len().saturating_mul(2)) };
        reg_set_raw(hkey, name, REG_SZ, bytes)
    }

    pub fn read_installed_record() -> Option<InstalledRecord> {
        let version = reg_read_sz(UNINSTALL_KEY, "DisplayVersion").unwrap_or_default();
        if let Some(dir) = reg_read_sz(UNINSTALL_KEY, "InstallLocation") {
            let trimmed = clean_reg_dir(&dir);
            let cand = Path::new(&trimmed);
            if !trimmed.is_empty() && anclav_win_host::validate_win_path_lexical(cand).is_ok() && cand.join("anclav-desktop.exe").is_file() {
                return Some(InstalledRecord { version, install_dir: trimmed });
            }
        }
        let base = local_app_data_dir()?;
        for cand in [base.join("Programs").join("anclav"), base.join("anclav")] {
            if cand.join("anclav-desktop.exe").is_file() { return Some(InstalledRecord { version, install_dir: cand.to_string_lossy().into_owned() }); }
        }
        None
    }
    pub fn write_installed_record(version: &str, install_dir: &Path, uninstaller_exe: &Path, size_kb: u32) -> Result<(), String> {
        let guard = reg_create_hkcu(UNINSTALL_KEY)?;
        let (dir_s, uninst_s) = (install_dir.to_string_lossy(), uninstaller_exe.to_string_lossy());
        let (icon, uninst, quiet) = (format!("{dir_s}\\anclav-desktop.exe,0"), format!("\"{uninst_s}\" --uninstall"), format!("\"{uninst_s}\" --uninstall --silent"));
        for (k, v) in [
            ("DisplayName", "anclav"), ("DisplayVersion", version), ("Publisher", "anclav"), ("InstallLocation", &dir_s),
            ("DisplayIcon", &icon), ("UninstallString", &uninst), ("QuietUninstallString", &quiet), ("URLInfoAbout", "https://anclav.sh"),
        ] { reg_set_sz(guard.0, k, v)?; }
        for (k, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size_kb)] { reg_set_raw(guard.0, k, REG_DWORD, &v.to_ne_bytes())?; }
        Ok(())
    }
    pub fn delete_installed_record() -> Result<(), String> {
        let sk = wide_str(UNINSTALL_KEY);
        // SAFETY: `sk` is a NUL-terminated UTF-16 subkey path under HKCU.
        let st = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, sk.as_ptr()) };
        if st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("RegDeleteTreeW failed ({st})")) }
    }

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        let mut raw: *mut u16 = ptr::null_mut();
        // SAFETY: `id` is a valid KNOWNFOLDERID; `raw` is freed via `CoTaskMemFree` when non-null.
        let hr = unsafe { SHGetKnownFolderPath(id, 0, ptr::null_mut(), &raw mut raw) };
        if raw.is_null() { return None; }
        // SAFETY: `raw` was allocated by `SHGetKnownFolderPath` and is NUL-terminated UTF-16 when `hr >= 0`.
        unsafe {
            let res = (hr >= 0).then(|| {
                let mut len = 0usize;
                while *raw.add(len) != 0 && len < 32_768 { len += 1; }
                PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(raw, len)))
            });
            CoTaskMemFree(raw.cast::<c_void>());
            res
        }
    }
    pub fn local_app_data_dir() -> Option<PathBuf> {
        known_folder(&FOLDERID_LocalAppData).or_else(|| { let p = PathBuf::from(std::env::var_os("LOCALAPPDATA")?); is_valid_local_app_data(&p).then_some(p) })
    }
    pub fn default_install_dir() -> Result<PathBuf, String> { local_app_data_dir().map(|d| d.join("Programs").join("anclav")).ok_or_else(|| "LOCALAPPDATA unavailable".to_owned()) }
    pub fn start_menu_shortcut_path() -> Option<PathBuf> { known_folder(&FOLDERID_Programs).map(|d| d.join("anclav.lnk")) }
    pub fn desktop_shortcut_path() -> Option<PathBuf> { known_folder(&FOLDERID_Desktop).map(|d| d.join("anclav.lnk")) }
    pub fn disk_free_bytes(path: &Path) -> Option<u64> {
        let probe = path.ancestors().find(|a| a.exists()).map(Path::to_path_buf).or_else(|| {
            let s = path.to_string_lossy();
            let b = s.as_bytes();
            (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':').then(|| PathBuf::from(format!("{}:\\", b[0] as char)))
        })?;
        let (w, mut avail) = (wide_os(probe.as_os_str()), 0u64);
        // SAFETY: `w` is NUL-terminated UTF-16; `avail` receives free bytes available to caller.
        (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &raw mut avail, ptr::null_mut(), ptr::null_mut()) } != 0).then_some(avail)
    }
    pub fn user_ui_lang() -> &'static str { /* SAFETY: always safe Win32 query. */ lang_id_to_code(unsafe { GetUserDefaultUILanguage() }) }
    pub fn apply_dark_frame(hwnd: isize) {
        if hwnd == 0 { return; }
        let (h, dark, round, border): (HWND, i32, u32, u32) = (ptr::with_exposed_provenance_mut(hwnd.cast_unsigned()), 1, 2, 0x0026_2626);
        // SAFETY: `h` is a live top-level HWND; attribute pointers match their 4-byte sizes.
        unsafe {
            let _ = DwmSetWindowAttribute(h, 20, (&raw const dark).cast::<c_void>(), 4);
            let _ = DwmSetWindowAttribute(h, 33, (&raw const round).cast::<c_void>(), 4);
            let _ = DwmSetWindowAttribute(h, 34, (&raw const border).cast::<c_void>(), 4);
        }
    }

    pub fn create_shortcut(target: &Path, shortcut_path: &Path, description: &str, icon: &Path) -> Result<(), String> {
        if let Some(parent) = shortcut_path.parent() { let _ = fs::create_dir_all(parent); }
        let (_com, mut sl_raw) = (ComStaGuard::enter(), ptr::null_mut::<c_void>());
        // SAFETY: COM STA is initialized; `CoCreateInstance` returns an owned `IShellLinkW` pointer.
        let hr = unsafe { CoCreateInstance(&raw const CLSID_SHELL_LINK, ptr::null_mut(), CLSCTX_INPROC_SERVER, &raw const IID_ISHELL_LINK_W, &raw mut sl_raw) };
        if hr < 0 || sl_raw.is_null() { return Err(format!("CoCreateInstance(ShellLink) failed (0x{hr:08x})")); }
        let (sl, w_dir) = (ComObj(sl_raw), target.parent().map(|p| wide_os(p.as_os_str())));
        let (w_tgt, w_desc, w_icon, w_lnk) = (wide_os(target.as_os_str()), wide_str(description), wide_os(icon.as_os_str()), wide_os(shortcut_path.as_os_str()));
        // SAFETY: `sl.0` is a valid `IShellLinkW` whose vtable matches `ShellLinkVtbl`; all strings are NUL-terminated UTF-16.
        unsafe {
            let vt = *sl.0.cast::<*const ShellLinkVtbl>();
            if ((*vt).set_path)(sl.0, w_tgt.as_ptr()) < 0 { return Err("IShellLinkW::SetPath failed".into()); }
            if let Some(ref wd) = w_dir { let _ = ((*vt).set_working_directory)(sl.0, wd.as_ptr()); }
            let _ = ((*vt).set_description)(sl.0, w_desc.as_ptr());
            let _ = ((*vt).set_icon_location)(sl.0, w_icon.as_ptr(), 0);
            let mut pf_raw: *mut c_void = ptr::null_mut();
            let qhr = ((*vt).unk.query_interface)(sl.0, &raw const IID_IPERSIST_FILE, &raw mut pf_raw);
            if qhr < 0 || pf_raw.is_null() { return Err(format!("QueryInterface(IPersistFile) failed (0x{qhr:08x})")); }
            let pf = ComObj(pf_raw);
            if ((**pf.0.cast::<*const PersistFileVtbl>()).save)(pf.0, w_lnk.as_ptr(), 1) < 0 { return Err("IPersistFile::Save failed".into()); }
        }
        Ok(())
    }

    fn process_image_path(pid: u32) -> Option<String> {
        // SAFETY: opens process read-only with `PROCESS_QUERY_LIMITED_INFORMATION`.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() { return None; }
        let (_guard, mut buf, mut len) = (HandleGuard(h), vec![0u16; 4096], 4096u32);
        // SAFETY: `buf` has space for `len` UTF-16 code units; `QueryFullProcessImageNameW` updates `len`.
        let ok = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &raw mut len) };
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]))
    }
    fn find_target_pids(install_dirs: &[&Path]) -> Vec<u32> {
        let mut pids = Vec::new();
        // SAFETY: `TH32CS_SNAPPROCESS` captures a read-only process snapshot freed by `HandleGuard`.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap.is_null() || snap == INVALID_HANDLE_VALUE { return pids; }
        let _guard = HandleGuard(snap);
        let (self_pid, Ok(sz)) = (std::process::id(), u32::try_from(size_of::<PROCESSENTRY32W>())) else { return pids; };
        let mut pe = PROCESSENTRY32W { dwSize: sz, ..PROCESSENTRY32W::default() };
        // SAFETY: `pe.dwSize` equals `size_of::<PROCESSENTRY32W>()`; `snap` is valid.
        let mut ok = unsafe { Process32FirstW(snap, &raw mut pe) };
        while ok != 0 {
            let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(pe.szExeFile.len());
            if pe.th32ProcessID != self_pid && let Ok(name) = String::from_utf16(&pe.szExeFile[..end]) {
                let is_helper = name.eq_ignore_ascii_case("anclav.exe") || name.eq_ignore_ascii_case("anclav-native-host.exe");
                if name.eq_ignore_ascii_case("anclav-desktop.exe")
                    || (is_helper && !install_dirs.is_empty() && process_image_path(pe.th32ProcessID).is_some_and(|img| path_within_any_dir(&img, install_dirs)))
                { pids.push(pe.th32ProcessID); }
            }
            // SAFETY: `snap` is valid and `pe` was initialized by `Process32FirstW`.
            ok = unsafe { Process32NextW(snap, &raw mut pe) };
        }
        pids
    }
    unsafe extern "system" fn close_matching_window(hwnd: HWND, lparam: LPARAM) -> i32 {
        let mut pid: u32 = 0;
        // SAFETY: `hwnd` is enumerated by `EnumWindows`; `lparam` points to `&Vec<u32>` alive during `EnumWindows`.
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, &raw mut pid);
            let pids = &*ptr::with_exposed_provenance::<Vec<u32>>(lparam.cast_unsigned());
            if pids.contains(&pid) { let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0); }
        }
        1
    }
    pub fn stop_running_anclav(install_dirs: &[&Path], timeout: Duration) -> Result<(), String> {
        let pids = find_target_pids(install_dirs);
        if pids.is_empty() { return Ok(()); }
        let lp = (&raw const pids).expose_provenance().cast_signed();
        // SAFETY: `pids` stays pinned on stack for the synchronous duration of `EnumWindows`.
        unsafe { let _ = EnumWindows(Some(close_matching_window), lp); }
        let deadline = Instant::now() + timeout.min(Duration::from_millis(1200));
        while Instant::now() < deadline {
            if find_target_pids(install_dirs).is_empty() { return Ok(()); }
            std::thread::sleep(Duration::from_millis(100));
        }
        for pid in find_target_pids(install_dirs) {
            // SAFETY: opens target process to terminate and wait for exit.
            let h = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
            if !h.is_null() {
                let _hg = HandleGuard(h);
                // SAFETY: `h` has `PROCESS_TERMINATE | PROCESS_SYNCHRONIZE` access.
                unsafe { let _ = TerminateProcess(h, 1); let _ = WaitForSingleObject(h, 3000); }
            }
        }
        let leftover = find_target_pids(install_dirs);
        if leftover.is_empty() { Ok(()) } else { Err(format!("could not stop running anclav process(es): {leftover:?}")) }
    }

    pub fn launch_detached(exe: &Path, args: &[&str]) -> Result<(), String> {
        Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .creation_flags(DETACHED_FLAGS).spawn().map(|_| ()).map_err(|e| format!("failed to launch {}: {e}", exe.display()))
    }
    pub fn run_hidden_exe(exe: &Path, args: &[&str]) -> Result<(), String> {
        let out = Command::new(exe).args(args).stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW)
            .output().map_err(|e| format!("failed to run {}: {e}", exe.display()))?;
        if out.status.success() { Ok(()) } else { Err(format!("{} exited with {}", exe.display(), out.status)) }
    }
    pub fn set_autostart(exe: &Path, enable: bool) -> Result<(), String> {
        if enable { let g = reg_create_hkcu(AUTOSTART_KEY)?; return reg_set_sz(g.0, AUTOSTART_VAL, &format!("\"{}\"", exe.display())); }
        let (sk, nm, mut hkey) = (wide_str(AUTOSTART_KEY), wide_str(AUTOSTART_VAL), ptr::null_mut());
        // SAFETY: `sk` is NUL-terminated UTF-16; `hkey` receives the opened handle.
        let st = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sk.as_ptr(), 0, KEY_SET_VALUE, &raw mut hkey) };
        if st == ERROR_FILE_NOT_FOUND { return Ok(()); }
        if st != ERROR_SUCCESS { return Err(format!("RegOpenKeyExW(Run) failed ({st})")); }
        let guard = RegGuard(hkey);
        // SAFETY: `guard.0` has `KEY_SET_VALUE`; `nm` is NUL-terminated UTF-16.
        let del = unsafe { RegDeleteValueW(guard.0, nm.as_ptr()) };
        if del == ERROR_SUCCESS || del == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("RegDeleteValueW failed ({del})")) }
    }
    pub fn query_autostart() -> bool { reg_read_sz(AUTOSTART_KEY, AUTOSTART_VAL).is_some_and(|v| !v.trim().is_empty()) }
    pub fn unregister_wsl_engine() -> Result<(), String> {
        let wsl = anclav_win_host::system_windows_root().join("System32").join("wsl.exe");
        if !wsl.is_file() { return Ok(()); }
        let _ = Command::new(&wsl).args(["--unregister", anclav_win_host::ENGINE_DISTRO]).env_remove("WSLENV")
            .stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| format!("failed to run wsl.exe: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_lang_ids_cleans_reg_dirs_and_validates_paths() {
        for (id, expected) in [(0x0419, "ru"), (0x0C0A, "es"), (0x0804, "zh"), (0x0411, "ja"), (0x0412, "ko"), (0x0409, "en"), (0x040C, "en")] {
            assert_eq!(lang_id_to_code(id), expected);
        }
        assert_eq!(clean_reg_dir("  \"C:\\Users\\dev\\AppData\\Local\\Programs\\anclav\"  "), r"C:\Users\dev\AppData\Local\Programs\anclav");
        assert!(is_valid_local_app_data(Path::new(r"C:\Users\dev\AppData\Local")));
        for bad in [r"C:\", r"\\server\share\local", r"relative\path"] { assert!(!is_valid_local_app_data(Path::new(bad))); }
        let dirs = [Path::new(r"C:\Users\dev\AppData\Local\Programs\anclav")];
        assert!(path_within_any_dir(r"c:\users\dev\appdata\local\programs\anclav\anclav.exe", &dirs));
        assert!(!path_within_any_dir(r"C:\Users\dev\AppData\Local\Programs\anclav2\anclav.exe", &dirs));
        assert!(!path_within_any_dir(r"D:\Other\anclav.exe", &dirs));
    }
}
