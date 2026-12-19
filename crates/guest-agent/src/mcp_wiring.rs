//! Harness MCP server registration for guest computer tools (ADR 0038).
//!
//! Registers (or cleanly unregisters when no computer tools are enabled) the
//! `"computer-tools"` stdio MCP server (`/usr/local/bin/host-tools-mcp`)
//! in:
//! - Claude Code: `~/.claude.json` (plus any per-account slot `.claude.json`),
//!   written fd-pinned with `O_NOFOLLOW` + `fchown` via [`crate::fd_files`];
//! - Codex: `/etc/codex/config.toml` (via `toml_edit`, preserving endpoints and
//!   telemetry opt-outs);
//! - `OpenCode`: `/etc/opencode/opencode.json` (via `serde_json`, preserving
//!   endpoints and `$schema`);
//! - Kimi: `/etc/kimi-code/config.toml` (via `toml_edit`, preserving endpoints).

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "called from run on Linux; unit-tested on all hosts")
)]

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::{CODEX_CONFIG, Endpoint, Harness, KIMI_CONFIG, OPENCODE_CONFIG, SlotId};
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::fd_files::{open_dir_nofollow, open_nofollow, update_fd_file};
use crate::host_build_hook::{remove_if_present, write_if_changed};
use crate::rules::TOOLS_MCP_CLI;

/// Registered MCP server name across all harnesses.
pub const SERVER_NAME: &str = "computer-tools";
/// Command executed by harnesses to speak MCP over stdio.
pub const SERVER_COMMAND: &str = TOOLS_MCP_CLI;

const CLAUDE_CONFIG_MAX: u64 = 4 << 20;
const SYSTEM_CONFIG_MAX: u64 = 256 * 1024;
const FILE_MODE: u32 = 0o644;
const DIR_MODE: u32 = 0o755;

/// Serialized state of model endpoints and computer-tools enablement so
/// concurrent updates from `serve_host`, `harness_lane`, and `accounts_lane`
/// never interleave `/etc/*` rewrites or resurrect disabled MCP registrations.
#[derive(Debug, Default)]
pub struct HarnessWiringState {
    endpoints: Vec<Endpoint>,
    computer_tools_enabled: bool,
}

impl HarnessWiringState {
    pub const fn new(endpoints: Vec<Endpoint>) -> Self {
        Self {
            endpoints,
            computer_tools_enabled: false,
        }
    }

    pub const fn is_computer_tools_enabled(&self) -> bool {
        self.computer_tools_enabled
    }

    /// Updates endpoints and runs `apply_endpoints` followed by `apply_mcp(true)`
    /// when computer tools are enabled, all while the caller holds the lock.
    pub fn set_endpoints_with(
        &mut self,
        endpoints: Vec<Endpoint>,
        apply_endpoints: impl FnOnce(&[Endpoint]),
        apply_mcp: impl FnOnce(bool),
    ) {
        self.endpoints = endpoints;
        self.reapply_with(apply_endpoints, apply_mcp);
    }

    /// Re-applies current endpoints and MCP wiring under the lock (e.g. after
    /// harness install/remove).
    pub fn reapply_with(&self, apply_endpoints: impl FnOnce(&[Endpoint]), apply_mcp: impl FnOnce(bool)) {
        apply_endpoints(&self.endpoints);
        if self.computer_tools_enabled {
            apply_mcp(true);
        }
    }

    /// Updates `computer_tools_enabled` and runs `apply_mcp` under the lock.
    pub fn set_computer_tools_with(&mut self, enabled: bool, apply_mcp: impl FnOnce(bool)) {
        self.computer_tools_enabled = enabled;
        apply_mcp(enabled);
    }
}

/// Outcome of a pure system-file config transform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    Unchanged,
    Write(Vec<u8>),
    Remove,
}

/// Syncs MCP server registration for `user` under `/` and their home directory.
#[cfg(target_os = "linux")]
pub fn sync_for_user(user: &str, enabled: bool) -> Result<()> {
    let (uid, gid, home) = crate::system::account(user)?;
    if uid == 0 {
        anyhow::bail!("refusing MCP registration for root");
    }
    sync_in(Path::new("/"), &home, Some((uid, gid)), enabled)
}

