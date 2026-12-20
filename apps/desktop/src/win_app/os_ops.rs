//! Native Windows OS helpers for the thin shell: `ShellExecuteW` URL launch,
//! direct HKCU Run registry autostart, symlink ancestry checks, Windows Terminal /
//! `conhost` SSH launch, Explorer reveal, and Win32 clipboard delegation.

use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_win_host::{
    ENGINE_CLI_PATH, ENGINE_DISTRO, ENGINE_USER, WIN_AUTOSTART_VALUE, WinShellError,
    terminal_ssh_spec, validate_external_url, windows_to_wsl,
};

use crate::win_app::{win32_clipboard, win32_ffi, win32_fs};

#[cfg(target_os = "windows")]
use crate::win_app::CREATE_NO_WINDOW;

pub(crate) const RELEASE_URL_PREFIX: &str = "https://github.com/anclav-dev/anclav/releases";

/// Resolves a trusted binary inside `%SystemRoot%\System32` (never arbitrary `PATH`).
pub(crate) fn system32_exe(name: &str) -> PathBuf {
    anclav_win_host::system_windows_root().join("System32").join(name)
}

/// Resolves `%SystemRoot%\explorer.exe`.
pub(crate) fn explorer_exe() -> PathBuf {
    anclav_win_host::system_windows_root().join("explorer.exe")
}

/// Validates an external `http://`/`https://` URL before passing it to `ShellExecuteW`.
/// Allows valid `%` percent-encoding and `&` query separators while rejecting control
/// characters, quotes, whitespace, and backslashes.
pub(crate) fn validate_open_url(url: &str) -> Result<&str, WinShellError> {
    let safe = validate_external_url(url).map_err(|e| WinShellError::failed("invalid_url", e))?;
    if safe.contains('\\') {
        return Err(WinShellError::failed("invalid_url", "disallowed URL character"));
    }
    Ok(safe)
}

pub(crate) fn validate_release_url(url: &str) -> Result<&str, WinShellError> {
    let safe = validate_open_url(url)?;
    let bad_prefix = || {
        WinShellError::failed(
            "invalid_url",
            "release URL must point to github.com/anclav-dev/anclav/releases",
        )
    };
    let rest = safe.strip_prefix(RELEASE_URL_PREFIX).ok_or_else(bad_prefix)?;
    if rest.as_bytes().first().is_some_and(|b| !matches!(b, b'/' | b'?' | b'#')) {
        return Err(bad_prefix());
    }
    if safe.contains("..") {
        return Err(WinShellError::failed("invalid_url", "release URL must not contain path traversal"));
    }
    Ok(safe)
}

pub(crate) fn open_url(url: &str) -> Result<(), WinShellError> {
    let safe = validate_open_url(url)?;
    win32_ffi::shell_open_url(safe)
        .map_err(|e| WinShellError::failed("open_url_failed", e))
}

/// Runs [`open_url`] on a dedicated fresh OS thread so `CoInitializeEx(STA)` never
/// collides with an MTA-initialized Tokio blocking worker thread.
pub(crate) async fn open_url_sta(url: String) -> Result<(), WinShellError> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("anclav-shell-open".into())
        .spawn(move || {
            let _ = tx.send(open_url(&url));
        })
        .map_err(|e| WinShellError::failed("open_url_failed", e.to_string()))?;
    rx.await
        .map_err(|e| WinShellError::failed("open_url_failed", e.to_string()))?
}

pub(crate) fn vault_locked_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(r"AppData\Local")))?;
    let path = base.join("anclav").join("vault.locked");
    win32_fs::validate_win_path_lexical(&path).ok()?;
    Some(path)
}

