//! Guest-side stdio MCP server (`host-tools-mcp` / `guest-agent mcp-tools`)
//! exposing enabled computer tools over `rmcp` (ADR 0038).
//!
//! Reads `/run/guest-agent/computer-tools.json` fresh on every `list_tools` and
//! `call_tool` so live toggles take effect immediately without restarting the
//! server. Tool calls run synchronously on the calling thread over `vsock:7003`
//! (reusing [`crate::host_build::ask`]), while `rmcp` owns the stdio JSON-RPC
//! framing on a single-threaded Tokio runtime.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "dispatched from main on Linux; unit-tested on all hosts")
)]

#[path = "mcp_tools_call.rs"]
mod call;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Result, anyhow};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ErrorData, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::{RequestContext, ServerInitializeError};
use rmcp::transport::Transport;
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{Peer, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

use crate::host_build_hook::read_enabled_tools;
#[cfg(target_os = "linux")]
use crate::host_build_hook::tools_state_path;

/// Symlink binary name under `/usr/local/bin`.
pub const MCP_BIN_NAME: &str = "host-tools-mcp";
/// Subcommand alternative (`guest-agent mcp-tools`).
pub const MCP_ARG: &str = "mcp-tools";
/// Built-in MCP tool asking the person to enable a tool not yet enabled.
pub const REQUEST_TOOL_NAME: &str = "request_computer_tool";

/// Hard cap on a single incoming JSON-RPC line over stdio (256 KiB).
const MAX_MCP_LINE_BYTES: usize = 256 * 1024;
/// Maximum queued tool calls while one call runs on `vsock:7003`.
const QUEUED_CALLS: usize = 8;
/// Maximum length of an MCP tool identifier.
const MAX_MCP_TOOL_NAME: usize = 64;
/// Poll interval for watching `computer-tools.json` live toggles.
const TOOLS_WATCH_INTERVAL: Duration = Duration::from_millis(500);

const INSTRUCTIONS: &str = "Run enabled tools from the computer this machine runs on against synced \
     projects under ~/work/<project>, or call request_computer_tool to ask the person to enable \
     another tool. Every run requires a synced project folder under ~/work/<project> and goes \
     through the computer's permission gate and sandbox; if no project is synced, ask the user \
     to attach one instead of guessing a project name.";

/// Returns `true` when `argv0` names `host-tools-mcp`.
pub fn is_invoked_as_mcp(argv0: &str) -> bool {
    Path::new(argv0)
        .file_name()
        .is_some_and(|name| name == MCP_BIN_NAME)
}

/// Environment for one stdio MCP server session (overridable in unit tests).
#[derive(Debug, Clone)]
pub struct McpEnv {
    pub tools_file: PathBuf,
    pub socket: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

impl McpEnv {
    /// Captures the guest process environment for production stdio serving.
    #[cfg(target_os = "linux")]
    pub fn from_process() -> Self {
        Self {
            tools_file: tools_state_path(),
            socket: None,
            cwd: std::env::current_dir().ok(),
            home: std::env::var_os("HOME").map(PathBuf::from),
        }
    }
}

/// Runs the guest computer-tools MCP server on process stdin/stdout until EOF.
#[cfg(target_os = "linux")]
pub fn serve_stdio() -> Result<()> {
    let (stdin, stdout) = rmcp::transport::stdio();
    serve_io(&McpEnv::from_process(), stdin, stdout)
}

/// Runs the MCP server over arbitrary async streams (stdin/stdout or test pipes).
pub fn serve_io<R, W>(env: &McpEnv, reader: R, writer: W) -> Result<()>
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    let transport = AsyncRwTransport::new_server(reader, writer).with_max_line_length(MAX_MCP_LINE_BYTES);
    let (calls, mut queue) = mpsc::channel(QUEUED_CALLS);
    let last_tools = Arc::new(Mutex::new(read_enabled_tools(&env.tools_file)));
    let server = ComputerToolsMcp {
        tools_file: env.tools_file.clone(),
        last_tools,
        calls,
    };
    let protocol = std::thread::spawn(move || run_protocol(server, transport));
    while let Some(req) = queue.blocking_recv() {
        if req.reply.is_closed() {
            continue;
        }
        let _ = req.reply.send(call::handle_call(env, &req.name, &req.args));
    }
    protocol
        .join()
        .map_err(|_| anyhow!("the computer-tools MCP protocol thread panicked"))?
}

fn run_protocol<T: Transport<RoleServer> + 'static>(server: ComputerToolsMcp, transport: T) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?;
    let tools_file = server.tools_file.clone();
    let last_tools = Arc::clone(&server.last_tools);
    let outcome = runtime.block_on(async {
        match server.serve(transport).await {
            Ok(running) => {
                let peer = running.peer().clone();
                let watcher = tokio::spawn(watch_tools_file(tools_file, last_tools, peer));
                let res = running.waiting().await;
                watcher.abort();
                res?;
                Ok(())
            }
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(e.into()),
        }
    });
    runtime.shutdown_background();
    outcome
}

