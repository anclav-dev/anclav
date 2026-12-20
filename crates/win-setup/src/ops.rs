//! Install, upgrade, relocate, manifest-scoped uninstall, and self-delete worker operations.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anclav_win_host::{check_path_and_ancestors_safe, validate_win_path_lexical};
use serde::{Deserialize, Serialize};

use crate::state::{self, InstallOptions, ProgressEvent, UninstallOptions};
use crate::{paths, payload, win32};

pub const MANIFEST_FILE: &str = ".anclav-install-manifest.json";
const DESKTOP_EXE: &str = "anclav-desktop.exe";
const CLI_EXE: &str = "anclav.exe";
const UNINSTALLER_EXE: &str = "anclav-uninstall.exe";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallManifest {
    version: String,
    files: Vec<String>,
    desktop_shortcut: bool,
    start_menu: bool,
    add_to_path: bool,
}

fn emit(cb: &mut dyn FnMut(ProgressEvent), stage: &str, percent: u8, detail: impl Into<String>) {
    cb(ProgressEvent { stage: stage.to_owned(), percent, detail: detail.into() });
}

/// Validates a registry- or CLI-supplied install directory lexically and against reparse points.
pub(crate) fn validate_existing_install_dir(dir: &Path) -> Result<(), String> {
    validate_win_path_lexical(dir).map_err(|e| format!("blocked install dir: {e}"))?;
    check_path_and_ancestors_safe(dir).map_err(|e| format!("blocked install dir: {e}"))
}

/// Runs a full install, upgrade, reinstall, or relocation into `opts.target_dir`.
pub fn run_install(
    opts: &InstallOptions,
    on_progress: &mut dyn FnMut(ProgressEvent),
) -> Result<PathBuf, String> {
    let prev = win32::read_installed_record();
    let prev_dir = prev.as_ref().map(|r| r.install_dir.as_str());
    let (target_dir, _) = paths::normalize_install_path(&opts.target_dir, prev_dir)?;
    let required = state::required_bytes_for(payload::inspect_self_payload());
    let check = paths::inspect_install_path(&target_dir.to_string_lossy(), prev_dir, required);
    if !check.valid {
        return Err(check.error_code.unwrap_or_else(|| "invalid_path".to_owned()));
    }
    paths::check_dir_writable(&target_dir)?;

    let old_dir_relocate = prev
        .as_ref()
        .map(|r| r.install_dir.trim())
        .filter(|d| !d.is_empty() && !paths::same_install_path(d, &target_dir))
        .map(PathBuf::from)
        .filter(|p| validate_existing_install_dir(p).is_ok());
    let mut stop_dirs = vec![target_dir.as_path()];
    if let Some(old_dir) = old_dir_relocate.as_deref() {
        stop_dirs.push(old_dir);
    }

    emit(on_progress, "stopping", 5, "");
    win32::stop_running_anclav(&stop_dirs, Duration::from_secs(5))?;

    let old_same = read_manifest(&target_dir).ok();
    let mut files = payload::verify_and_extract_self(&target_dir, &mut |stage, pct, detail| {
        emit(on_progress, stage, pct, detail);
    })?;
    ensure_uninstaller_present(&target_dir, &mut files)?;
    if let Some(old_m) = old_same {
        remove_stale_files(&target_dir, &old_m.files, &files);
    }

    let manifest = InstallManifest {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        files: files.clone(),
        desktop_shortcut: opts.desktop_shortcut,
        start_menu: opts.start_menu,
        add_to_path: opts.add_to_path,
    };
    write_manifest(&target_dir, &manifest)?;

    if let Some(old_dir) = old_dir_relocate {
        let old_cli = old_dir.join(CLI_EXE);
        if old_cli.is_file() && check_path_and_ancestors_safe(&old_cli).is_ok() {
            let _ = win32::run_hidden_exe(&old_cli, &["--unregister-path"]);
        }
        let _ = remove_manifest_files(&old_dir, false);
    }

    configure_install(&target_dir, opts, &files, on_progress)?;
    emit(on_progress, "done", 100, target_dir.to_string_lossy().into_owned());
    let desktop_exe = target_dir.join(DESKTOP_EXE);
    if opts.launch_after && desktop_exe.is_file() && check_path_and_ancestors_safe(&desktop_exe).is_ok() {
        win32::launch_detached(&desktop_exe, &[])?;
    }
    Ok(target_dir)
}

