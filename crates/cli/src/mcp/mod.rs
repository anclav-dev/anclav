//! Host-side MCP server (`anclav mcp`) over stdio, on the official MCP SDK (rmcp).
//! Strictly opt-in (`settings.mcp_enabled`), never exposed inside guest VMs,
//! never leaks secrets, and never performs destructive deletions.
//!
//! The shape any MCP server of ours follows: rmcp owns the protocol (framing,
//! lifecycle, version negotiation) and runs a `ServerHandler` (`server.rs`) on a
//! small runtime of its own thread, over its line transport with a bounded line
//! length; the tools run synchronously where their state lives (here the calling
//! thread, which owns the context), one at a time, fed by a channel.

mod browser_guard;
mod browser_lease;
mod browser_target;
mod handlers_browser;
mod handlers_net;
mod handlers_profiles;
mod handlers_system;
mod own_exe;
mod payload;
mod server;
mod tools;

#[cfg(test)]
mod test_client;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_browser;
#[cfg(test)]
mod tests_host_reach;
#[cfg(test)]
mod tests_lists;
#[cfg(test)]
mod tests_protocol;
#[cfg(test)]
mod tests_security;
#[cfg(test)]
mod tests_ssh_exit;
#[cfg(test)]
mod tests_untrusted;

use anclav_vmm_client::agent_browser::RfbSessionPool;
use anyhow::{Result, anyhow};
use rmcp::model::CallToolResult;
use rmcp::service::ServerInitializeError;
use rmcp::transport::Transport;
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{RoleServer, ServiceExt};
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

use crate::ctx::Ctx;
use own_exe::{OwnExe, StopsWhenReplaced};
use payload::{ToolOutput, tool_err, tool_result};
use server::{AnclavMcp, QUEUED_CALLS};

const DISABLED_MSG: &str = "MCP server is disabled in anclav Settings → Integrations → MCP. Enable it first.";

/// Hard cap on a single incoming message (one line over stdio): 256 KiB.
const MAX_MCP_LINE_BYTES: usize = 256 * 1024;

/// Runs the host-side MCP server on process stdin/stdout until the client leaves.
pub fn serve_stdio(ctx: &Ctx) -> Result<()> {
    let (stdin, stdout) = rmcp::transport::stdio();
    serve_io(ctx, stdin, stdout, OwnExe::now())
}

fn serve_io<R, W>(ctx: &Ctx, reader: R, writer: W, own: OwnExe) -> Result<()>
where
    R: AsyncRead + Send + Unpin + 'static,
    W: AsyncWrite + Send + Unpin + 'static,
{
    let lines = AsyncRwTransport::new_server(reader, writer).with_max_line_length(MAX_MCP_LINE_BYTES);
    let transport = StopsWhenReplaced::new(lines, own);
    let (calls, mut queue) = mpsc::channel(QUEUED_CALLS);
    let protocol = std::thread::spawn(move || run_protocol(AnclavMcp::new(calls), transport));
    // Ends once the protocol thread is done with the server and its last call.
    let mut pool = RfbSessionPool::new();
    while let Some(call) = queue.blocking_recv() {
        // Cancelled by the client, or left from a session that ended: not run.
        if call.reply.is_closed() {
            continue;
        }
        // The caller may have gone meanwhile; the result then has nobody to go to.
        let _ = call.reply.send(run_tool(ctx, &mut pool, &call.name, &call.args));
    }
    protocol
        .join()
        .map_err(|_| anyhow!("the MCP protocol thread panicked"))?
}

fn run_protocol<T: Transport<RoleServer> + 'static>(server: AnclavMcp, transport: T) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let outcome = runtime.block_on(async {
        match server.serve(transport).await {
            Ok(running) => {
                running.waiting().await?;
                Ok(())
            }
            // The client left before the session started.
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(e.into()),
        }
    });
    // A read of stdin cannot be cancelled: it is left to end with the process.
    runtime.shutdown_background();
    outcome
}

fn run_tool(ctx: &Ctx, pool: &mut RfbSessionPool, name: &str, args: &Map<String, Value>) -> CallToolResult {
    let enabled = ctx.settings.load().is_ok_and(|s| s.mcp_enabled);
    if !enabled {
        return tool_err(DISABLED_MSG);
    }
    match dispatch_tool(ctx, pool, name, args) {
        Ok(output) => tool_result(output),
        Err(err) => tool_err(&err.to_string()),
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