async fn watch_tools_file(tools_file: PathBuf, last_tools: Arc<Mutex<Vec<String>>>, peer: Peer<RoleServer>) {
    let mut ticker = tokio::time::interval(TOOLS_WATCH_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker.tick().await;
    loop {
        ticker.tick().await;
        if !notify_if_changed(&tools_file, &last_tools, &peer).await {
            break;
        }
    }
}

async fn notify_if_changed(
    tools_file: &Path,
    last_tools: &Mutex<Vec<String>>,
    peer: &Peer<RoleServer>,
) -> bool {
    let current = read_enabled_tools(tools_file);
    let changed = {
        let mut guard = last_tools.lock().unwrap_or_else(PoisonError::into_inner);
        if *guard == current {
            false
        } else {
            *guard = current;
            true
        }
    };
    if changed {
        return peer.notify_tool_list_changed().await.is_ok();
    }
    true
}

#[derive(Debug)]
struct ToolCall {
    name: String,
    args: Map<String, Value>,
    reply: oneshot::Sender<Result<CallToolResult, ErrorData>>,
}

#[derive(Debug, Clone)]
struct ComputerToolsMcp {
    tools_file: PathBuf,
    last_tools: Arc<Mutex<Vec<String>>>,
    calls: mpsc::Sender<ToolCall>,
}

impl ServerHandler for ComputerToolsMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_tool_list_changed()
                .build(),
        )
        .with_server_info(Implementation::new(MCP_BIN_NAME, env!("CARGO_PKG_VERSION")))
        .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let enabled = read_enabled_tools(&self.tools_file);
        self.last_tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(&enabled);
        Ok(ListToolsResult::with_all_items(tool_definitions(&enabled)))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let is_enable = request.name.as_ref() == REQUEST_TOOL_NAME;
        let (reply, answer) = oneshot::channel();
        let call = ToolCall {
            name: request.name.into_owned(),
            args: request.arguments.unwrap_or_default(),
            reply,
        };
        let stopping = || ErrorData::internal_error("the MCP server is stopping", None);
        self.calls.send(call).await.map_err(|_| stopping())?;
        let result = answer.await.map_err(|_| stopping())??;
        if is_enable && result.is_error != Some(true) {
            let _ = notify_if_changed(&self.tools_file, &self.last_tools, &context.peer).await;
        }
        Ok(CallToolResponse::from(result))
    }
}

/// Maps sorted enabled program names to collision-free `(mcp_name, program_name)` pairs.
pub fn mcp_tool_entries(enabled: &[String]) -> Vec<(String, String)> {
    let mut used = HashSet::with_capacity(enabled.len() + 1);
    used.insert(REQUEST_TOOL_NAME.to_owned());
    let mut entries = Vec::with_capacity(enabled.len());
    for program in enabled {
        let base = sanitize_mcp_name(program);
        let mut candidate = base.clone();
        let mut suffix = 2usize;
        while !used.insert(candidate.clone()) {
            let tag = format!("_{suffix}");
            let max_base = MAX_MCP_TOOL_NAME.saturating_sub(tag.len());
            let mut shortened = base.clone();
            shortened.truncate(max_base);
            shortened.push_str(&tag);
            candidate = shortened;
            suffix += 1;
        }
        entries.push((candidate, program.clone()));
    }
    entries
}

fn sanitize_mcp_name(program: &str) -> String {
    let mut out = String::with_capacity(4 + program.len());
    out.push_str("run_");
    for ch in program.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out.truncate(MAX_MCP_TOOL_NAME);
    out
}

fn tool_definitions(enabled: &[String]) -> Vec<Tool> {
    let mut defs = Vec::with_capacity(enabled.len() + 1);
    for (mcp_name, program) in mcp_tool_entries(enabled) {
        let description =
            format!("Run enabled computer tool '{program}' on a synced project under ~/work/<project>.");
        let schema = object_schema(
            &[],
            json!({
                "project": { "type": "string", "description": "Synced project name under ~/work/<project>; inferred from cwd when omitted" },
                "args": { "type": "array", "items": { "type": "string" }, "description": "Arguments passed verbatim to the tool" },
                "cwd": { "type": "string", "description": "Subdirectory inside the project (or absolute path under ~/work/<project>)" }
            }),
        );
        defs.push(Tool::new(mcp_name, description, schema));
    }
    defs.push(Tool::new(
        REQUEST_TOOL_NAME,
        "Ask the person to enable a computer tool that is not currently enabled for this profile.",
        object_schema(
            &["name"],
            json!({
                "name": { "type": "string", "description": "Plain program name to request (e.g. blender, xcodebuild, swift)" }
            }),
        ),
    ));
    defs
}

fn object_schema(required: &[&str], properties: Value) -> Map<String, Value> {
    let mut schema = Map::with_capacity(4);
    schema.insert("type".into(), Value::String("object".into()));
    schema.insert("required".into(), json!(required));
    schema.insert("properties".into(), properties);
    schema.insert("additionalProperties".into(), Value::Bool(false));
    schema
}

#[cfg(test)]
#[path = "mcp_tools_tests.rs"]
mod tests;
