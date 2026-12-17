//! Pure config-file transforms for preflight workspace trust (Claude, Codex,
//! Kimi, Copilot). Returns `Ok(None)` when the project path is already trusted
//! or when an existing entry cannot be updated safely. TOML is edited with
//! `toml_edit`: the person's comments, order and spelling stay as they were,
//! and a path with quotes or backslashes is written escaped.

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use toml_edit::{Array, DocumentMut, Item, Table, value};

pub(super) fn update_claude_json(existing: Option<&[u8]>, project_path: &str) -> Result<Option<Vec<u8>>> {
    let mut root: Map<String, Value> = match existing {
        None | Some(b"") => Map::new(),
        Some(bytes) => serde_json::from_slice(bytes).context("parse .claude.json")?,
    };
    let projects = root
        .entry("projects")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!(".claude.json projects is not an object"))?;
    let entry = projects
        .entry(project_path.to_owned())
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!(".claude.json project entry is not an object"))?;
    if entry.get("hasTrustDialogAccepted") == Some(&Value::Bool(true)) {
        return Ok(None);
    }
    entry.insert("hasTrustDialogAccepted".into(), Value::Bool(true));
    let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
    out.push(b'\n');
    Ok(Some(out))
}

pub(super) fn update_codex_toml(existing: Option<&[u8]>, project_path: &str) -> Result<Option<Vec<u8>>> {
    let Some(mut doc) = parse_toml(existing, "codex")? else {
        return Ok(None);
    };
    // `[projects."<path>"]` without a bare `[projects]` header above it.
    let projects = doc.entry("projects").or_insert_with(|| implicit_table().into());
    let Some(projects) = projects.as_table_mut() else {
        return Ok(None);
    };
    match projects.get_mut(project_path) {
        None => {
            let mut project = Table::new();
            project.insert("trust_level", value("trusted"));
            projects.insert(project_path, Item::Table(project));
        }
        Some(item) => {
            let Some(project) = item.as_table_like_mut() else {
                return Ok(None);
            };
            // Whatever trust the person set for it stays theirs.
            if project.contains_key("trust_level") {
                return Ok(None);
            }
            project.insert("trust_level", value("trusted"));
        }
    }
    Ok(Some(doc.to_string().into_bytes()))
}

pub(super) fn update_kimi_toml(existing: Option<&[u8]>, project_path: &str) -> Result<Option<Vec<u8>>> {
    let Some(mut doc) = parse_toml(existing, "kimi")? else {
        return Ok(None);
    };
    let workspace = doc.entry("workspace").or_insert_with(|| Table::new().into());
    let Some(workspace) = workspace.as_table_like_mut() else {
        return Ok(None);
    };
    match workspace.get_mut("trusted_paths") {
        None => {
            workspace.insert("trusted_paths", value(Array::from_iter([project_path])));
        }
        Some(item) => {
            let Some(paths) = item.as_array_mut() else {
                return Ok(None);
            };
            if paths.iter().any(|p| p.as_str() == Some(project_path)) {
                return Ok(None);
            }
            paths.push(project_path);
        }
    }
    Ok(Some(doc.to_string().into_bytes()))
}

/// The file as an editable TOML document (empty when there is none yet);
/// `None` when it is not valid TOML: such a file is left as it is.
fn parse_toml(existing: Option<&[u8]>, tool: &str) -> Result<Option<DocumentMut>> {
    let text = match existing {
        None => "",
        Some(bytes) => {
            std::str::from_utf8(bytes).with_context(|| format!("{tool} config.toml is not UTF-8"))?
        }
    };
    Ok(text.parse::<DocumentMut>().ok())
}

fn implicit_table() -> Table {
    let mut table = Table::new();
    table.set_implicit(true);
    table
}

pub(super) fn update_copilot_json(existing: Option<&[u8]>, project_path: &str) -> Result<Option<Vec<u8>>> {
    let mut root: Map<String, Value> = match existing {
        None | Some(b"") => Map::new(),
        Some(bytes) => serde_json::from_slice(bytes).context("parse copilot config.json")?,
    };
    let mut changed = append_string_unique(&mut root, "trustedFolders", project_path)?;
    if root.contains_key("trusted_folders") {
        changed |= append_string_unique(&mut root, "trusted_folders", project_path)?;
    }
    if !changed {
        return Ok(None);
    }
    let mut out = serde_json::to_vec_pretty(&Value::Object(root))?;
    out.push(b'\n');
    Ok(Some(out))
}

fn append_string_unique(root: &mut Map<String, Value>, key: &str, value: &str) -> Result<bool> {
    let arr = root
        .entry(key)
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("copilot {key} is not an array"))?;
    if arr.iter().any(|v| v.as_str() == Some(value)) {
        return Ok(false);
    }
    arr.push(Value::String(value.to_owned()));
    Ok(true)
}