/// Syncs Claude Code MCP registration for `user` (primary `~/.claude.json` and
/// all secondary account slots) without touching `/etc/*`.
#[cfg(target_os = "linux")]
pub fn sync_claude_for_user(user: &str, enabled: bool) -> Result<()> {
    let (uid, gid, home) = crate::system::account(user)?;
    if uid == 0 {
        anyhow::bail!("refusing MCP registration for root");
    }
    sync_claude_home(&home, Some((uid, gid)), enabled)
}

/// Syncs system-wide (`/etc/*`) and user-level (`~/.claude.json`) MCP entries
/// under `root` and `home`.
pub fn sync_in(root: &Path, home: &Path, owner: Option<(u32, u32)>, enabled: bool) -> Result<()> {
    let mut first_err: Option<anyhow::Error> = None;
    let mut record = |label: &str, res: Result<()>| {
        if let Err(e) = res {
            eprintln!("guest-agent: computer tools MCP wiring ({label}): {e:#}");
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    };

    record(
        "codex",
        apply_system_file(&root.join(strip_leading_slash(CODEX_CONFIG)), |old| {
            update_toml_mcp(old, enabled, "codex")
        }),
    );
    record(
        "kimi",
        apply_system_file(&root.join(strip_leading_slash(KIMI_CONFIG)), |old| {
            update_toml_mcp(old, enabled, "kimi")
        }),
    );
    record(
        "opencode",
        apply_system_file(&root.join(strip_leading_slash(OPENCODE_CONFIG)), |old| {
            update_opencode_json(old, enabled)
        }),
    );
    record("claude", sync_claude_home(home, owner, enabled));

    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn strip_leading_slash(path: &str) -> &str {
    path.trim_start_matches('/')
}

fn apply_system_file(path: &Path, transform: impl FnOnce(Option<&[u8]>) -> Result<FileAction>) -> Result<()> {
    let existing = match fs::metadata(path) {
        Ok(meta) if meta.len() > SYSTEM_CONFIG_MAX => {
            anyhow::bail!("{} exceeds size limit", path.display());
        }
        Ok(_) => Some(fs::read(path).with_context(|| format!("read {}", path.display()))?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("stat {}", path.display())),
    };
    match transform(existing.as_deref())? {
        FileAction::Unchanged => Ok(()),
        FileAction::Remove => remove_if_present(path).with_context(|| format!("remove {}", path.display())),
        FileAction::Write(bytes) => {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
                fs::set_permissions(parent, fs::Permissions::from_mode(DIR_MODE))?;
            }
            write_if_changed(path, &bytes, FILE_MODE).with_context(|| format!("write {}", path.display()))
        }
    }
}

fn sync_claude_home(home: &Path, owner: Option<(u32, u32)>, enabled: bool) -> Result<()> {
    if !home.is_dir() {
        return Ok(());
    }
    let home_fd = open_dir_nofollow(home)?;
    let mut first_err: Option<anyhow::Error> = None;
    let mut record = |label: &str, res: Result<()>| {
        if let Err(e) = res {
            eprintln!("guest-agent: computer tools MCP wiring ({label}): {e:#}");
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    };
    record(
        "claude primary",
        update_fd_file(&home_fd, ".claude.json", CLAUDE_CONFIG_MAX, owner, |old| {
            update_claude_json(old, enabled)
        }),
    );
    let rel = Harness::ClaudeCode.accounts_dir();
    if let Ok(entries) = fs::read_dir(home.join(&rel))
        && let Ok(root) = open_nofollow(&home_fd, &rel)
    {
        for entry in entries.flatten() {
            let folder = entry.file_name().to_string_lossy().into_owned();
            if SlotId::parse(&folder).is_none_or(SlotId::is_first) {
                continue;
            }
            let done = open_nofollow(&root, &folder).and_then(|dir| {
                update_fd_file(&dir, ".claude.json", CLAUDE_CONFIG_MAX, owner, |old| {
                    update_claude_json(old, enabled)
                })
            });
            record("claude slot", done);
        }
    }
    match first_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Pure transform for Claude Code's `~/.claude.json`.
pub fn update_claude_json(existing: Option<&[u8]>, enabled: bool) -> Result<Option<Vec<u8>>> {
    if !enabled && existing.is_none_or(<[u8]>::is_empty) {
        return Ok(None);
    }
    let mut root: Map<String, Value> = match existing {
        None | Some(b"") => Map::new(),
        Some(bytes) => serde_json::from_slice(bytes).context("parse .claude.json")?,
    };
    if enabled {
        let desired = json!({
            "type": "stdio",
            "command": SERVER_COMMAND,
        });
        let servers = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!(".claude.json mcpServers is not an object"))?;
        if servers.get(SERVER_NAME) == Some(&desired) {
            return Ok(None);
        }
        servers.insert(SERVER_NAME.to_owned(), desired);
    } else {
        let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) else {
            return Ok(None);
        };
        if servers.remove(SERVER_NAME).is_none() {
            return Ok(None);
        }
        if servers.is_empty() {
            root.remove("mcpServers");
        }
    }
    let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
    out.push(b'\n');
    Ok(Some(out))
}

/// Pure transform for `OpenCode`'s `/etc/opencode/opencode.json`.
pub fn update_opencode_json(existing: Option<&[u8]>, enabled: bool) -> Result<FileAction> {
    if !enabled && existing.is_none_or(<[u8]>::is_empty) {
        return Ok(FileAction::Unchanged);
    }
    let mut root: Map<String, Value> = match existing {
        None | Some(b"") => {
            let mut map = Map::new();
            map.insert(
                "$schema".into(),
                Value::String("https://opencode.ai/config.json".into()),
            );
            map
        }
        Some(bytes) => serde_json::from_slice(bytes).context("parse opencode.json")?,
    };
    if enabled {
        let desired = json!({
            "type": "local",
            "command": [SERVER_COMMAND],
            "enabled": true,
        });
        let mcp = root
            .entry("mcp")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!("opencode.json mcp is not an object"))?;
        if mcp.get(SERVER_NAME) == Some(&desired) {
            return Ok(FileAction::Unchanged);
        }
        mcp.insert(SERVER_NAME.to_owned(), desired);
    } else {
        let Some(mcp) = root.get_mut("mcp").and_then(Value::as_object_mut) else {
            return Ok(FileAction::Unchanged);
        };
        if mcp.remove(SERVER_NAME).is_none() {
            return Ok(FileAction::Unchanged);
        }
        if mcp.is_empty() {
            root.remove("mcp");
        }
        let only_schema = root.is_empty() || (root.len() == 1 && root.contains_key("$schema"));
        if only_schema {
            return Ok(FileAction::Remove);
        }
    }
    let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
    out.push(b'\n');
    Ok(FileAction::Write(out))
}

