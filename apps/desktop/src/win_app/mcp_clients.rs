//! Native Windows one-click host MCP client installer for allowlisted local AI
//! clients (Claude Desktop, Cursor, Claude Code, Windsurf, `OpenCode`).
//!
//! Security boundary: fixed compile-time allowlist under `%USERPROFILE%` / `%APPDATA%`,
//! 32 MiB read cap, NTFS symlink/junction rejection, never clobbers corrupt JSON,
//! and writes via unique sibling temp file + atomic rename.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anclav_win_host::WinShellError;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::win_app::os_ops::{reject_windows_reparse, reject_windows_reparse_existing_ancestor};

const SERVER_KEY: &str = "anclav";
const MAX_CONFIG_BYTES: u64 = 32 * 1024 * 1024;
const TEMP_ATTEMPTS: usize = 16;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BaseDir { UserProfile, AppData }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntrySchema { Standard, ClaudeCode, OpenCode }

#[derive(Debug, Clone, Copy)]
struct WinMcpClientSpec {
    id: &'static str,
    title: &'static str,
    base: BaseDir,
    rel_config: &'static str,
    display_path: &'static str,
    container_key: &'static str,
    schema: EntrySchema,
    detect_profile: Option<&'static str>,
    detect_appdata: Option<&'static str>,
    detect_local: Option<&'static str>,
    detect_bins: &'static [&'static str],
}

const CLIENTS: &[WinMcpClientSpec] = &[
    WinMcpClientSpec {
        id: "claude_desktop", title: "Claude Desktop", base: BaseDir::AppData,
        rel_config: r"Claude\claude_desktop_config.json",
        display_path: r"%APPDATA%\Claude\claude_desktop_config.json",
        container_key: "mcpServers", schema: EntrySchema::Standard,
        detect_profile: None, detect_appdata: Some("Claude"),
        detect_local: Some("AnthropicClaude"), detect_bins: &[],
    },
    WinMcpClientSpec {
        id: "cursor", title: "Cursor", base: BaseDir::UserProfile,
        rel_config: r".cursor\mcp.json", display_path: r"%USERPROFILE%\.cursor\mcp.json",
        container_key: "mcpServers", schema: EntrySchema::Standard,
        detect_profile: Some(".cursor"), detect_appdata: None,
        detect_local: Some(r"Programs\cursor"), detect_bins: &[],
    },
    WinMcpClientSpec {
        id: "claude_code", title: "Claude Code", base: BaseDir::UserProfile,
        rel_config: ".claude.json", display_path: r"%USERPROFILE%\.claude.json",
        container_key: "mcpServers", schema: EntrySchema::ClaudeCode,
        detect_profile: Some(".claude"), detect_appdata: None,
        detect_local: None, detect_bins: &["claude.exe", "claude.cmd"],
    },
    WinMcpClientSpec {
        id: "windsurf", title: "Windsurf", base: BaseDir::UserProfile,
        rel_config: r".codeium\windsurf\mcp_config.json",
        display_path: r"%USERPROFILE%\.codeium\windsurf\mcp_config.json",
        container_key: "mcpServers", schema: EntrySchema::Standard,
        detect_profile: Some(r".codeium\windsurf"), detect_appdata: None,
        detect_local: Some(r"Programs\windsurf"), detect_bins: &[],
    },
    WinMcpClientSpec {
        id: "opencode", title: "OpenCode", base: BaseDir::UserProfile,
        rel_config: r".config\opencode\opencode.json",
        display_path: r"%USERPROFILE%\.config\opencode\opencode.json",
        container_key: "mcp", schema: EntrySchema::OpenCode,
        detect_profile: Some(r".config\opencode"), detect_appdata: None,
        detect_local: None, detect_bins: &["opencode.exe", "opencode.cmd"],
    },
];

/// Status of one allowlisted Windows MCP client matching the desktop UI schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpClientView {
    pub id: &'static str,
    pub title: &'static str,
    pub detected: bool,
    pub installed: bool,
    pub config_path: String,
}

#[derive(Debug, Clone)]
struct WinClientRoots {
    user_profile: PathBuf,
    app_data: PathBuf,
    local_app_data: PathBuf,
    path_dirs: Vec<PathBuf>,
}

impl WinClientRoots {
    fn host() -> Result<Self, WinShellError> {
        let user_profile = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .ok_or_else(|| WinShellError::failed("mcp_roots_missing", "USERPROFILE is unset"))?;
        let app_data = std::env::var_os("APPDATA")
            .map_or_else(|| user_profile.join(r"AppData\Roaming"), PathBuf::from);
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map_or_else(|| user_profile.join(r"AppData\Local"), PathBuf::from);
        let path_dirs = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        Ok(Self { user_profile, app_data, local_app_data, path_dirs })
    }

