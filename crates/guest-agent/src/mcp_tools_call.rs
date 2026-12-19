//! Tool call dispatch, project/cwd resolution, and output sanitization for [`super`].

use std::path::{Component, Path};

use anclav_domain::redact;
use anclav_guest_protocol::host_build::{HostBuildRun, HostBuildWireRequest, HostBuildWireResponse};
use anyhow::{Result, anyhow, bail};
use rmcp::model::{CallToolResult, ContentBlock, ErrorData};
use serde_json::{Map, Value, json};

use crate::host_build::{ask, wire_error_message};
use crate::host_build_hook::read_enabled_tools;
use crate::host_build_project::{infer_project_and_cwd, validate_project_arg};

use super::{McpEnv, REQUEST_TOOL_NAME, mcp_tool_entries};

/// Maximum UTF-8 bytes kept for each of `stdout` and `stderr` in one MCP tool reply.
const MAX_MCP_OUTPUT_BYTES: usize = 64 * 1024;
/// Maximum characters of an unknown tool name reflected back in an error message.
const MAX_ERROR_NAME_CHARS: usize = 64;

pub(super) fn handle_call(
    env: &McpEnv,
    name: &str,
    args: &Map<String, Value>,
) -> Result<CallToolResult, ErrorData> {
    if name == REQUEST_TOOL_NAME {
        return Ok(handle_request_enable(env, args));
    }
    let enabled = read_enabled_tools(&env.tools_file);
    let entries = mcp_tool_entries(&enabled);
    let Some((_, program)) = entries
        .iter()
        .find(|(mcp_name, _)| mcp_name == name)
        .or_else(|| entries.iter().find(|(_, prog)| prog == name))
        .cloned()
    else {
        let shown: String = name.chars().take(MAX_ERROR_NAME_CHARS).collect();
        let msg = sanitize_line(&format!(
            "tool '{shown}' is not enabled; call {REQUEST_TOOL_NAME} to ask the person to enable it"
        ));
        return Err(ErrorData::invalid_params(msg, None));
    };
    Ok(handle_run(env, program, args))
}

fn handle_request_enable(env: &McpEnv, args: &Map<String, Value>) -> CallToolResult {
    let name = match req_str(args, "name") {
        Ok(name) => name,
        Err(err) => return tool_err(&err.to_string()),
    };
    if !anclav_guest_protocol::is_program_name(name) {
        return tool_err("invalid tool name: must be a plain program name");
    }
    let req = HostBuildWireRequest::RequestEnable {
        name: name.to_owned(),
    };
    match ask(env.socket.as_deref(), &req) {
        Ok(HostBuildWireResponse::EnableResult { enabled, reason }) => {
            let mut payload = json!({ "enabled": enabled, "tool": name });
            if let Some(reason) = reason
                && let Some(obj) = payload.as_object_mut()
            {
                obj.insert("reason".into(), Value::String(sanitize_line(&reason)));
            }
            json_result(&payload, !enabled)
        }
        Ok(HostBuildWireResponse::Denied { reason }) => tool_err(&format!("denied: {reason}")),
        Ok(HostBuildWireResponse::Refused { reason }) => tool_err(&format!("refused: {reason}")),
        Ok(HostBuildWireResponse::Completed { .. }) => {
            tool_err("unexpected response from computer tools bridge")
        }
        Err(err) => tool_err(wire_error_message(&err)),
    }
}