fn configure_install(
    target_dir: &Path,
    opts: &InstallOptions,
    files: &[String],
    on_progress: &mut dyn FnMut(ProgressEvent),
) -> Result<(), String> {
    let (cli_exe, desktop_exe, uninst_exe) = (
        target_dir.join(CLI_EXE),
        target_dir.join(DESKTOP_EXE),
        target_dir.join(UNINSTALLER_EXE),
    );
    emit(on_progress, "configuring", 85, "");
    if cli_exe.is_file() && check_path_and_ancestors_safe(&cli_exe).is_ok() {
        if opts.add_to_path {
            win32::run_hidden_exe(&cli_exe, &["--register-path"])?;
        } else {
            let _ = win32::run_hidden_exe(&cli_exe, &["--unregister-path"]);
        }
    }
    emit(on_progress, "configuring", 90, "");
    apply_shortcut(win32::start_menu_shortcut_path(), opts.start_menu, &desktop_exe)?;
    apply_shortcut(win32::desktop_shortcut_path(), opts.desktop_shortcut, &desktop_exe)?;
    emit(on_progress, "configuring", 94, "");
    win32::set_autostart(&desktop_exe, opts.autostart)?;
    emit(on_progress, "configuring", 97, "");
    let size_kb = installed_size_kb(target_dir, files);
    win32::write_installed_record(env!("CARGO_PKG_VERSION"), target_dir, &uninst_exe, size_kb)
}

fn apply_shortcut(lnk: Option<PathBuf>, enable: bool, desktop_exe: &Path) -> Result<(), String> {
    let Some(lnk) = lnk else { return Ok(()) };
    if enable && desktop_exe.is_file() {
        win32::create_shortcut(desktop_exe, &lnk, "anclav", desktop_exe)
    } else {
        remove_shortcut_file(&lnk);
        Ok(())
    }
}

/// Uninstalls `anclav` safely using the install manifest, optionally removing WSL2 engine and data.
pub fn run_uninstall(
    opts: &UninstallOptions,
    on_progress: &mut dyn FnMut(ProgressEvent),
) -> Result<(), String> {
    let install_dir = resolve_uninstall_dir()?;
    validate_existing_install_dir(&install_dir)?;

    emit(on_progress, "stopping", 10, "");
    win32::stop_running_anclav(&[install_dir.as_path()], Duration::from_secs(5))?;

    emit(on_progress, "removing", 25, "");
    let cli_exe = install_dir.join(CLI_EXE);
    if cli_exe.is_file() && check_path_and_ancestors_safe(&cli_exe).is_ok() {
        let _ = win32::run_hidden_exe(&cli_exe, &["--unregister-path"]);
    }
    emit(on_progress, "removing", 40, "");
    if let Some(lnk) = win32::start_menu_shortcut_path() { remove_shortcut_file(&lnk); }
    if let Some(lnk) = win32::desktop_shortcut_path() { remove_shortcut_file(&lnk); }
    let _ = win32::set_autostart(&install_dir.join(DESKTOP_EXE), false);
    let _ = win32::delete_installed_record();

    emit(on_progress, "removing", 60, "");
    let current_exe = std::env::current_exe().ok();
    let keep_self = current_exe.as_deref().is_some_and(|exe| is_self_uninstaller(exe, &install_dir));
    remove_manifest_files(&install_dir, keep_self)?;

    if opts.remove_data {
        emit(on_progress, "removing", 80, "");
        let _ = win32::unregister_wsl_engine();
        if let Some(local_data) = win32::local_app_data_dir() {
            let _ = remove_dir_tree_safe(&local_data.join("anclav"));
        }
    }
    if keep_self && let Some(self_exe) = current_exe {
        spawn_self_delete_worker(&self_exe, &install_dir)?;
    }
    emit(on_progress, "done", 100, "");
    Ok(())
}

/// Detached worker spawned from `%TEMP%` to wait for `parent_pid` and delete
/// `anclav-uninstall.exe`, `.anclav-install-manifest.json`, and an empty `install_dir`.
pub fn run_uninstall_worker(install_dir: &Path, parent_pid: Option<u32>) {
    if validate_existing_install_dir(install_dir).is_ok() {
        cleanup_uninstaller_files(install_dir, parent_pid);
    }
}