/// Pure transform for Codex (`/etc/codex/config.toml`) and Kimi (`/etc/kimi-code/config.toml`).
pub fn update_toml_mcp(existing: Option<&[u8]>, enabled: bool, tool: &str) -> Result<FileAction> {
    if !enabled && existing.is_none_or(<[u8]>::is_empty) {
        return Ok(FileAction::Unchanged);
    }
    let text = match existing {
        None => "",
        Some(bytes) => {
            std::str::from_utf8(bytes).with_context(|| format!("{tool} config.toml is not UTF-8"))?
        }
    };
    let Ok(mut doc) = text.parse::<DocumentMut>() else {
        return Ok(FileAction::Unchanged);
    };
    if enabled {
        let servers = doc.entry("mcp_servers").or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        let Some(servers) = servers.as_table_mut() else {
            return Ok(FileAction::Unchanged);
        };
        let already = servers
            .get(SERVER_NAME)
            .and_then(Item::as_table_like)
            .is_some_and(|t| t.len() == 1 && t.get("command").and_then(Item::as_str) == Some(SERVER_COMMAND));
        if already {
            return Ok(FileAction::Unchanged);
        }
        let mut entry = Table::new();
        entry.insert("command", value(SERVER_COMMAND));
        servers.insert(SERVER_NAME, Item::Table(entry));
        Ok(FileAction::Write(doc.to_string().into_bytes()))
    } else {
        let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_mut) else {
            return Ok(FileAction::Unchanged);
        };
        if servers.remove(SERVER_NAME).is_none() {
            return Ok(FileAction::Unchanged);
        }
        if servers.is_empty() {
            doc.remove("mcp_servers");
        }
        let rendered = doc.to_string();
        if doc.is_empty() && rendered.trim().is_empty() {
            Ok(FileAction::Remove)
        } else {
            Ok(FileAction::Write(rendered.into_bytes()))
        }
    }
}

#[cfg(test)]
#[path = "mcp_wiring_tests.rs"]
mod tests;