/// Writes `%LOCALAPPDATA%\anclav\vault.locked` after Panic Lock All so standalone
/// `anclav.exe` CLI invocations stay blocked until the desktop app unlocks.
pub(crate) fn write_vault_locked_sentinel() {
    let Some(path) = vault_locked_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        if reject_windows_reparse_existing_ancestor(parent).is_err() {
            return;
        }
        if std::fs::create_dir_all(parent).is_err() || reject_windows_reparse(parent).is_err() {
            return;
        }
    }
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && (!meta.file_type().is_file() || reject_windows_reparse(&path).is_err())
        && std::fs::remove_dir(&path).or_else(|_| std::fs::remove_file(&path)).is_err()
    {
        return;
    }
    if let Err(err) = std::fs::write(&path, b"locked\n") {
        eprintln!("anclav-win: failed to write {}: {err}", path.display());
    }
}

/// Removes `%LOCALAPPDATA%\anclav\vault.locked` when the user unlocks or reopens the app.
pub(crate) fn clear_vault_locked_sentinel() {
    if let Some(path) = vault_locked_path()
        && path.parent().is_some_and(|p| reject_windows_reparse_existing_ancestor(p).is_ok())
    {
        let _ = std::fs::remove_file(path);
    }
}

/// Queries `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` for the `anclav` entry.
pub(crate) fn query_autostart_registry() -> bool {
    win32_ffi::reg_query_autostart(WIN_AUTOSTART_VALUE)
}

pub(crate) fn apply_autostart_registry(enabled: bool) -> Result<(), WinShellError> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| WinShellError::failed("autostart_failed", e.to_string()))?;
        let raw = exe.to_string_lossy();
        let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        let quoted = format!("\"{clean}\"");
        win32_ffi::reg_set_autostart(WIN_AUTOSTART_VALUE, Some(&quoted))
            .map_err(|e| WinShellError::failed("autostart_failed", e))
    } else {
        win32_ffi::reg_set_autostart(WIN_AUTOSTART_VALUE, None)
            .map_err(|e| WinShellError::failed("autostart_failed", e))
    }
}

fn check_single_component_reparse(path: &Path, msg: &'static str) -> Result<(), WinShellError> {
    let norm = anclav_win_host::strip_non_root_trailing_seps(path);
    let meta = std::fs::symlink_metadata(norm.as_ref())
        .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
    if meta.file_type().is_symlink() {
        return Err(WinShellError::failed("invalid_path", msg));
    }
    win32_fs::check_reparse_point_safe(norm.as_ref())
        .map_err(|e| WinShellError::failed("invalid_path", e))
}

/// Rejects symlinks and non-cloud NTFS reparse points (such as `mklink /J` directory
/// junctions) top-down from the shallowest ancestor under the drive root down to
/// `path`, while allowing `OneDrive` / Windows Cloud Files placeholders.
pub(crate) fn reject_windows_reparse(path: &Path) -> Result<(), WinShellError> {
    win32_fs::validate_win_path_lexical(path)
        .map_err(|e| WinShellError::failed("invalid_path", e))?;
    reject_reparse_ancestors_top_down(path)?;
    check_single_component_reparse(path, "symlinks are not allowed")
}

/// Validates a save-file target path that may not exist yet: checks all ancestors
/// top-down first, then validates the target if it already exists.
pub(crate) fn reject_windows_reparse_save(path: &Path) -> Result<(), WinShellError> {
    win32_fs::validate_win_path_lexical(path)
        .map_err(|e| WinShellError::failed("invalid_path", e))?;
    if path.parent().is_none() {
        return Err(WinShellError::failed("invalid_path", "missing parent folder"));
    }
    reject_reparse_ancestors_top_down(path)?;
    let norm = anclav_win_host::strip_non_root_trailing_seps(path);
    match std::fs::symlink_metadata(norm.as_ref()) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(WinShellError::failed("invalid_path", "symlinks are not allowed"));
            }
            win32_fs::check_reparse_point_safe(norm.as_ref())
                .map_err(|e| WinShellError::failed("invalid_path", e))
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(WinShellError::failed("invalid_path", err.to_string())),
    }
}

