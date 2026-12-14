//! Pure config-file transforms for preflight workspace trust (Claude, Codex,
//! Kimi, Copilot). Returns `Ok(None)` when the project path is already trusted
//! or when an existing TOML entry cannot be updated safely without corruption.

use std::fmt::Write as _;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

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
    let text = match existing {
        None => String::new(),
        Some(bytes) => std::str::from_utf8(bytes)
            .context("codex config.toml is not UTF-8")?
            .to_owned(),
    };
    let lines: Vec<&str> = text.lines().collect();
    if let Some(pos) = lines
        .iter()
        .position(|line| is_codex_project_header(line, project_path))
    {
        let mut end = lines.len();
        for (idx, line) in lines.iter().enumerate().skip(pos + 1) {
            let trimmed = strip_toml_comment(line).trim();
            if trimmed.starts_with('[') {
                end = idx;
                break;
            }
            if is_toml_key(trimmed, "trust_level") {
                return Ok(None);
            }
        }
        let mut out = String::with_capacity(text.len() + 32);
        for (idx, line) in lines.iter().enumerate() {
            let _ = writeln!(out, "{line}");
            if idx + 1 == end {
                let _ = writeln!(out, "trust_level = \"trusted\"");
            }
        }
        return Ok(Some(out.into_bytes()));
    }
    let mut out = text;
    ensure_section_gap(&mut out);
    let _ = writeln!(out, "[projects.\"{project_path}\"]");
    let _ = writeln!(out, "trust_level = \"trusted\"");
    Ok(Some(out.into_bytes()))
}

pub(super) fn update_kimi_toml(existing: Option<&[u8]>, project_path: &str) -> Result<Option<Vec<u8>>> {
    let text = match existing {
        None => String::new(),
        Some(bytes) => std::str::from_utf8(bytes)
            .context("kimi config.toml is not UTF-8")?
            .to_owned(),
    };
    let lines: Vec<&str> = text.lines().collect();
    let Some(ws_pos) = lines.iter().position(|line| is_table_header(line, "workspace")) else {
        let mut out = text;
        ensure_section_gap(&mut out);
        let _ = writeln!(out, "[workspace]");
        let _ = writeln!(out, "trusted_paths = [\"{project_path}\"]");
        return Ok(Some(out.into_bytes()));
    };
    let mut ws_end = lines.len();
    for (idx, line) in lines.iter().enumerate().skip(ws_pos + 1) {
        if strip_toml_comment(line).trim().starts_with('[') {
            ws_end = idx;
            break;
        }
    }
    if let Some(key_idx) =
        (ws_pos + 1..ws_end).find(|&idx| is_toml_key(strip_toml_comment(lines[idx]).trim(), "trusted_paths"))
    {
        return Ok(update_kimi_trusted_paths(&lines, key_idx, ws_end, project_path));
    }
    let mut out = String::with_capacity(text.len() + project_path.len() + 32);
    for (idx, line) in lines.iter().enumerate() {
        let _ = writeln!(out, "{line}");
        if idx + 1 == ws_end {
            let _ = writeln!(out, "trusted_paths = [\"{project_path}\"]");
        }
    }
    Ok(Some(out.into_bytes()))
}

fn update_kimi_trusted_paths(
    lines: &[&str],
    key_idx: usize,
    ws_end: usize,
    project_path: &str,
) -> Option<Vec<u8>> {
    let first = strip_toml_comment(lines[key_idx]).trim();
    let (_, rhs) = first.split_once('=')?;
    let rhs = rhs.trim();
    if !rhs.starts_with('[') {
        return None;
    }
    let mut raw_array = String::new();
    let mut close_idx = None;
    for (idx, line) in lines.iter().enumerate().take(ws_end).skip(key_idx) {
        let part = if idx == key_idx {
            rhs
        } else {
            strip_toml_comment(line).trim()
        };
        raw_array.push_str(part);
        raw_array.push('\n');
        if let Some(end_pos) = find_array_close(&raw_array) {
            if !raw_array[end_pos + 1..].trim().is_empty() {
                return None;
            }
            raw_array.truncate(end_pos + 1);
            close_idx = Some(idx);
            break;
        }
    }
    let end_idx = close_idx?;
    let mut entries = parse_toml_string_array(&raw_array)?;
    if entries.iter().any(|p| p == project_path) {
        return None;
    }
    entries.push(project_path.to_owned());
    let rendered = render_string_array(&entries);
    let mut out = String::new();
    for line in &lines[..key_idx] {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "trusted_paths = {rendered}");
    for line in &lines[end_idx + 1..] {
        let _ = writeln!(out, "{line}");
    }
    Some(out.into_bytes())
}

fn render_string_array(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push('"');
        for ch in item.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                _ => out.push(ch),
            }
        }
        out.push('"');
    }
    out.push(']');
    out
}

fn find_array_close(s: &str) -> Option<usize> {
    let (mut in_double, mut in_single, mut escaped) = (false, false, false);
    for (idx, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if ch == '"' {
            in_double = true;
        } else if ch == '\'' {
            in_single = true;
        } else if ch == ']' {
            return Some(idx);
        }
    }
    None
}

/// Parses a TOML string-only array `[ "a", 'b', ]`; returns `None` on any non-string token.
fn parse_toml_string_array(raw: &str) -> Option<Vec<String>> {
    let inner = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut items = Vec::new();
    let chars: Vec<char> = inner.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let quote = chars[i];
        if quote != '"' && quote != '\'' {
            return None;
        }
        i += 1;
        let mut val = String::new();
        let mut closed = false;
        while i < chars.len() {
            let ch = chars[i];
            if quote == '"' && ch == '\\' {
                i += 1;
                let esc = *chars.get(i)?;
                match esc {
                    '"' => val.push('"'),
                    '\\' => val.push('\\'),
                    _ => return None,
                }
            } else if ch == quote {
                i += 1;
                closed = true;
                break;
            } else {
                val.push(ch);
            }
            i += 1;
        }
        if !closed {
            return None;
        }
        items.push(val);
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i < chars.len() {
            if chars[i] != ',' {
                return None;
            }
            i += 1;
        }
    }
    Some(items)
}

fn is_table_header(line: &str, name: &str) -> bool {
    let trimmed = strip_toml_comment(line).trim();
    trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .is_some_and(|inner| !inner.starts_with('[') && inner.trim() == name)
}

fn is_codex_project_header(line: &str, project_path: &str) -> bool {
    let trimmed = strip_toml_comment(line).trim();
    let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return false;
    };
    if inner.starts_with('[') {
        return false;
    }
    let Some(rest) = inner.trim().strip_prefix("projects.") else {
        return false;
    };
    let rest = rest.trim();
    rest == format!("\"{project_path}\"") || rest == format!("'{project_path}'")
}

fn is_toml_key(trimmed: &str, key: &str) -> bool {
    trimmed.split_once('=').is_some_and(|(lhs, _)| lhs.trim() == key)
}

fn ensure_section_gap(out: &mut String) {
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let (mut in_double, mut in_single, mut escaped) = (false, false, false);
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if ch == '"' {
            in_double = true;
        } else if ch == '\'' {
            in_single = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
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
