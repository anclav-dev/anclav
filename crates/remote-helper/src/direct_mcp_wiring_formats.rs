//! Pure JSON/TOML config transforms for `DirectHost` harness MCP wiring (ADR 0038).

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table, value};

use super::SERVER_NAME;

/// Outcome of a pure config file transform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileAction {
    Unchanged,
    Write(Vec<u8>),
    Remove,
}

/// Pure transform for Claude Code's `~/.claude.json`.
pub fn update_claude_json(existing: Option<&[u8]>, command: &str, enabled: bool) -> Result<FileAction> {
    if !enabled && existing.is_none_or(<[u8]>::is_empty) {
        return Ok(FileAction::Unchanged);
    }
    let mut root: Map<String, Value> = match existing {
        None | Some(b"") => Map::new(),
        Some(bytes) => serde_json::from_slice(bytes).context("parse .claude.json")?,
    };
    if enabled {
        let desired = json!({
            "type": "stdio",
            "command": command,
        });
        let servers = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| anyhow::anyhow!(".claude.json mcpServers is not an object"))?;
        if servers.get(SERVER_NAME) == Some(&desired) {
            return Ok(FileAction::Unchanged);
        }
        servers.insert(SERVER_NAME.to_owned(), desired);
    } else {
        let Some(servers) = root.get_mut("mcpServers").and_then(Value::as_object_mut) else {
            return Ok(FileAction::Unchanged);
        };
        if servers.remove(SERVER_NAME).is_none() {
            return Ok(FileAction::Unchanged);
        }
        if servers.is_empty() {
            root.remove("mcpServers");
        }
    }
    let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
    out.push(b'\n');
    Ok(FileAction::Write(out))
}

/// Pure transform for `OpenCode`'s `~/.config/opencode/opencode.json`.
pub fn update_opencode_json(existing: Option<&[u8]>, command: &str, enabled: bool) -> Result<FileAction> {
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
            "command": [command],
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

/// Pure transform for Codex (`~/.codex/config.toml`) and Kimi (`~/.kimi-code/config.toml`).
pub fn update_toml_mcp(
    existing: Option<&[u8]>,
    command: &str,
    enabled: bool,
    tool: &str,
) -> Result<FileAction> {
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
            .is_some_and(|t| t.len() == 1 && t.get("command").and_then(Item::as_str) == Some(command));
        if already {
            return Ok(FileAction::Unchanged);
        }
        let mut entry = Table::new();
        entry.insert("command", value(command));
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
