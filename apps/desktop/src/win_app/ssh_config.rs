//! Native Windows `OpenSSH` host configuration (`%LOCALAPPDATA%\anclav\ssh_config`,
//! owner-only materialized private keys under `%LOCALAPPDATA%\anclav\keys\<id>`,
//! and managed `Include` block in `%USERPROFILE%\.ssh\config`).

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use anclav_win_host::WinShellError;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::win_app::WinAppState;
use crate::win_app::mcp_clients::resolve_cli_exe;
use crate::win_app::os_ops::{reject_windows_reparse, reject_windows_reparse_existing_ancestor};
use crate::win_app::win32_fs::{OWNER_KEY_FILE_ACCESS, atomic_replace_with_retry, set_owner_only_file_dacl_handle};

const MARKER: &str = "# anclav: profiles as ssh hosts (Settings → Integrations)";
const PREVIOUS_MARKERS: &[&str] = &["# Anclav: profiles as ssh hosts (Settings → Integrations)", "# Anclav: profiles as ssh hosts (Settings → SSH for agent apps)"];
const LEGACY_PREFIXES: &[&str] = &["# Anclav: profiles as ssh hosts", "# Enclave: profiles as ssh hosts"];
const INCLUDE_SUFFIXES: &[&str] = &["/anclav/ssh_config", "/enclave/ssh_config"];
const ENTRIES_HEADER: &str = "# Written by anclav and rewritten when profiles change; edits here are lost.\n";
const CONFIG_DISPLAY_PATH: &str = r"%USERPROFILE%\.ssh\config";
const FALLBACK_INCLUDE_LINE: &str = r#"Include "%LOCALAPPDATA%/anclav/ssh_config""#;
const MAX_TOKEN_LEN: usize = 128;
const TEMP_ATTEMPTS: usize = 16;
static SSH_LOCK: Mutex<()> = Mutex::new(());
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn ssh_err(detail: impl ToString) -> WinShellError { WinShellError::failed("ssh_config_failed", detail.to_string()) }

#[derive(Debug, Clone)]
struct WinSshPaths { data_dir: PathBuf, user_config: PathBuf, entries_file: PathBuf, known_hosts_dir: PathBuf, keys_dir: PathBuf }
impl WinSshPaths {
    fn host() -> Result<Self, WinShellError> {
        let user = std::env::var_os("USERPROFILE").map(PathBuf::from).ok_or_else(|| ssh_err("USERPROFILE is unset"))?;
        let data = std::env::var_os("LOCALAPPDATA").map_or_else(|| user.join(r"AppData\Local"), PathBuf::from).join("anclav");
        Ok(Self { user_config: user.join(".ssh").join("config"), entries_file: data.join("ssh_config"), known_hosts_dir: data.join("known_hosts"), keys_dir: data.join("keys"), data_dir: data })
    }
}

#[derive(Debug, Clone)]
struct ProfileSshMeta { id: String, user: String, hostname: String, machine_id: Option<String>, private_key_pem: Option<Zeroizing<String>> }

/// Builds the Windows `AppSettingsView::ssh` JSON object matching the UI schema.
pub fn ssh_settings_patch(enabled: bool, no_autostart: bool) -> Value {
    let include_line = WinSshPaths::host().ok().and_then(|p| include_line_for(&p.entries_file).ok()).unwrap_or_else(|| FALLBACK_INCLUDE_LINE.to_owned());
    json!({ "writeConfig": enabled, "noAutostart": no_autostart, "configPath": CONFIG_DISPLAY_PATH, "includeLine": include_line, "temporaryPlace": Value::Null, "integrationsOff": false, "integrationsByHand": [] })
}

