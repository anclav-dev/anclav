//! Tool arguments in, compact and redacted tool results out.

use anclav_domain::redact;
use anyhow::{Result, bail};
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{Map, Value};

/// Default page size for list/log endpoints.
pub const DEFAULT_LIMIT: usize = 10;
/// Maximum page size allowed for list/log endpoints.
pub const MAX_LIMIT: usize = 50;

pub(crate) enum ToolOutput {
    Json(Value),
    Image {
        meta: Value,
        mime_type: String,
        base64: String,
    },
}

/// A tool's output as the client gets it: JSON without nulls as text, an image first.
pub(crate) fn tool_result(output: ToolOutput) -> CallToolResult {
    match output {
        ToolOutput::Json(payload) => CallToolResult::success(vec![compact_text(payload)]),
        ToolOutput::Image {
            meta,
            mime_type,
            base64,
        } => CallToolResult::success(vec![ContentBlock::image(base64, mime_type), compact_text(meta)]),
    }
}

/// A refused or failed call: told to the client as the tool's result, cleaned of secrets.
pub(crate) fn tool_err(message: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(sanitize_text(message))])
}

fn compact_text(payload: Value) -> ContentBlock {
    let text = serde_json::to_string(&compact_value(payload)).unwrap_or_else(|_| "{}".to_owned());
    ContentBlock::text(text)
}

/// Strips `null` fields recursively from JSON objects so responses stay compact
/// and free of null bloat.
fn compact_value(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                let v = compact_value(v);
                if !v.is_null() {
                    out.insert(k, v);
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(compact_value).collect()),
        other => other,
    }
}

/// Redacts credential-bearing URLs/tokens and removes control, bidi, and BOM characters.
pub(crate) fn sanitize_text(text: &str) -> String {
    redact(text)
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
            {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

pub(crate) fn req_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str> {
    match args.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.as_str()),
        Some(Value::String(_)) => bail!("'{key}' must not be empty"),
        Some(_) => bail!("'{key}' must be a string"),
        None => bail!("missing required parameter '{key}'"),
    }
}

pub(crate) fn opt_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => bail!("'{key}' must be a string"),
    }
}

pub(crate) fn opt_bool(args: &Map<String, Value>, key: &str) -> Result<Option<bool>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => bail!("'{key}' must be a boolean"),
    }
}

pub(crate) fn opt_u64(args: &Map<String, Value>, key: &str) -> Result<Option<u64>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("'{key}' must be a non-negative integer"))
            .map(Some),
        Some(_) => bail!("'{key}' must be a non-negative integer"),
    }
}

pub(crate) fn opt_i64(args: &Map<String, Value>, key: &str) -> Result<Option<i64>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("'{key}' must be an integer"))
            .map(Some),
        Some(_) => bail!("'{key}' must be an integer"),
    }
}

pub(crate) fn opt_limit(args: &Map<String, Value>) -> Result<usize> {
    let raw = opt_u64(args, "limit")?;
    let val = raw.map_or(DEFAULT_LIMIT, |n| {
        usize::try_from(n).unwrap_or(MAX_LIMIT).clamp(1, MAX_LIMIT)
    });
    Ok(val)
}

pub(crate) fn opt_str_vec(args: &Map<String, Value>, key: &str) -> Result<Vec<String>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Value::String(s) => out.push(s.clone()),
                    _ => bail!("'{key}' must be an array of strings"),
                }
            }
            Ok(out)
        }
        Some(_) => bail!("'{key}' must be an array of strings"),
    }
}