fn handle_run(env: &McpEnv, program: String, args: &Map<String, Value>) -> CallToolResult {
    let explicit_project = match opt_str(args, "project") {
        Ok(val) => val,
        Err(err) => return tool_err(&err.to_string()),
    };
    let cwd_arg = match opt_str(args, "cwd") {
        Ok(val) => val,
        Err(err) => return tool_err(&err.to_string()),
    };
    let run_args = match opt_str_vec(args, "args") {
        Ok(val) => val,
        Err(err) => return tool_err(&err.to_string()),
    };
    let (project, cwd_rel) =
        match resolve_project_and_cwd(explicit_project, cwd_arg, env.cwd.as_deref(), env.home.as_deref()) {
            Ok(pair) => pair,
            Err(err) => return tool_err(&err.to_string()),
        };
    let req = HostBuildWireRequest::Run(HostBuildRun {
        project,
        program,
        args: run_args,
        cwd_rel,
    });
    match ask(env.socket.as_deref(), &req) {
        Ok(HostBuildWireResponse::Completed {
            exit_code,
            timed_out,
            stdout,
            stderr,
            duration_ms,
        }) => {
            let clean_out = sanitize_output(&stdout);
            let clean_err = sanitize_output(&stderr);
            let (out_slice, out_clipped) = truncate_utf8(&clean_out, MAX_MCP_OUTPUT_BYTES);
            let (err_slice, err_clipped) = truncate_utf8(&clean_err, MAX_MCP_OUTPUT_BYTES);
            let mut payload = json!({
                "exit_code": exit_code,
                "timed_out": timed_out,
                "duration_ms": duration_ms,
                "stdout": out_slice,
                "stderr": err_slice,
            });
            if (out_clipped || err_clipped)
                && let Some(obj) = payload.as_object_mut()
            {
                obj.insert("truncated".into(), Value::Bool(true));
            }
            json_result(&payload, timed_out || exit_code != 0)
        }
        Ok(HostBuildWireResponse::Denied { reason }) => tool_err(&format!("denied: {reason}")),
        Ok(HostBuildWireResponse::Refused { reason }) => tool_err(&format!("refused: {reason}")),
        Ok(HostBuildWireResponse::EnableResult { .. }) => {
            tool_err("unexpected response from computer tools bridge")
        }
        Err(err) => tool_err(wire_error_message(&err)),
    }
}

fn resolve_project_and_cwd(
    explicit_project: Option<&str>,
    cwd_arg: Option<&str>,
    process_cwd: Option<&Path>,
    home: Option<&Path>,
) -> Result<(String, Option<String>)> {
    let explicit = match explicit_project {
        Some(p) => Some(validate_project_arg(p).map_err(|msg| anyhow!(msg))?),
        None => None,
    };
    if let Some(raw_cwd) = cwd_arg {
        let cwd_path = Path::new(raw_cwd);
        if cwd_path.is_absolute() {
            let Some((inferred, rel)) = home.and_then(|h| infer_project_and_cwd(cwd_path, h)) else {
                bail!("cwd must be inside ~/work/<project> or relative to the project root");
            };
            if let Some(proj) = explicit
                && proj != inferred
            {
                bail!("cwd belongs to project '{inferred}', not '{proj}'");
            }
            return Ok((inferred, rel));
        }
        let rel = normalize_rel_cwd(cwd_path)?;
        let project = match explicit {
            Some(p) => p,
            None => process_cwd
                .and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)))
                .map(|(p, _)| p)
                .ok_or_else(|| anyhow!("specify 'project' or run inside ~/work/<project>"))?,
        };
        return Ok((project, rel));
    }
    match explicit {
        Some(p) => Ok((p, None)),
        None => process_cwd
            .and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)))
            .ok_or_else(|| anyhow!("specify 'project' or run inside ~/work/<project>")),
    }
}

pub(super) fn normalize_rel_cwd(path: &Path) -> Result<Option<String>> {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => {
                let text = seg.to_str().ok_or_else(|| anyhow!("cwd must be valid UTF-8"))?;
                if text.contains(['\\', '\0']) {
                    bail!("invalid cwd segment");
                }
                parts.push(text);
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("cwd must not escape the project root");
            }
        }
    }
    Ok((!parts.is_empty()).then(|| parts.join("/")))
}

fn json_result(payload: &Value, is_error: bool) -> CallToolResult {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_owned());
    if is_error {
        CallToolResult::error(vec![ContentBlock::text(text)])
    } else {
        CallToolResult::success(vec![ContentBlock::text(text)])
    }
}

fn tool_err(message: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(sanitize_line(message))])
}

fn sanitize_line(text: &str) -> String {
    redact(text)
        .chars()
        .map(|c| {
            if c.is_control() || is_bidi_or_bom(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn sanitize_output(text: &str) -> String {
    redact(text)
        .chars()
        .filter(|&c| !is_bidi_or_bom(c) && (!c.is_control() || matches!(c, '\n' | '\r' | '\t')))
        .collect()
}

fn truncate_utf8(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

const fn is_bidi_or_bom(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )
}

fn req_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str> {
    match args.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.as_str()),
        Some(Value::String(_)) => bail!("'{key}' must not be empty"),
        Some(_) => bail!("'{key}' must be a string"),
        None => bail!("missing required parameter '{key}'"),
    }
}

fn opt_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => bail!("'{key}' must be a string"),
    }
}

fn opt_str_vec(args: &Map<String, Value>, key: &str) -> Result<Vec<String>> {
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