    fn config_path(&self, spec: &WinMcpClientSpec) -> PathBuf {
        match spec.base {
            BaseDir::UserProfile => self.user_profile.join(spec.rel_config),
            BaseDir::AppData => self.app_data.join(spec.rel_config),
        }
    }
}

fn resolve_cli_exe_in(dir: &Path) -> Option<String> {
    for candidate in [dir.join("anclav.exe"), dir.join("resources").join("anclav.exe")] {
        if reject_windows_reparse(&candidate).is_ok() && candidate.is_file() {
            let raw = candidate.to_string_lossy();
            return Some(raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned());
        }
    }
    None
}

/// Resolves the installed Windows `anclav.exe` CLI shim beside `anclav-desktop.exe`.
pub(crate) fn resolve_cli_exe() -> Result<String, WinShellError> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(resolve_cli_exe_in))
        .ok_or_else(|| WinShellError::failed("cli_missing", "anclav.exe was not found next to anclav-desktop.exe"))
}

pub(crate) fn list_clients() -> Result<Vec<McpClientView>, WinShellError> { Ok(list_in(&WinClientRoots::host()?)) }
pub(crate) fn install_client(client_id: &str) -> Result<Vec<McpClientView>, WinShellError> { install_in(&WinClientRoots::host()?, client_id, &resolve_cli_exe()?) }
pub(crate) fn uninstall_client(client_id: &str) -> Result<Vec<McpClientView>, WinShellError> { uninstall_in(&WinClientRoots::host()?, client_id) }

fn find_client(client_id: &str) -> Result<&'static WinMcpClientSpec, WinShellError> {
    CLIENTS
        .iter()
        .find(|s| s.id == client_id)
        .ok_or_else(|| WinShellError::failed("mcp_unknown_client", format!("unknown MCP client: {client_id}")))
}

fn server_entry(schema: EntrySchema, cli_path: &str) -> Value {
    match schema {
        EntrySchema::Standard => json!({ "command": cli_path, "args": ["mcp"] }),
        EntrySchema::ClaudeCode => json!({ "type": "stdio", "command": cli_path, "args": ["mcp"] }),
        EntrySchema::OpenCode => json!({ "type": "local", "command": [cli_path, "mcp"], "enabled": true }),
    }
}

fn reject_reparse_chain(target: &Path) -> Result<(), WinShellError> {
    reject_windows_reparse_existing_ancestor(target)?;
    match fs::symlink_metadata(target) {
        Ok(meta) if meta.file_type().is_file() => Ok(()),
        Ok(_) => Err(WinShellError::failed("invalid_path", "MCP config path is not a regular file")),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(WinShellError::failed("invalid_path", err.to_string())),
    }
}

fn read_json_object(target: &Path) -> Result<Map<String, Value>, WinShellError> {
    reject_reparse_chain(target)?;
    let file = match File::open(target) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(WinShellError::failed("mcp_read_failed", e.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| WinShellError::failed("mcp_read_failed", e.to_string()))?;
    if bytes.len() > usize::try_from(MAX_CONFIG_BYTES).unwrap_or(usize::MAX) {
        return Err(WinShellError::failed("mcp_config_too_large", "config file exceeds 32 MiB limit"));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| WinShellError::failed("mcp_config_invalid", "config file is not valid UTF-8"))?;
    let body = text.strip_prefix('\u{FEFF}').unwrap_or(&text);
    if body.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(WinShellError::failed("mcp_config_invalid", "expected top-level JSON object")),
        Err(e) => Err(WinShellError::failed("mcp_config_invalid", format!("invalid JSON: {e}"))),
    }
}