fn cleanup_uninstaller_files(install_dir: &Path, parent_pid: Option<u32>) {
    if check_path_and_ancestors_safe(install_dir).is_err() { return; }
    if let Some(pid) = parent_pid {
        win32::wait_for_pid_exit(pid, Duration::from_secs(120));
    }
    if check_path_and_ancestors_safe(install_dir).is_err() { return; }
    let (uninst, manifest) = (install_dir.join(UNINSTALLER_EXE), install_dir.join(MANIFEST_FILE));
    for _ in 0..30 {
        remove_safe_regular_file(&uninst);
        remove_safe_regular_file(&manifest);
        if !uninst.exists() && !manifest.exists() { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_dir(install_dir);
}

/// Launches the installed `anclav-desktop.exe` detached after validating the registry path.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn launch_installed_app() -> Result<(), String> {
    let rec = win32::read_installed_record()
        .ok_or_else(|| "anclav installation record not found".to_owned())?;
    let install_dir = PathBuf::from(rec.install_dir.trim());
    validate_existing_install_dir(&install_dir)?;
    let exe = install_dir.join(DESKTOP_EXE);
    check_path_and_ancestors_safe(&exe).map_err(|e| format!("blocked desktop executable: {e}"))?;
    if !exe.is_file() {
        return Err(format!("desktop executable not found: {}", exe.display()));
    }
    win32::launch_detached(&exe, &[])
}

fn is_self_uninstaller(exe: &Path, install_dir: &Path) -> bool {
    let raw = exe.to_string_lossy();
    let Some((parent, name)) = raw.rsplit_once(['\\', '/']) else { return false; };
    name.eq_ignore_ascii_case(UNINSTALLER_EXE)
        && paths::same_install_path(&install_dir.to_string_lossy(), Path::new(parent))
}

fn resolve_uninstall_dir() -> Result<PathBuf, String> {
    if let Some(rec) = win32::read_installed_record() && !rec.install_dir.trim().is_empty() {
        return Ok(PathBuf::from(rec.install_dir.trim()));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
        && parent.join(MANIFEST_FILE).is_file()
    {
        return Ok(parent.to_path_buf());
    }
    Err("anclav installation directory not found".into())
}

fn ensure_uninstaller_present(target_dir: &Path, files: &mut Vec<String>) -> Result<(), String> {
    let dest = target_dir.join(UNINSTALLER_EXE);
    if !dest.is_file() && let Ok(self_exe) = std::env::current_exe() {
        check_path_and_ancestors_safe(&dest).map_err(|e| format!("blocked uninstaller path: {e}"))?;
        fs::copy(&self_exe, &dest).map_err(|e| format!("install uninstaller: {e}"))?;
    }
    if dest.is_file() && !files.iter().any(|f| f.eq_ignore_ascii_case(UNINSTALLER_EXE)) {
        files.push(UNINSTALLER_EXE.to_owned());
    }
    Ok(())
}

fn spawn_self_delete_worker(self_exe: &Path, install_dir: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let temp_dir = std::env::temp_dir();
    let mut staged = None;
    for attempt in 0..16u32 {
        let candidate = temp_dir.join(format!("anclav-uninst-{pid}-{nanos:x}-{attempt}.exe"));
        check_path_and_ancestors_safe(&candidate).map_err(|e| format!("blocked temp worker path: {e}"))?;
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => { staged = Some((candidate, file)); break; }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("stage uninstall worker: {e}")),
        }
    }
    let (tmp, mut dst) = staged.ok_or_else(|| "stage uninstall worker: failed to allocate unique temp path".to_owned())?;
    let copy_res = File::open(self_exe).and_then(|mut src| io::copy(&mut src, &mut dst).and_then(|_| dst.flush()));
    drop(dst);
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("stage uninstall worker: {e}"));
    }
    let (dir_arg, pid_arg) = (install_dir.to_string_lossy(), pid.to_string());
    win32::launch_detached(&tmp, &["--uninstall-worker", dir_arg.as_ref(), "--parent-pid", &pid_arg]).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

fn read_manifest(install_dir: &Path) -> Result<InstallManifest, String> {
    let data = fs::read_to_string(install_dir.join(MANIFEST_FILE)).map_err(|e| format!("read manifest: {e}"))?;
    serde_json::from_str(&data).map_err(|e| format!("parse manifest: {e}"))
}

