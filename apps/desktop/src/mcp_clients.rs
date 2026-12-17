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
use serde_json::{Value, json};
use tauri::AppHandle;

#[path = "mcp_clients_doc.rs"]
mod doc;
#[path = "mcp_clients_io.rs"]
mod io;

use self::doc::{Doc, render_value};
use crate::error::{Code, CommandError, CommandResult};
use crate::integrations::Fix;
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

/// A client's config and its section of servers, as written in the file.
struct Config {
    target: PathBuf,
    root: Doc,
    section: Doc,
}

impl Config {
    /// The config under `home` (an absent file: empty); corrupt JSON or a
    /// section that is not an object is refused, never overwritten.
    fn open(home: &Path, spec: &McpClientSpec) -> CommandResult<Self> {
        let target = io::reject_escaping_symlinks(home, spec.rel_config)?;
        let text = io::read_text(&target)?.unwrap_or_default();
        let root = Doc::parse(&text)
            .map_err(|e| CommandError::failed(format!("invalid JSON in {}: {e}", target.display())))?;
        let section = Doc::parse(root.get(spec.container_key).unwrap_or_default()).map_err(|_| {
            CommandError::failed(format!(
                "expected '{}' to be a JSON object in {}",
                spec.container_key,
                target.display()
            ))
        })?;
        Ok(Self {
            target,
            root,
            section,
        })
    }

    fn entry(&self) -> Option<Value> {
        serde_json::from_str(self.section.get(SERVER_KEY)?).ok()
    }

    fn set_entry(&mut self, entry: &Value) {
        self.section.set(SERVER_KEY, render_value(entry, 2));
    }

    fn save(mut self, spec: &McpClientSpec) -> CommandResult<()> {
        self.root.set(spec.container_key, self.section.render(1));
        io::atomic_write_text(&self.target, &(self.root.render(0) + "\n"))
    }
}

fn is_installed_in(home: &Path, spec: &McpClientSpec) -> bool {
    let Some(entry) = Config::open(home, spec).ok().and_then(|c| c.entry()) else {
        return false;
    };
    if !entry.is_object() {
        return false;
    }
    spec.schema != EntrySchema::OpenCode || entry.get("enabled").and_then(Value::as_bool) != Some(false)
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
    let mut config = Config::open(&roots.home, spec)?;
    let entry = server_entry(spec.schema, cli_path);
    if config.entry().as_ref() != Some(&entry) {
        config.set_entry(&entry);
        config.save(spec)?;
    }
    Ok(list_in(roots))
}

fn uninstall_in(roots: &DetectionRoots, client_id: &str) -> CommandResult<Vec<McpClientView>> {
    let spec = find_client(client_id)?;
    let mut config = Config::open(&roots.home, spec)?;
    if config.section.remove(SERVER_KEY) {
        config.save(spec)?;
    }
    Ok(list_in(roots))
}

/// What [`refresh_in`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Refreshed {
    /// Something was written.
    pub changed: bool,
    /// Clients whose `anclav` entry needs a fix in a file that is never written
    /// here (JSON with comments or trailing commas): the person makes it.
    pub by_hand: Vec<&'static str>,
}

/// Applies `fix` to the command of every client's `anclav` entry (the first
/// word of an `OpenCode` command list): a command it finds stale is pointed
/// elsewhere or its entry taken out; everything else in the file stays as it
/// was.
pub(crate) fn refresh_in(home: &Path, fix: &dyn Fn(&Path) -> Option<Fix>) -> Refreshed {
    let mut done = Refreshed::default();
    for spec in CLIENTS {
        match refresh_client(home, spec, fix) {
            Ok(changed) => done.changed |= changed,
            Err(e) => {
                eprintln!("anclav: MCP entry for {} not refreshed: {e}", spec.title);
                if unwritable_entry_is_stale(home, spec, fix) {
                    done.by_hand.push(spec.title);
                }
            }
        }
    }
    done
}

/// A config that is not plain JSON is never written; read as JSONC, whether
/// its `anclav` entry names a command `fix` would change.
fn unwritable_entry_is_stale(home: &Path, spec: &McpClientSpec, fix: &dyn Fn(&Path) -> Option<Fix>) -> bool {
    let Ok(Some(text)) = io::reject_escaping_symlinks(home, spec.rel_config).and_then(|p| io::read_text(&p))
    else {
        return false;
    };
    let Some(root) = anclav_domain::from_jsonc::<Value>(&text) else {
        return false;
    };
    let entry = &root[spec.container_key][SERVER_KEY];
    let command = match spec.schema {
        EntrySchema::OpenCode => &entry["command"][0],
        EntrySchema::Standard | EntrySchema::ClaudeCode => &entry["command"],
    };
    command.as_str().map(Path::new).and_then(fix).is_some()
}

fn refresh_client(
    home: &Path,
    spec: &McpClientSpec,
    fix: &dyn Fn(&Path) -> Option<Fix>,
) -> CommandResult<bool> {
    if !home.join(spec.rel_config).exists() {
        return Ok(false);
    }
    let mut config = Config::open(home, spec)?;
    let Some(mut entry) = config.entry() else {
        return Ok(false);
    };
    let slot = match spec.schema {
        EntrySchema::OpenCode => entry.get_mut("command").and_then(|c| c.get_mut(0)),
        EntrySchema::Standard | EntrySchema::ClaudeCode => entry.get_mut("command"),
    };
    let Some(slot) = slot else {
        return Ok(false);
    };
    match slot.as_str().map(Path::new).and_then(fix) {
        None => return Ok(false),
        Some(Fix::Remove) => {
            config.section.remove(SERVER_KEY);
        }
        Some(Fix::Repoint(cli)) => {
            *slot = Value::String(cli.to_string_lossy().into_owned());
            config.set_entry(&entry);
        }
    }
    config.save(spec)?;
    Ok(true)
}

#[tauri::command]
pub async fn list_mcp_clients(app: AppHandle) -> CommandResult<Vec<McpClientView>> {
    off_main::run(app, |_, _| Ok(list_in(&DetectionRoots::host()?))).await
}

#[tauri::command]
pub async fn install_mcp_client(app: AppHandle, client_id: String) -> CommandResult<Vec<McpClientView>> {
    off_main::run(app, move |_, shared| {
        install_for(&shared.core, &DetectionRoots::host()?, &client_id)
    })
    .await
}

/// Installs the entry for `core`'s command line, by a path that outlives this
/// run only: nothing is written while it is temporary.
fn install_for(
    core: &crate::core::Core,
    roots: &DetectionRoots,
    client_id: &str,
) -> CommandResult<Vec<McpClientView>> {
    let _ = find_client(client_id)?;
    core.ensure_lasting_cli()?;
    if !core.cli.exists() {
        return Err(CommandError::new(Code::CliMissing).with("path", core.cli.display()));
    }
    let views = install_in(roots, client_id, &core.cli.to_string_lossy())?;
    if !core.settings().is_ok_and(|s| s.mcp_enabled) {
        core.settings.update(|s| s.mcp_enabled = true)?;
    }
    Ok(views)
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