/// Returns `true` when `%USERPROFILE%\.ssh\config` contains our managed `Include` line.
pub(crate) fn is_windows_ssh_include_installed() -> bool { WinSshPaths::host().is_ok_and(|p| is_include_installed_in(&p)) }
/// Returns `true` when `%LOCALAPPDATA%\anclav\ssh_config` exists as a regular non-reparse file.
pub(crate) fn is_windows_ssh_entries_present() -> bool { WinSshPaths::host().is_ok_and(|p| reject_windows_reparse(&p.entries_file).is_ok() && p.entries_file.is_file()) }
fn is_include_installed_in(paths: &WinSshPaths) -> bool {
    let Ok(inc) = include_line_for(&paths.entries_file) else { return false };
    reject_reparse_chain(&paths.user_config).is_ok()
        && fs::read_to_string(&paths.user_config)
            .is_ok_and(|t| t.strip_prefix('\u{FEFF}').unwrap_or(&t).lines().any(|l| l.trim_end() == inc))
}

/// Best-effort wipe of all materialized private keys under `%LOCALAPPDATA%\anclav\keys\`.
pub(crate) fn purge_materialized_ssh_keys() {
    let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    if let Ok(paths) = WinSshPaths::host() { purge_keys_in(&paths.keys_dir); }
}

/// Resyncs Windows SSH config and materialized keys if SSH integration is enabled.
pub(crate) async fn sync_if_enabled(state: &WinAppState) {
    let (d_ep, s_ep) = (state.daemon_epoch.load(Ordering::Acquire), state.ssh_sync_epoch.load(Ordering::Acquire));
    let Ok(settings) = state.shell.daemon_call("app_settings".into(), json!({}), vec![]).await else { return };
    if settings.get("ssh").and_then(|s| s.get("writeConfig")).and_then(Value::as_bool) == Some(true) {
        let _ = sync_enabled_at_epochs(state, d_ep, s_ep).await;
    }
}

async fn sync_enabled_at_epochs(state: &WinAppState, daemon_epoch: u64, ssh_epoch: u64) -> Result<(), WinShellError> {
    if state.daemon_epoch.load(Ordering::Acquire) != daemon_epoch || state.ssh_sync_epoch.load(Ordering::Acquire) != ssh_epoch { return Ok(()); }
    let profiles = fetch_profiles(state).await?;
    let (d_arc, s_arc) = (Arc::clone(&state.daemon_epoch), Arc::clone(&state.ssh_sync_epoch));
    tokio::task::spawn_blocking(move || {
        let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        if d_arc.load(Ordering::Acquire) != daemon_epoch || s_arc.load(Ordering::Acquire) != ssh_epoch { return Ok(()); }
        apply_enabled(&WinSshPaths::host()?, &profiles, &resolve_cli_exe()?)
    }).await.map_err(ssh_err)?
}

/// Syncs `%LOCALAPPDATA%\anclav\ssh_config`, keys, and `%USERPROFILE%\.ssh\config`.
pub async fn sync_windows_ssh_config(state: &WinAppState, enabled: bool) -> Result<(), WinShellError> {
    if enabled {
        return sync_enabled_at_epochs(state, state.daemon_epoch.load(Ordering::Acquire), state.ssh_sync_epoch.load(Ordering::Acquire)).await;
    }
    state.bump_ssh_sync_epoch();
    let s_arc = Arc::clone(&state.ssh_sync_epoch);
    tokio::task::spawn_blocking(move || {
        let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        s_arc.fetch_add(1, Ordering::AcqRel);
        apply_disabled(&WinSshPaths::host()?)
    }).await.map_err(ssh_err)?
}

/// Persists `ssh_config` in daemon settings and syncs the Windows host SSH config.
pub async fn set_ssh_config(state: &WinAppState, enabled: bool) -> Result<Value, WinShellError> {
    if !enabled { state.bump_ssh_sync_epoch(); }
    let mut settings = state.shell.daemon_call("set_ssh_config".into(), json!({ "on": enabled }), vec![]).await?;
    sync_windows_ssh_config(state, enabled).await?;
    let no_autostart = settings.get("ssh").and_then(|s| s.get("noAutostart")).and_then(Value::as_bool).unwrap_or(false);
    if let Some(obj) = settings.as_object_mut() { obj.insert("ssh".into(), ssh_settings_patch(enabled, no_autostart)); }
    Ok(settings)
}

