//! One-click host MCP client installer for allowlisted local AI clients
//! (Claude Desktop, Cursor, `OpenCode`, Claude Code).
//!
//! Security boundary: client IDs and config paths are fixed compile-time
//! allowlists under `$HOME`, reads are size-bounded, escaping/dangling symlinks
//! are rejected, corrupt JSON is never clobbered, and writes use `0o600` temp
//! files with atomic rename in the same directory.

use std::path::{Path, PathBuf};

use anclav_store_fs::Layout;
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::AppHandle;

#[path = "mcp_clients_io.rs"]
mod io;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

const SERVER_KEY: &str = "anclav";
const SYSTEM_APPLICATIONS: &str = "/Applications";
const USER_APPLICATIONS: &str = "Applications";
const HOMEBREW_BIN: &str = "/opt/homebrew/bin";
const USR_LOCAL_BIN: &str = "/usr/local/bin";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntrySchema {
    Standard,
    ClaudeCode,
    OpenCode,
}

#[derive(Debug, Clone, Copy)]
struct McpClientSpec {
    id: &'static str,
    title: &'static str,
    rel_config: &'static str,
    container_key: &'static str,
    schema: EntrySchema,
    detect_rel_dirs: &'static [&'static str],
    detect_bundles: &'static [&'static str],
    detect_bins: &'static [&'static str],
}

const CLIENTS: &[McpClientSpec] = &[
    McpClientSpec {
        id: "claude_desktop",
        title: "Claude Desktop",
        rel_config: "Library/Application Support/Claude/claude_desktop_config.json",
        container_key: "mcpServers",
        schema: EntrySchema::Standard,
        detect_rel_dirs: &["Library/Application Support/Claude"],
        detect_bundles: &["Claude.app"],
        detect_bins: &[],
    },
    McpClientSpec {
        id: "cursor",
        title: "Cursor",
        rel_config: ".cursor/mcp.json",
        container_key: "mcpServers",
        schema: EntrySchema::Standard,
        detect_rel_dirs: &[".cursor"],
        detect_bundles: &["Cursor.app"],
        detect_bins: &[],
    },
    McpClientSpec {
        id: "opencode",
        title: "OpenCode",
        rel_config: ".config/opencode/opencode.json",
        container_key: "mcp",
        schema: EntrySchema::OpenCode,
        detect_rel_dirs: &[".config/opencode"],
        detect_bundles: &["OpenCode.app"],
        detect_bins: &["opencode"],
    },
    McpClientSpec {
        id: "claude_code",
        title: "Claude Code",
        rel_config: ".claude.json",
        container_key: "mcpServers",
        schema: EntrySchema::ClaudeCode,
        detect_rel_dirs: &[".claude"],
        detect_bundles: &[],
        detect_bins: &["claude"],
    },
];

/// Status of one allowlisted host MCP client as the UI displays it.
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
struct DetectionRoots {
    home: PathBuf,
    app_roots: Vec<PathBuf>,
    bin_dirs: Vec<PathBuf>,
}

impl DetectionRoots {
    fn host() -> CommandResult<Self> {
        let home = Layout::user_home()?;
        let app_roots = vec![PathBuf::from(SYSTEM_APPLICATIONS), home.join(USER_APPLICATIONS)];
        let bin_dirs = vec![
            PathBuf::from(HOMEBREW_BIN),
            PathBuf::from(USR_LOCAL_BIN),
            home.join(".local/bin"),
            home.join(".claude/local"),
        ];
        Ok(Self {
            home,
            app_roots,
            bin_dirs,
        })
    }
}

fn find_client(client_id: &str) -> CommandResult<&'static McpClientSpec> {
    CLIENTS
        .iter()
        .find(|spec| spec.id == client_id)
        .ok_or_else(|| CommandError::internal(format!("unknown MCP client: {client_id}")))
}

fn display_config_path(rel_config: &str) -> String {
    format!("~/{rel_config}")
}

fn server_entry(schema: EntrySchema, cli_path: &str) -> Value {
    match schema {
        EntrySchema::Standard => json!({
            "command": cli_path,
            "args": ["mcp"],
        }),
        EntrySchema::ClaudeCode => json!({
            "type": "stdio",
            "command": cli_path,
            "args": ["mcp"],
        }),
        EntrySchema::OpenCode => json!({
            "type": "local",
            "command": [cli_path, "mcp"],
            "enabled": true,
        }),
    }
}