fn atomic_write_json(target: &Path, root: &Map<String, Value>) -> Result<(), WinShellError> {
    reject_reparse_chain(target)?;
    let parent = target.parent().ok_or_else(|| WinShellError::failed("invalid_path", "missing config parent"))?;
    fs::create_dir_all(parent).map_err(|e| WinShellError::failed("mcp_write_failed", e.to_string()))?;
    reject_windows_reparse(parent)?;
    let payload = serde_json::to_string_pretty(&Value::Object(root.clone()))
        .map_err(|e| WinShellError::failed("mcp_write_failed", e.to_string()))?
        + "\n";
    let stem = target.file_name().and_then(|n| n.to_str()).unwrap_or("mcp");
    let pid = std::process::id();
    let (tmp, mut file) = (|| -> Result<(PathBuf, File), WinShellError> {
        for _ in 0..TEMP_ATTEMPTS {
            let candidate = parent.join(format!(".{stem}.{pid}.{}.tmp", TEMP_SEQ.fetch_add(1, Ordering::Relaxed)));
            match OpenOptions::new().write(true).create_new(true).open(&candidate) {
                Ok(f) => return Ok((candidate, f)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(WinShellError::failed("mcp_write_failed", e.to_string())),
            }
        }
        Err(WinShellError::failed("mcp_write_failed", "unable to allocate temp file"))
    })()?;
    let res = file.write_all(payload.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    res.and_then(|()| crate::win_app::win32_fs::atomic_replace_with_retry(&tmp, target))
        .map_err(|e| {
            let _ = fs::remove_file(&tmp);
            WinShellError::failed("mcp_write_failed", e.to_string())
        })
}

fn is_installed_in(roots: &WinClientRoots, spec: &WinMcpClientSpec) -> bool {
    let Ok(root) = read_json_object(&roots.config_path(spec)) else { return false };
    let Some(entry) = root.get(spec.container_key).and_then(Value::as_object).and_then(|m| m.get(SERVER_KEY)) else {
        return false;
    };
    entry.is_object()
        && (spec.schema != EntrySchema::OpenCode || entry.get("enabled").and_then(Value::as_bool) != Some(false))
}

fn safe_is_file(p: &Path) -> bool { reject_windows_reparse(p).is_ok() && p.is_file() }
fn safe_is_dir(p: &Path) -> bool { reject_windows_reparse(p).is_ok() && p.is_dir() }

fn is_detected_in(roots: &WinClientRoots, spec: &WinMcpClientSpec) -> bool {
    safe_is_file(&roots.config_path(spec))
        || spec.detect_profile.is_some_and(|d| safe_is_dir(&roots.user_profile.join(d)))
        || spec.detect_appdata.is_some_and(|d| safe_is_dir(&roots.app_data.join(d)))
        || spec.detect_local.is_some_and(|d| safe_is_dir(&roots.local_app_data.join(d)))
        || spec.detect_bins.iter().any(|b| roots.path_dirs.iter().any(|dir| safe_is_file(&dir.join(b))))
}

fn list_in(roots: &WinClientRoots) -> Vec<McpClientView> {
    CLIENTS.iter().map(|spec| {
        let installed = is_installed_in(roots, spec);
        McpClientView {
            id: spec.id, title: spec.title, detected: installed || is_detected_in(roots, spec),
            installed, config_path: spec.display_path.to_owned(),
        }
    }).collect()
}

fn install_in(roots: &WinClientRoots, client_id: &str, cli_path: &str) -> Result<Vec<McpClientView>, WinShellError> {
    let spec = find_client(client_id)?;
    let target = roots.config_path(spec);
    let mut root = read_json_object(&target)?;
    let section = root
        .entry(spec.container_key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| WinShellError::failed("mcp_config_invalid", format!("'{}' must be a JSON object", spec.container_key)))?;
    let entry = server_entry(spec.schema, cli_path);
    if section.get(SERVER_KEY) != Some(&entry) {
        section.insert(SERVER_KEY.to_owned(), entry);
        atomic_write_json(&target, &root)?;
    }
    Ok(list_in(roots))
}

fn uninstall_in(roots: &WinClientRoots, client_id: &str) -> Result<Vec<McpClientView>, WinShellError> {
    let spec = find_client(client_id)?;
    let target = roots.config_path(spec);
    let mut root = read_json_object(&target)?;
    let removed = match root.get_mut(spec.container_key) {
        Some(Value::Object(section)) => section.remove(SERVER_KEY).is_some(),
        Some(_) => return Err(WinShellError::failed("mcp_config_invalid", format!("'{}' must be a JSON object", spec.container_key))),
        None => false,
    };
    if removed {
        atomic_write_json(&target, &root)?;
    }
    Ok(list_in(roots))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn test_roots(base: &Path) -> WinClientRoots {
        let (u, a, l, b) = (base.join("u"), base.join("a"), base.join("l"), base.join("b"));
        for d in [&u, &a, &l, &b] { fs::create_dir_all(d).expect("mkdir"); }
        WinClientRoots { user_profile: u, app_data: a, local_app_data: l, path_dirs: vec![b] }
    }

    #[test]
    fn install_uninstall_preserve_siblings_match_schemas_and_reject_corrupt_or_junction() {
        let dir = tempfile::tempdir().expect("tempdir");
        let roots = test_roots(dir.path());
        fs::create_dir_all(roots.local_app_data.join("AnthropicClaude")).expect("mkdir");
        fs::write(roots.path_dirs[0].join("claude.exe"), b"").expect("write");
        let cursor_cfg = roots.user_profile.join(r".cursor\mcp.json");
        fs::create_dir_all(cursor_cfg.parent().expect("parent")).expect("mkdir");
        fs::write(&cursor_cfg, r#"{"mcpServers":{"other":{"command":"x.exe"}}}"#).expect("seed");

        let cli = r"C:\anclav\anclav.exe";
        let views = install_in(&roots, "cursor", cli).expect("install cursor");
        assert!(views.iter().any(|v| v.id == "claude_desktop" && v.detected && !v.installed));
        assert!(views.iter().any(|v| v.id == "claude_code" && v.detected && !v.installed));
        assert!(views.iter().any(|v| v.id == "cursor" && v.installed));
        let cur: Value = serde_json::from_str(&fs::read_to_string(&cursor_cfg).expect("r")).expect("j");
        assert_eq!(cur["mcpServers"]["other"]["command"], "x.exe");
        assert_eq!(cur["mcpServers"]["anclav"], json!({ "command": cli, "args": ["mcp"] }));

        install_in(&roots, "opencode", cli).expect("opencode");
        let oc: Value = serde_json::from_str(&fs::read_to_string(roots.user_profile.join(r".config\opencode\opencode.json")).expect("r")).expect("j");
        assert_eq!(oc["mcp"]["anclav"], json!({ "type": "local", "command": [cli, "mcp"], "enabled": true }));

        let after = uninstall_in(&roots, "cursor").expect("uninstall");
        assert!(after.iter().any(|v| v.id == "cursor" && !v.installed));

        let cc_cfg = roots.user_profile.join(".claude.json");
        fs::write(&cc_cfg, "{broken").expect("corrupt");
        assert!(install_in(&roots, "claude_code", cli).is_err());
        assert_eq!(fs::read_to_string(&cc_cfg).expect("r"), "{broken");

        let target = dir.path().join("outside");
        fs::create_dir(&target).expect("mkdir");
        let status = std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"]).arg(roots.app_data.join("Claude")).arg(&target).status().expect("mklink");
        assert!(status.success() && install_in(&roots, "claude_desktop", cli).is_err());

        let app_dir = dir.path().join("app");
        fs::create_dir(&app_dir).expect("mkdir app");
        fs::write(target.join("anclav.exe"), b"").expect("fake cli");
        let j = std::process::Command::new("cmd.exe")
            .args(["/C", "mklink", "/J"]).arg(app_dir.join("resources")).arg(&target).status().expect("mklink res");
        assert!(j.success() && resolve_cli_exe_in(&app_dir).is_none());
        fs::write(app_dir.join("anclav.exe"), b"").expect("real cli");
        assert!(resolve_cli_exe_in(&app_dir).is_some());
    }

    #[test]
    fn bom_configs_and_cmd_shims_are_supported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut roots = test_roots(dir.path());
        roots.path_dirs.insert(0, PathBuf::from(r"\\attacker.example\share\bin"));
        roots.path_dirs.insert(1, PathBuf::from(r"relative\bin"));
        fs::write(roots.path_dirs[2].join("claude.cmd"), b"@echo off").expect("claude.cmd");
        fs::write(roots.path_dirs[2].join("opencode.cmd"), b"@echo off").expect("opencode.cmd");
        let views = list_in(&roots);
        assert!(views.iter().any(|v| v.id == "claude_code" && v.detected));
        assert!(views.iter().any(|v| v.id == "opencode" && v.detected));

        let cursor_cfg = roots.user_profile.join(r".cursor\mcp.json");
        fs::create_dir_all(cursor_cfg.parent().expect("parent")).expect("mkdir");
        fs::write(&cursor_cfg, "\u{FEFF}{\"mcpServers\":{\"keep\":{\"command\":\"k.exe\"}}}").expect("bom");
        let after = install_in(&roots, "cursor", r"C:\anclav\anclav.exe").expect("install bom");
        assert!(after.iter().any(|v| v.id == "cursor" && v.installed));
        let cur: Value = serde_json::from_str(&fs::read_to_string(&cursor_cfg).expect("r")).expect("j");
        assert_eq!(cur["mcpServers"]["keep"]["command"], "k.exe");

        let ws_cfg = roots.user_profile.join(r".codeium\windsurf\mcp_config.json");
        fs::create_dir_all(ws_cfg.parent().expect("parent")).expect("mkdir");
        fs::write(&ws_cfg, "\u{FEFF}   ").expect("bom whitespace");
        assert!(install_in(&roots, "windsurf", r"C:\anclav\anclav.exe").is_ok());
    }
}