async fn fetch_profiles(state: &WinAppState) -> Result<Vec<ProfileSshMeta>, WinShellError> {
    let raw = state.shell.internal_daemon_call("__win_ssh_sync_bundle".into(), json!({})).await?;
    let Some(items) = raw.as_array().or_else(|| raw.get("profiles").and_then(Value::as_array)) else { return Ok(Vec::new()); };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_str).filter(|s| is_valid_id(s, false)) else { continue };
        let user = item.get("user").and_then(Value::as_str).and_then(sanitize_token).unwrap_or("dev").to_owned();
        let hostname = item.get("hostname").or_else(|| item.get("hostName")).and_then(Value::as_str).and_then(sanitize_token).map_or_else(|| format!("anclav-{id}"), str::to_owned);
        let machine_id = item.get("machineId").or_else(|| item.get("machine_id")).and_then(Value::as_str).filter(|m| is_valid_id(m, true)).map(str::to_owned);
        let private_key_pem = item.get("privateKeyPem").or_else(|| item.get("private_key_pem")).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(|s| Zeroizing::new(s.to_owned()));
        out.push(ProfileSshMeta { id: id.to_owned(), user, hostname, machine_id, private_key_pem });
    }
    Ok(out)
}
fn ensure_safe_dir(dir: &Path) -> Result<(), WinShellError> {
    reject_windows_reparse_existing_ancestor(dir)?; fs::create_dir_all(dir).map_err(ssh_err)?; reject_windows_reparse(dir)
}
fn wipe_and_remove_key(path: &Path) {
    if reject_windows_reparse(path).is_err() { return; }
    if let Ok(meta) = fs::symlink_metadata(path) && meta.file_type().is_file() {
        let len = usize::try_from(meta.len()).unwrap_or(65_536).min(1_048_576);
        if len > 0 && let Ok(mut f) = OpenOptions::new().write(true).open(path) { let _ = f.write_all(&vec![0u8; len]).and_then(|()| f.sync_all()); }
        let _ = fs::remove_file(path);
    }
}
fn cleanup_tmp(path: &Path, owner_only: bool) { if owner_only { wipe_and_remove_key(path); } else { let _ = fs::remove_file(path); } }
fn materialize_keys(paths: &WinSshPaths, profiles: &[ProfileSshMeta]) -> Result<(), WinShellError> {
    ensure_safe_dir(&paths.keys_dir)?;
    let mut keep_ids = HashSet::with_capacity(profiles.len());
    for p in profiles {
        if is_valid_id(&p.id, false) && let Some(pem) = p.private_key_pem.as_deref() {
            keep_ids.insert(p.id.as_str());
            atomic_write_bytes_inner(&paths.keys_dir.join(&p.id), pem.as_bytes(), true)?;
        }
    }
    if let Ok(entries) = fs::read_dir(&paths.keys_dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|ft| ft.is_file() && !ft.is_symlink()) && !e.file_name().to_str().is_some_and(|n| keep_ids.contains(n)) { wipe_and_remove_key(&e.path()); }
        }
    }
    Ok(())
}
fn purge_keys_in(keys_dir: &Path) {
    if reject_windows_reparse(keys_dir).is_err() { return; }
    let Ok(entries) = fs::read_dir(keys_dir) else { return };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|ft| ft.is_file() && !ft.is_symlink()) { wipe_and_remove_key(&entry.path()); }
    }
}
fn apply_enabled(paths: &WinSshPaths, profiles: &[ProfileSshMeta], cli_exe: &str) -> Result<(), WinShellError> {
    reject_windows_reparse_existing_ancestor(&paths.data_dir)?;
    if !matches!(paths.data_dir.join("vault.locked").symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound) { return Ok(()); }
    ensure_safe_dir(&paths.known_hosts_dir)?;
    materialize_keys(paths, profiles)?;
    let content = render_entries(profiles, cli_exe, paths)?;
    reject_reparse_chain(&paths.entries_file)?;
    atomic_write_bytes_inner(&paths.entries_file, content.as_bytes(), true)?;
    let inc = include_line_for(&paths.entries_file)?;
    reject_reparse_chain(&paths.user_config)?;
    let existing = read_or_empty(&paths.user_config)?;
    let updated = insert_include(&existing, &inc);
    atomic_write_bytes_inner(&paths.user_config, updated.as_bytes(), true)?;
    Ok(())
}