fn is_installed_in(home: &Path, spec: &McpClientSpec) -> bool {
    let Ok(target) = io::reject_escaping_symlinks(home, spec.rel_config) else {
        return false;
    };
    let Ok(Some(root)) = io::read_json_object(&target) else {
        return false;
    };
    let Some(entry) = root
        .get(spec.container_key)
        .and_then(Value::as_object)
        .and_then(|m| m.get(SERVER_KEY))
        .and_then(Value::as_object)
    else {
        return false;
    };
    if spec.schema == EntrySchema::OpenCode {
        return entry.get("enabled").and_then(Value::as_bool) != Some(false);
    }
    true
}

fn is_detected_in(roots: &DetectionRoots, spec: &McpClientSpec) -> bool {
    if roots.home.join(spec.rel_config).is_file()
        || spec.detect_rel_dirs.iter().any(|d| roots.home.join(d).is_dir())
    {
        return true;
    }
    roots
        .app_roots
        .iter()
        .any(|r| spec.detect_bundles.iter().any(|b| r.join(b).is_dir()))
        || roots
            .bin_dirs
            .iter()
            .any(|d| spec.detect_bins.iter().any(|b| d.join(b).is_file()))
}

fn list_in(roots: &DetectionRoots) -> Vec<McpClientView> {
    CLIENTS
        .iter()
        .map(|spec| {
            let installed = is_installed_in(&roots.home, spec);
            let detected = installed || is_detected_in(roots, spec);
            McpClientView {
                id: spec.id,
                title: spec.title,
                detected,
                installed,
                config_path: display_config_path(spec.rel_config),
            }
        })
        .collect()
}

fn install_in(roots: &DetectionRoots, client_id: &str, cli_path: &str) -> CommandResult<Vec<McpClientView>> {
    let spec = find_client(client_id)?;
    let target = io::reject_escaping_symlinks(&roots.home, spec.rel_config)?;
    let mut root = io::read_json_object(&target)?.unwrap_or_default();
    let container = match root.get_mut(spec.container_key) {
        Some(Value::Object(map)) => map,
        Some(_) => {
            return Err(CommandError::failed(format!(
                "expected '{}' to be a JSON object in {}",
                spec.container_key,
                target.display()
            )));
        }
        None => {
            root.insert(spec.container_key.to_owned(), Value::Object(Map::new()));
            let Some(Value::Object(map)) = root.get_mut(spec.container_key) else {
                return Err(CommandError::internal("failed to initialize MCP config section"));
            };
            map
        }
    };
    container.insert(SERVER_KEY.to_owned(), server_entry(spec.schema, cli_path));
    io::atomic_write_json(&target, &root)?;
    Ok(list_in(roots))
}

fn uninstall_in(roots: &DetectionRoots, client_id: &str) -> CommandResult<Vec<McpClientView>> {
    let spec = find_client(client_id)?;
    let target = io::reject_escaping_symlinks(&roots.home, spec.rel_config)?;
    let Some(mut root) = io::read_json_object(&target)? else {
        return Ok(list_in(roots));
    };
    let removed = match root.get_mut(spec.container_key) {
        Some(Value::Object(map)) => map.remove(SERVER_KEY).is_some(),
        Some(_) => {
            return Err(CommandError::failed(format!(
                "expected '{}' to be a JSON object in {}",
                spec.container_key,
                target.display()
            )));
        }
        None => false,
    };
    if removed {
        io::atomic_write_json(&target, &root)?;
    }
    Ok(list_in(roots))
}

#[tauri::command]
pub async fn list_mcp_clients(app: AppHandle) -> CommandResult<Vec<McpClientView>> {
    off_main::run(app, |_, _| Ok(list_in(&DetectionRoots::host()?))).await
}

#[tauri::command]
pub async fn install_mcp_client(app: AppHandle, client_id: String) -> CommandResult<Vec<McpClientView>> {
    off_main::run(app, move |_, shared| {
        let _ = find_client(&client_id)?;
        if !shared.core.cli.exists() {
            return Err(CommandError::new(Code::CliMissing).with("path", shared.core.cli.display()));
        }
        let roots = DetectionRoots::host()?;
        let cli_path = shared.core.cli.to_string_lossy();
        let views = install_in(&roots, &client_id, &cli_path)?;
        if !shared.core.settings().is_ok_and(|s| s.mcp_enabled) {
            shared.core.settings.update(|s| s.mcp_enabled = true)?;
        }
        Ok(views)
    })
    .await
}

#[tauri::command]
pub async fn uninstall_mcp_client(app: AppHandle, client_id: String) -> CommandResult<Vec<McpClientView>> {
    off_main::run(app, move |_, _| {
        uninstall_in(&DetectionRoots::host()?, &client_id)
    })
    .await
}

#[cfg(test)]
#[path = "mcp_clients_tests.rs"]
mod tests;
