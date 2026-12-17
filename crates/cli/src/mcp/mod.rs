//! Host-side MCP server (`anclav mcp`) over stdio (newline-delimited JSON-RPC 2.0).
//! Strictly opt-in (`settings.mcp_enabled`), never exposed inside guest VMs,
//! never leaks secrets, and never performs destructive deletions.

mod browser_guard;
mod browser_lease;
mod browser_target;
mod handlers_browser;
mod handlers_net;
mod handlers_profiles;
mod handlers_system;
mod own_exe;
mod protocol;
mod tools;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_browser;
#[cfg(test)]
mod tests_host_reach;
#[cfg(test)]
mod tests_lists;
#[cfg(test)]
mod tests_security;
#[cfg(test)]
mod tests_ssh_exit;
#[cfg(test)]
mod tests_untrusted;

use std::io::{BufRead, Write};

use anclav_vmm_client::agent_browser::RfbSessionPool;
use anyhow::Result;
use serde_json::{Map, Value, json};

use crate::ctx::Ctx;
use protocol::{
    ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE, LineRead, MAX_MCP_LINE_BYTES,
    ToolOutput, err_response, negotiate_protocol, ok_response, read_bounded_line, tool_err, tool_ok_output,
};

const DISABLED_MSG: &str = "MCP server is disabled in anclav Settings → Integrations → MCP. Enable it first.";

/// Runs the host-side MCP server on process stdin/stdout until EOF.
pub fn serve_stdio(ctx: &Ctx) -> Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    serve_io(ctx, stdin.lock(), stdout.lock())
}

pub(crate) fn serve_io<R: BufRead, W: Write>(ctx: &Ctx, mut reader: R, mut writer: W) -> Result<()> {
    let mut rfb_pool = RfbSessionPool::new();
    let own = own_exe::OwnExe::now();
    loop {
        let line = match read_bounded_line(&mut reader, MAX_MCP_LINE_BYTES) {
            Ok(LineRead::Eof) => break,
            Ok(LineRead::TooLong) => {
                let msg = format!("message exceeds {MAX_MCP_LINE_BYTES} byte limit");
                write_json_line(&mut writer, &err_response(Value::Null, ERR_INVALID_REQUEST, &msg))?;
                continue;
            }
            Ok(LineRead::Line(line)) => line,
            Ok(LineRead::InvalidUtf8) => {
                write_json_line(
                    &mut writer,
                    &err_response(Value::Null, ERR_PARSE, "invalid UTF-8 input"),
                )?;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if line.trim().is_empty() {
            continue;
        }
        if own.replaced() {
            let id = serde_json::from_str::<Value>(&line)
                .ok()
                .and_then(|v| v.get("id").cloned())
                .unwrap_or(Value::Null);
            write_json_line(
                &mut writer,
                &err_response(id, own_exe::ERR_REPLACED, own_exe::REPLACED_MSG),
            )?;
            break;
        }
        if let Some(resp) = handle_line_with_pool(ctx, &mut rfb_pool, &line) {
            write_json_line(&mut writer, &resp)?;
        }
    }
    Ok(())
}

fn write_json_line<W: Write>(writer: &mut W, value: &Value) -> Result<()> {
    let encoded = serde_json::to_string(value)?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn handle_line(ctx: &Ctx, line: &str) -> Option<Value> {
    let mut pool = RfbSessionPool::new();
    handle_line_with_pool(ctx, &mut pool, line)
}

pub(crate) fn handle_line_with_pool(ctx: &Ctx, pool: &mut RfbSessionPool, line: &str) -> Option<Value> {
    let value: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Some(err_response(Value::Null, ERR_PARSE, "parse error")),
    };
    let Some(obj) = value.as_object() else {
        return Some(err_response(
            Value::Null,
            ERR_INVALID_REQUEST,
            "request must be an object",
        ));
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        let id = obj.get("id").cloned().unwrap_or(Value::Null);
        return Some(err_response(id, ERR_INVALID_REQUEST, "jsonrpc must be '2.0'"));
    }
    let id = obj.get("id").cloned();
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(err_response(
            id.unwrap_or(Value::Null),
            ERR_INVALID_REQUEST,
            "missing method",
        ));
    };
    let params = obj.get("params");

    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => Some(handle_initialize(id, params)),
        "ping" => Some(ok_response(id, json!({}))),
        "tools/list" => Some(ok_response(id, json!({ "tools": tools::definitions() }))),
        "tools/call" => Some(handle_tools_call(ctx, pool, id, params)),
        _ => Some(err_response(
            id,
            ERR_METHOD_NOT_FOUND,
            &format!("method not found: {method}"),
        )),
    }
}

fn handle_initialize(id: Value, params: Option<&Value>) -> Value {
    let requested = params
        .and_then(Value::as_object)
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    let version = negotiate_protocol(requested);
    ok_response(
        id,
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "anclav",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "instructions": tools::INSTRUCTIONS,
        }),
    )
}

fn handle_tools_call(ctx: &Ctx, pool: &mut RfbSessionPool, id: Value, params: Option<&Value>) -> Value {
    let Some(obj) = params.and_then(Value::as_object) else {
        return err_response(id, ERR_INVALID_PARAMS, "params must be an object");
    };
    let Some(name) = obj.get("name").and_then(Value::as_str) else {
        return err_response(id, ERR_INVALID_PARAMS, "missing tool name");
    };
    if !tools::is_known_tool(name) {
        return err_response(id, ERR_INVALID_PARAMS, &format!("unknown tool: {name}"));
    }
    let args = match obj.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return err_response(id, ERR_INVALID_PARAMS, "arguments must be an object"),
    };

    let enabled = ctx.settings.load().is_ok_and(|s| s.mcp_enabled);
    if !enabled {
        return ok_response(id, tool_err(DISABLED_MSG));
    }

    let result = dispatch_tool(ctx, pool, name, &args);
    match result {
        Ok(output) => ok_response(id, tool_ok_output(output)),
        Err(err) => ok_response(id, tool_err(&err.to_string())),
    }
}

fn dispatch_tool(
    ctx: &Ctx,
    pool: &mut RfbSessionPool,
    name: &str,
    args: &Map<String, Value>,
) -> Result<ToolOutput> {
    match name {
        "profiles" => handlers_profiles::handle_profiles(ctx, args).map(ToolOutput::Json),
        "folders" => handlers_profiles::handle_folders(ctx, args).map(ToolOutput::Json),
        "servers" => handlers_system::handle_servers(ctx, args).map(ToolOutput::Json),
        "network" => handlers_net::handle_network(ctx, args).map(ToolOutput::Json),
        "modules" => handlers_system::handle_modules(ctx, args).map(ToolOutput::Json),
        "system" => handlers_system::handle_system(ctx, args).map(ToolOutput::Json),
        "browser" => handlers_browser::handle_browser(ctx, pool, args),
        other => anyhow::bail!("unknown tool: {other}"),
    }
}