fn apply_disabled(paths: &WinSshPaths) -> Result<(), WinShellError> {
    let inc = include_line_for(&paths.entries_file)?;
    reject_reparse_chain(&paths.user_config)?;
    if paths.user_config.symlink_metadata().is_ok() {
        let existing = read_or_empty(&paths.user_config)?;
        let updated = remove_include(&existing, &inc);
        if updated != existing { atomic_write_bytes_inner(&paths.user_config, updated.as_bytes(), true)?; }
    }
    reject_reparse_chain(&paths.entries_file)?;
    if paths.entries_file.symlink_metadata().is_ok() && let Err(err) = fs::remove_file(&paths.entries_file) && err.kind() != ErrorKind::NotFound {
        return Err(ssh_err(err));
    }
    purge_keys_in(&paths.keys_dir);
    Ok(())
}
fn is_valid_id(id: &str, allow_leading_dash: bool) -> bool {
    !id.is_empty() && id.len() <= MAX_TOKEN_LEN && (allow_leading_dash || !id.starts_with('-'))
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn sanitize_token(raw: &str) -> Option<&str> {
    let s = raw.trim();
    (!s.is_empty() && s.len() <= MAX_TOKEN_LEN && !s.starts_with('-')
        && !s.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\'' | '%' | '#')))
        .then_some(s)
}

/// Formats a Windows path for `OpenSSH` file directives (`Include`, `IdentityFile`, `UserKnownHostsFile`).
fn format_openssh_path(path: &Path) -> Result<String, WinShellError> {
    let raw = path.to_str().ok_or_else(|| ssh_err("non-UTF-8 SSH path"))?;
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    if clean.is_empty() || clean.contains('"') || clean.chars().any(char::is_control) { return Err(ssh_err("SSH path contains quotes or control chars")); }
    Ok(format!("\"{}\"", clean.replace('\\', "/").replace('%', "%%")))
}