fn write_manifest(install_dir: &Path, manifest: &InstallManifest) -> Result<(), String> {
    let dest = install_dir.join(MANIFEST_FILE);
    check_path_and_ancestors_safe(&dest).map_err(|e| format!("blocked manifest path: {e}"))?;
    let json = serde_json::to_string_pretty(manifest).map_err(|e| format!("serialize manifest: {e}"))?;
    let (tmp, mut out) = payload::create_unique_temp_beside(&dest)?;
    if let Err(e) = out.write_all(json.as_bytes()).and_then(|()| out.flush()) {
        drop(out);
        let _ = fs::remove_file(&tmp);
        return Err(format!("write manifest: {e}"));
    }
    drop(out);
    payload::rename_with_retry(&tmp, &dest)
}

fn remove_stale_files(install_dir: &Path, old_files: &[String], new_files: &[String]) {
    let keep: HashSet<String> = new_files.iter().map(|s| s.to_ascii_lowercase()).collect();
    for rel in old_files {
        if !keep.contains(&rel.to_ascii_lowercase()) && payload::validate_rel_path(rel).is_ok() {
            remove_safe_regular_file(&payload::join_rel_path(install_dir, rel));
        }
    }
}

/// Removes ONLY manifest-listed files and empty parent directories inside `install_dir`.
pub(crate) fn remove_manifest_files(install_dir: &Path, keep_self: bool) -> Result<(), String> {
    check_path_and_ancestors_safe(install_dir).map_err(|e| format!("blocked install dir: {e}"))?;
    let mut subdirs: HashSet<PathBuf> = HashSet::new();
    if let Ok(manifest) = read_manifest(install_dir) {
        for rel in &manifest.files {
            if payload::validate_rel_path(rel).is_err() || (keep_self && rel.eq_ignore_ascii_case(UNINSTALLER_EXE)) {
                continue;
            }
            let target = payload::join_rel_path(install_dir, rel);
            remove_safe_regular_file(&target);
            let mut cur = target.parent();
            while let Some(dir) = cur && dir != install_dir {
                subdirs.insert(dir.to_path_buf());
                cur = dir.parent();
            }
        }
    } else {
        for name in [DESKTOP_EXE, CLI_EXE] { remove_safe_regular_file(&install_dir.join(name)); }
        if !keep_self { remove_safe_regular_file(&install_dir.join(UNINSTALLER_EXE)); }
    }
    let mut ordered: Vec<PathBuf> = subdirs.into_iter().collect();
    ordered.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for dir in ordered { let _ = fs::remove_dir(&dir); }
    if !keep_self {
        remove_regular_file(&install_dir.join(MANIFEST_FILE));
        let _ = fs::remove_dir(install_dir);
    }
    Ok(())
}

fn remove_dir_tree_safe(dir: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() { return Ok(()); }
    check_path_and_ancestors_safe(dir)?;
    for entry_res in fs::read_dir(dir)? {
        let Ok(entry) = entry_res else { continue };
        let path = entry.path();
        let Ok(cm) = fs::symlink_metadata(&path) else { continue };
        if cm.file_type().is_symlink() { continue; }
        if cm.is_dir() { let _ = remove_dir_tree_safe(&path); } else if cm.is_file() { let _ = fs::remove_file(&path); }
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}

fn remove_safe_regular_file(path: &Path) {
    if check_path_and_ancestors_safe(path).is_ok() {
        remove_regular_file(path);
    }
}

fn remove_regular_file(path: &Path) {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) {
        let _ = fs::remove_file(path);
    }
}

fn remove_shortcut_file(lnk: &Path) {
    remove_regular_file(lnk);
    if let Some(p) = lnk.parent() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("anclav")) {
        let _ = fs::remove_dir(p);
    }
}

fn installed_size_kb(install_dir: &Path, files: &[String]) -> u32 {
    let bytes: u64 = files.iter()
        .filter(|rel| payload::validate_rel_path(rel).is_ok())
        .filter_map(|rel| fs::symlink_metadata(payload::join_rel_path(install_dir, rel)).ok())
        .map(|m| m.len())
        .sum();
    u32::try_from(bytes.saturating_add(1023) / 1024).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "ops_tests.rs"]
mod tests;
