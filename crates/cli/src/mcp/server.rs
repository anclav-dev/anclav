//! What rmcp asks of an MCP server, answered for anclav: who we are, the tool
//! table, and tool calls handed to the thread that owns the context.

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ErrorData, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler};
use serde_json::{Map, Value};
use tokio::sync::{mpsc, oneshot};

use super::payload::sanitize_text;
use super::tools;

/// How many tool calls may wait for the context while one runs.
pub(super) const QUEUED_CALLS: usize = 16;

/// A tool call for the thread that owns the context; the answer goes back on `reply`.
#[derive(Debug)]
pub(super) struct ToolCall {
    pub(super) name: String,
    pub(super) args: Map<String, Value>,
    pub(super) reply: oneshot::Sender<CallToolResult>,
}

/// The MCP server: its handlers run on the protocol's runtime, the tools one at
/// a time, in the order the calls came, on the thread behind `calls`.
#[derive(Debug, Clone)]
pub(super) struct AnclavMcp {
    calls: mpsc::Sender<ToolCall>,
}

impl AnclavMcp {
    pub(super) fn new(calls: mpsc::Sender<ToolCall>) -> Self {
        Self { calls }
    }
}

impl ServerHandler for AnclavMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("anclav", env!("CARGO_PKG_VERSION")))
            .with_instructions(tools::INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools::definitions()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.as_ref();
        if !tools::is_known_tool(name) {
            let message = sanitize_text(&format!("unknown tool: {name}"));
            return Err(ErrorData::invalid_params(message, None));
        }
        let (reply, answer) = oneshot::channel();
        let call = ToolCall {
            name: name.to_owned(),
            args: request.arguments.unwrap_or_default(),
            reply,
        };
        let stopping = || ErrorData::internal_error("the MCP server is stopping", None);
        self.calls.send(call).await.map_err(|_| stopping())?;
        answer.await.map(CallToolResponse::from).map_err(|_| stopping())
    }
}