/// Formats `anclav.exe` for Windows `OpenSSH` `ProxyCommand` using backslashes and quotes.
fn format_proxy_exe_path(cli_exe: &str) -> Result<String, WinShellError> {
    let clean = cli_exe.strip_prefix(r"\\?\").unwrap_or(cli_exe);
    if clean.is_empty() || clean.contains('"') || clean.chars().any(char::is_control) { return Err(ssh_err("ProxyCommand executable path contains quotes or control chars")); }
    Ok(format!("\"{}\"", clean.replace('/', "\\").replace('%', "%%")))
}
fn include_line_for(entries_path: &Path) -> Result<String, WinShellError> { Ok(format!("Include {}", format_openssh_path(entries_path)?)) }
fn render_entries(profiles: &[ProfileSshMeta], cli_exe: &str, paths: &WinSshPaths) -> Result<String, WinShellError> {
    let quoted_cli = format_proxy_exe_path(cli_exe)?;
    let mut out = ENTRIES_HEADER.to_owned();
    for p in profiles {
        if !is_valid_id(&p.id, false) { continue; }
        let user = sanitize_token(&p.user).unwrap_or("dev");
        let default_host = format!("anclav-{}", p.id);
        let host = sanitize_token(&p.hostname).unwrap_or(&default_host);
        let known_hosts = format_openssh_path(&paths.known_hosts_dir.join(&p.id))?;
        let _ = writeln!(out, "\nHost anclav-{}\n  HostName {host}\n  User {user}", p.id);
        let key_path = paths.keys_dir.join(&p.id);
        if reject_windows_reparse(&key_path).is_ok() && key_path.is_file() {
            let _ = writeln!(out, "  IdentityFile {}\n  IdentitiesOnly yes", format_openssh_path(&key_path)?);
        }
        out.push_str("  ForwardAgent no\n  ForwardX11 no\n  StrictHostKeyChecking accept-new\n  LogLevel ERROR\n  SendEnv -*\n  IgnoreUnknown ObscureKeystrokeTiming\n  ObscureKeystrokeTiming no\n");
        let _ = writeln!(out, "  UserKnownHostsFile {known_hosts}");
        if let Some(mid) = p.machine_id.as_deref().filter(|m| is_valid_id(m, true)) { let _ = writeln!(out, "  HostKeyAlias machine-{mid}"); }
        let _ = writeln!(out, "  ServerAliveInterval 30\n  ProxyCommand {quoted_cli} proxy --profile {}", p.id);
    }
    Ok(out)
}

fn insert_include(config: &str, include_line: &str) -> String {
    let body = config.strip_prefix('\u{FEFF}').unwrap_or(config);
    let upgraded = PREVIOUS_MARKERS.iter().fold(body.to_owned(), |acc, p| acc.replace(p, MARKER));
    let cleaned = strip_matching(&upgraded, |l| is_legacy_marker(l) || (is_anclav_include(l) && l.trim_end() != include_line));
    if cleaned.lines().any(|l| l.trim_end() == include_line) { return cleaned; }
    if cleaned.is_empty() { format!("{MARKER}\n{include_line}\n") } else { format!("{MARKER}\n{include_line}\n\n{cleaned}") }
}
fn remove_include(config: &str, include_line: &str) -> String {
    let body = config.strip_prefix('\u{FEFF}').unwrap_or(config);
    strip_matching(body, |l| { let t = l.trim_end(); t == MARKER || PREVIOUS_MARKERS.contains(&t) || t == include_line || is_legacy_marker(l) || is_anclav_include(l) })
}
fn is_legacy_marker(line: &str) -> bool { LEGACY_PREFIXES.iter().any(|p| line.trim_end().starts_with(p)) }
fn is_anclav_include(line: &str) -> bool {
    let trimmed = line.trim();
    let Some(rest) = trimmed.get(..7).filter(|kw| kw.eq_ignore_ascii_case("include")).and_then(|_| trimmed.get(7..)).filter(|r| r.starts_with([' ', '\t'])) else { return false; };
    let lower = rest.trim().trim_matches('"').trim_matches('\'').replace('\\', "/").to_ascii_lowercase();
    INCLUDE_SUFFIXES.iter().any(|s| lower.ends_with(s))
}
fn strip_matching(config: &str, mut matches: impl FnMut(&str) -> bool) -> String {
    let (mut kept, mut removed) = (Vec::new(), false);
    for line in config.split_inclusive('\n') {
        if matches(line) { removed = true; }
        else if removed && matches!(line, "\n" | "\r\n") { removed = false; }
        else { removed = false; kept.push(line); }
    }
    kept.concat()
}
fn read_or_empty(path: &Path) -> Result<String, WinShellError> {
    match fs::read_to_string(path) { Ok(t) => Ok(t), Err(e) if e.kind() == ErrorKind::NotFound => Ok(String::new()), Err(e) => Err(ssh_err(e)) }
}

pub(crate) fn reject_reparse_chain(target: &Path) -> Result<(), WinShellError> {
    reject_windows_reparse_existing_ancestor(target)?;
    match fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_file() => Ok(()),
        Ok(_) => Err(WinShellError::failed("invalid_path", "target path is not a regular file")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(WinShellError::failed("invalid_path", e.to_string())),
    }
}
pub(crate) fn atomic_write_bytes(target: &Path, bytes: &[u8]) -> Result<(), WinShellError> { atomic_write_bytes_inner(target, bytes, false) }
fn atomic_write_bytes_inner(target: &Path, bytes: &[u8], owner_only_dacl: bool) -> Result<(), WinShellError> {
    reject_reparse_chain(target)?;
    let parent = target.parent().ok_or_else(|| WinShellError::failed("invalid_path", "missing parent"))?;
    fs::create_dir_all(parent).map_err(ssh_err)?;
    reject_windows_reparse(parent)?;
    let (stem, pid) = (target.file_name().and_then(|n| n.to_str()).unwrap_or("tmp"), std::process::id());
    let (tmp, mut file) = (0..TEMP_ATTEMPTS).find_map(|_| {
        let cand = parent.join(format!(".{stem}.{pid}.{}.tmp", TEMP_SEQ.fetch_add(1, Ordering::Relaxed)));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        if owner_only_dacl { opts.access_mode(OWNER_KEY_FILE_ACCESS).share_mode(0); }
        match opts.open(&cand) { Ok(f) => Some(Ok((cand, f))), Err(e) if e.kind() == ErrorKind::AlreadyExists => None, Err(e) => Some(Err(ssh_err(e))) }
    }).unwrap_or_else(|| Err(ssh_err("unable to allocate temp file")))?;
    if owner_only_dacl && let Err(err) = set_owner_only_file_dacl_handle(&file).map_err(ssh_err) { drop(file); let _ = fs::remove_file(&tmp); return Err(err); }
    let write_res = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(err) = write_res { cleanup_tmp(&tmp, owner_only_dacl); return Err(ssh_err(err)); }
    atomic_replace_with_retry(&tmp, target).map_err(|e| { cleanup_tmp(&tmp, owner_only_dacl); ssh_err(e) })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn test_paths(root: &Path) -> WinSshPaths {
        let data = root.join("local").join("anclav");
        WinSshPaths { user_config: root.join("home").join(".ssh").join("config"), entries_file: data.join("ssh_config"), known_hosts_dir: data.join("known_hosts"), keys_dir: data.join("keys"), data_dir: data }
    }

    #[test]
    fn include_and_path_quoting_escape_percent_and_reject_quotes() {
        let inc = r#"Include "C:/Users/dev user/AppData/Local/anclav/ssh_config""#;
        let existing = "Host github.com\n  User git\n  IdentityFile ~/.ssh/id_gh\n";
        let added = insert_include(existing, inc);
        assert!(added.starts_with(MARKER) && added.contains(inc) && added.ends_with(existing));
        assert_eq!(insert_include(&added, inc), added);
        assert_eq!(remove_include(&added, inc), existing);
        assert_eq!(format_openssh_path(Path::new(r"\\?\C:\Users\dev%100\anclav\ssh_config")).expect("pct"), r#""C:/Users/dev%%100/anclav/ssh_config""#);
        assert_eq!(format_proxy_exe_path(r"\\?\C:\Program Files\anclav\anclav.exe").expect("proxy"), r#""C:\Program Files\anclav\anclav.exe""#);
        assert!(format_proxy_exe_path("C:\\bad\"quote\\anclav.exe").is_err() && format_openssh_path(Path::new("C:\\bad\nline\\ssh_config")).is_err());
    }

    #[test]
    fn apply_enabled_materializes_keys_prunes_stale_uses_backslash_proxy_and_purges_on_disable() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = test_paths(dir.path());
        fs::create_dir_all(&paths.keys_dir).expect("mkdir keys");
        fs::write(paths.keys_dir.join("deleted-profile"), b"stale").expect("seed stale");
        let profiles = vec![
            ProfileSshMeta { id: "work-1".into(), user: "dev".into(), hostname: "workbox".into(), machine_id: Some("abc123def456".into()), private_key_pem: Some(Zeroizing::new("-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----\n".into())) },
            ProfileSshMeta { id: "nokey-2".into(), user: "dev".into(), hostname: "nokeybox".into(), machine_id: None, private_key_pem: None },
        ];
        let cli = r"C:\Program Files\anclav\anclav.exe";
        apply_enabled(&paths, &profiles, cli).expect("apply enabled");
        assert!(paths.known_hosts_dir.is_dir() && is_include_installed_in(&paths) && paths.keys_dir.join("work-1").is_file() && !paths.keys_dir.join("deleted-profile").exists());
        let rendered = fs::read_to_string(&paths.entries_file).expect("read entries");
        assert!(rendered.contains("Host anclav-work-1\n") && rendered.contains("  IdentityFile \"") && rendered.contains("  IdentitiesOnly yes\n"));
        assert!(rendered.contains(r#"  ProxyCommand "C:\Program Files\anclav\anclav.exe" proxy --profile work-1"#));
        assert!(rendered.contains(r#"  ProxyCommand "C:\Program Files\anclav\anclav.exe" proxy --profile nokey-2"#));
        let nokey_sec = rendered.split("Host anclav-nokey-2").nth(1).expect("nokey section");
        assert!(!nokey_sec.contains("IdentityFile") && !nokey_sec.contains("IdentitiesOnly") && !rendered.contains("ControlMaster") && !rendered.contains("ssh-proxy"));
        purge_keys_in(&paths.keys_dir);
        assert!(!paths.keys_dir.join("work-1").exists());
        apply_enabled(&paths, &profiles, cli).expect("re-enable");
        apply_disabled(&paths).expect("apply disabled");
        assert!(!paths.entries_file.exists() && !paths.keys_dir.join("work-1").exists() && !is_include_installed_in(&paths));
    }

    #[test]
    fn apply_enabled_refuses_writes_when_vault_locked_sentinel_exists() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = test_paths(dir.path());
        fs::create_dir_all(&paths.data_dir).expect("mkdir data");
        fs::write(paths.data_dir.join("vault.locked"), b"locked\n").expect("write sentinel");
        let profiles = vec![ProfileSshMeta { id: "work-1".into(), user: "dev".into(), hostname: "workbox".into(), machine_id: None, private_key_pem: Some(Zeroizing::new("-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk\n-----END OPENSSH PRIVATE KEY-----\n".into())) }];
        apply_enabled(&paths, &profiles, r"C:\Program Files\anclav\anclav.exe").expect("locked noop");
        assert!(!paths.keys_dir.exists() && !paths.entries_file.exists() && !paths.user_config.exists() && !is_include_installed_in(&paths));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn apply_enabled_rejects_ntfs_junction_in_data_dir() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = test_paths(dir.path());
        let outside = dir.path().join("outside");
        fs::create_dir_all(&outside).expect("mkdir outside");
        fs::create_dir_all(paths.entries_file.parent().expect("p").parent().expect("pp")).expect("mkdir local");
        let status = std::process::Command::new(crate::win_app::os_ops::system32_exe("cmd.exe"))
            .args(["/C", "mklink", "/J"]).arg(paths.entries_file.parent().expect("dir")).arg(&outside).status().expect("mklink");
        assert!(status.success() && apply_enabled(&paths, &[], r"C:\anclav\anclav.exe").is_err());
    }
    #[test]
    fn utf8_bom_ssh_config_roundtrip_strips_bom_and_preserves_user_hosts() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = test_paths(dir.path());
        let (inc, user_cfg) = (include_line_for(&paths.entries_file).expect("inc"), "Host github.com\n  User git\n");
        let added = insert_include(&format!("\u{FEFF}{user_cfg}"), &inc);
        assert!(!added.contains('\u{FEFF}') && added.starts_with(MARKER) && added.ends_with(user_cfg));
        fs::create_dir_all(paths.user_config.parent().expect("ssh")).expect("mkdir");
        fs::write(&paths.user_config, format!("\u{FEFF}{user_cfg}")).expect("write bom");
        apply_enabled(&paths, &[], r"C:\anclav\anclav.exe").expect("enable");
        let on_disk = fs::read_to_string(&paths.user_config).expect("read");
        assert!(!on_disk.contains('\u{FEFF}') && on_disk.ends_with(user_cfg) && is_include_installed_in(&paths));
        fs::write(&paths.user_config, format!("\u{FEFF}{inc}\n{user_cfg}")).expect("bom on include");
        assert!(is_include_installed_in(&paths));
        fs::write(&paths.user_config, format!("\u{FEFF}{on_disk}")).expect("re-add bom");
        assert!(is_include_installed_in(&paths) && remove_include(&format!("\u{FEFF}{on_disk}"), &inc) == user_cfg);
        apply_disabled(&paths).expect("disable");
        assert_eq!(fs::read_to_string(&paths.user_config).expect("read"), user_cfg);
    }
}
