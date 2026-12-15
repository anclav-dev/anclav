//! JSON-RPC 2.0 + MCP framing, bounded stdio reader, argument parsers, and
//! compact/redacted payload helpers.

use std::io::BufRead;

use anclav_domain::redact;
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

/// Hard cap on a single incoming JSON-RPC line over stdio (256 KiB).
pub const MAX_MCP_LINE_BYTES: usize = 256 * 1024;
/// Default page size for list/log endpoints.
pub const DEFAULT_LIMIT: usize = 10;
/// Maximum page size allowed for list/log endpoints.
pub const MAX_LIMIT: usize = 50;

pub const ERR_PARSE: i64 = -32_700;
pub const ERR_INVALID_REQUEST: i64 = -32_600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32_601;
pub const ERR_INVALID_PARAMS: i64 = -32_602;

pub const SUPPORTED_PROTOCOLS: &[&str] = &["2025-03-26", "2024-11-05"];
pub const DEFAULT_PROTOCOL: &str = "2025-03-26";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LineRead {
    Eof,
    Line(String),
    TooLong,
    InvalidUtf8,
}

/// Reads one newline-delimited UTF-8 line without ever buffering more than
/// `max_bytes` in memory. Oversized lines are drained to the next `\n` or EOF.
pub(crate) fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> std::io::Result<LineRead> {
    let mut buf = Vec::new();
    let mut overflow = false;
    let mut saw_any = false;

    loop {
        let chunk = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() {
            if !saw_any {
                return Ok(LineRead::Eof);
            }
            break;
        }
        saw_any = true;
        let newline_pos = chunk.iter().position(|&b| b == b'\n');
        let slice = match newline_pos {
            Some(pos) => &chunk[..pos],
            None => chunk,
        };
        if !overflow {
            if buf.len().saturating_add(slice.len()) > max_bytes {
                overflow = true;
                buf.clear();
            } else {
                buf.extend_from_slice(slice);
            }
        }
        let consume_len = match newline_pos {
            Some(pos) => pos + 1,
            None => chunk.len(),
        };
        reader.consume(consume_len);
        if newline_pos.is_some() {
            break;
        }
    }

    if overflow {
        return Ok(LineRead::TooLong);
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    match String::from_utf8(buf) {
        Ok(line) => Ok(LineRead::Line(line)),
        Err(_) => Ok(LineRead::InvalidUtf8),
    }
}

pub(crate) fn negotiate_protocol(requested: Option<&str>) -> &'static str {
    requested
        .and_then(|v| SUPPORTED_PROTOCOLS.iter().copied().find(|&p| p == v))
        .unwrap_or(DEFAULT_PROTOCOL)
}

pub(crate) fn ok_response(id: Value, result: Value) -> Value {
    let mut map = Map::with_capacity(3);
    map.insert("jsonrpc".into(), Value::String("2.0".into()));
    map.insert("id".into(), id);
    map.insert("result".into(), result);
    Value::Object(map)
}

pub(crate) fn err_response(id: Value, code: i64, message: &str) -> Value {
    let mut err = Map::with_capacity(2);
    err.insert("code".into(), json!(code));
    err.insert("message".into(), Value::String(sanitize_text(message)));
    let mut map = Map::with_capacity(3);
    map.insert("jsonrpc".into(), Value::String("2.0".into()));
    map.insert("id".into(), id);
    map.insert("error".into(), Value::Object(err));
    Value::Object(map)
}

pub(crate) enum ToolOutput {
    Json(Value),
    Image {
        meta: Value,
        mime_type: String,
        base64: String,
    },
}

pub(crate) fn tool_ok(payload: Value) -> Value {
    let compact = compact_value(payload);
    let text = serde_json::to_string(&compact).unwrap_or_else(|_| "{}".to_owned());
    json!({
        "content": [{ "type": "text", "text": text }]
    })
}

pub(crate) fn tool_ok_output(output: ToolOutput) -> Value {
    match output {
        ToolOutput::Json(payload) => tool_ok(payload),
        ToolOutput::Image {
            meta,
            mime_type,
            base64,
        } => {
            let compact = compact_value(meta);
            let text = serde_json::to_string(&compact).unwrap_or_else(|_| "{}".to_owned());
            json!({
                "content": [
                    { "type": "image", "data": base64, "mimeType": mime_type },
                    { "type": "text", "text": text }
                ]
            })
        }
    }
}

pub(crate) fn tool_err(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": sanitize_text(message) }],
        "isError": true,
    })
}

/// Strips `null` fields recursively from JSON objects so responses stay compact
/// and free of null bloat.
pub(crate) fn compact_value(value: Value) -> Value {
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