/// Walks existing components top-down from the drive root to `path` (stopping at the
/// first missing segment) so no intermediate symlink or NTFS junction is ever
/// traversed before being inspected.
pub(crate) fn reject_windows_reparse_existing_ancestor(path: &Path) -> Result<(), WinShellError> {
    win32_fs::validate_win_path_lexical(path)
        .map_err(|e| WinShellError::failed("invalid_path", e))?;
    let chain: Vec<&Path> = path
        .ancestors()
        .take_while(|a| a.parent().is_some() && !a.as_os_str().is_empty())
        .collect();
    let mut checked = 0usize;
    for comp in chain.into_iter().rev() {
        let norm = anclav_win_host::strip_non_root_trailing_seps(comp);
        match std::fs::symlink_metadata(norm.as_ref()) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(WinShellError::failed("invalid_path", "symlink ancestors are not allowed"));
                }
                win32_fs::check_reparse_point_safe(norm.as_ref())
                    .map_err(|e| WinShellError::failed("invalid_path", e))?;
                checked += 1;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(err) => return Err(WinShellError::failed("invalid_path", err.to_string())),
        }
    }
    if checked > 0 {
        return Ok(());
    }
    let root = path
        .ancestors()
        .find(|a| a.parent().is_none() && !a.as_os_str().is_empty())
        .ok_or_else(|| WinShellError::failed("invalid_path", "no existing ancestor directory"))?;
    std::fs::symlink_metadata(root)
        .map(|_| ())
        .map_err(|_| WinShellError::failed("invalid_path", "no existing ancestor directory"))
}

fn reject_reparse_ancestors_top_down(path: &Path) -> Result<(), WinShellError> {
    let ancestors: Vec<&Path> = path
        .ancestors()
        .skip(1)
        .take_while(|a| a.parent().is_some() && !a.as_os_str().is_empty())
        .collect();
    for ancestor in ancestors.into_iter().rev() {
        check_single_component_reparse(ancestor, "symlink ancestors are not allowed")?;
    }
    Ok(())
}

pub(crate) fn read_win_clipboard() -> Result<String, String> {
    win32_clipboard::read_utf8()
}

pub(crate) fn write_win_clipboard(text: &str) -> Result<(), String> {
    win32_clipboard::write_utf8(text)
}

/// Formats the validated Windows `wsl.exe` SSH command string for copying.
pub(crate) fn format_ssh_command(profile_id: &str) -> Result<String, WinShellError> {
    let _ = terminal_ssh_spec(profile_id)
        .map_err(|e| WinShellError::failed("invalid_profile_id", e))?;
    Ok(format!(
        "wsl.exe -d {ENGINE_DISTRO} -u {ENGINE_USER} -- {ENGINE_CLI_PATH} ssh -- {profile_id}"
    ))
}

/// Opens a profile's interactive SSH session in Windows Terminal (`wt.exe`),
/// falling back to `conhost.exe` when Windows Terminal is not installed.
pub(crate) fn launch_external_terminal(profile_id: &str) -> Result<(), WinShellError> {
    let spec = terminal_ssh_spec(profile_id)
        .map_err(|e| WinShellError::failed("invalid_profile_id", e))?;

    if let Some(wt_program) = windows_terminal_exe() {
        let mut wt = Command::new(&wt_program);
        wt.args(["new-tab", "--"])
            .arg(&spec.program)
            .args(&spec.args);
        apply_spec_env(&mut wt, &spec);
        if wt.spawn().is_ok() {
            return Ok(());
        }
    }

    let mut conhost = Command::new(system32_exe("conhost.exe"));
    conhost.arg(&spec.program).args(&spec.args);
    apply_spec_env(&mut conhost, &spec);
    conhost
        .spawn()
        .map_err(|e| WinShellError::failed("open_terminal_failed", e.to_string()))?;
    Ok(())
}

fn windows_terminal_exe() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let apps_dir = PathBuf::from(local).join(r"Microsoft\WindowsApps");
    if reject_windows_reparse(&apps_dir).is_err() {
        return None;
    }
    let candidate = apps_dir.join("wt.exe");
    (win32_fs::check_app_exec_link_safe(&candidate).is_ok() && candidate.is_file())
        .then_some(candidate)
}

fn apply_spec_env(cmd: &mut Command, spec: &anclav_win_host::WslCommandSpec) {
    for key in &spec.cleared_env {
        cmd.env_remove(key);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
}

/// Reveals a validated non-symlink Windows file or directory in File Explorer.
pub(crate) fn reveal_windows_path(win_path: &str) -> Result<(), WinShellError> {
    if win_path.contains('"') || win_path.chars().any(char::is_control) {
        return Err(WinShellError::failed("invalid_path", "disallowed path character"));
    }
    win32_fs::validate_win_path_lexical(Path::new(win_path))
        .map_err(|e| WinShellError::failed("invalid_path", e))?;
    let clean = win_path.strip_prefix(r"\\?\").unwrap_or(win_path);
    let path = Path::new(clean);
    reject_windows_reparse(path)?;
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| WinShellError::failed("invalid_path", e.to_string()))?;
    let mut cmd = Command::new(explorer_exe());
    if meta.is_dir() {
        cmd.arg(clean);
    } else {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(format!("/select,\"{clean}\""));
        }
        #[cfg(not(target_os = "windows"))]
        cmd.arg(format!("/select,{clean}"));
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map_err(|e| WinShellError::failed("reveal_failed", e.to_string()))?;
    Ok(())
}

const MAX_FORWARDED_ENV_BYTES: usize = 256;
const TELEMETRY_ENV_KEYS: [&str; 3] = ["DO_NOT_TRACK", "ANCLAV_NO_TELEMETRY", "ANCLAV_TELEMETRY_ENDPOINT"];

/// Appends validated telemetry env vars while skipping empty, oversized,
/// whitespace, or control-character values.
pub(crate) fn append_telemetry_env_with(
    env: &mut Vec<(&'static str, String)>,
    read_var: impl Fn(&str) -> Option<String>,
) {
    for key in TELEMETRY_ENV_KEYS {
        let Some(raw) = read_var(key) else { continue };
        let trimmed = raw.trim();
        let valid = !trimmed.is_empty()
            && trimmed.len() <= MAX_FORWARDED_ENV_BYTES
            && !trimmed.bytes().any(|b| b == 0 || b.is_ascii_control() || b.is_ascii_whitespace());
        if valid {
            env.push((key, trimmed.to_owned()));
        }
    }
}

/// Builds the validated `/usr/bin/env` host-path and telemetry variables for `anclav-daemon --stdio`.
pub(crate) fn build_daemon_wsl_env() -> Vec<(&'static str, String)> {
    let mut env = Vec::with_capacity(7);
    for (win_var, wsl_key) in [
        ("USERPROFILE", "ANCLAV_WIN_HOME_WSL"),
        ("APPDATA", "ANCLAV_WIN_APPDATA_WSL"),
        ("LOCALAPPDATA", "ANCLAV_WIN_LOCALAPPDATA_WSL"),
    ] {
        if let Some(val) = std::env::var_os(win_var)
            && let Ok(wsl) = windows_to_wsl(&val.to_string_lossy())
        {
            env.push((wsl_key, wsl));
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for candidate in [dir.join("server-parts"), dir.join("resources").join("server-parts")] {
            if reject_windows_reparse(&candidate).is_ok()
                && candidate.is_dir()
                && let Ok(wsl) = windows_to_wsl(&candidate.to_string_lossy())
            {
                env.push(("ANCLAV_WIN_SERVER_PARTS_WSL", wsl));
                break;
            }
        }
    }
    append_telemetry_env_with(&mut env, |k| std::env::var(k).ok());
    env
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "os_ops_tests.rs"]
mod tests;
