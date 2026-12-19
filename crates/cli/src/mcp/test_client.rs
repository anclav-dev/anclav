//! A test MCP client: drives the server over in-memory pipes the way a client
//! process drives `anclav mcp` over its stdin and stdout.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::own_exe::OwnExe;
use super::serve_io;
use crate::ctx::Ctx;

/// Room in each direction for all a test session sends or gets back.
const PIPE_BYTES: usize = 8 * 1024 * 1024;
/// Longest wait for one line from the server before the test fails.
const REPLY_WAIT: Duration = Duration::from_secs(60);

/// The protocol version a test client asks for unless a test asks for another.
pub(super) const CLIENT_VERSION: &str = "2025-11-25";

pub(super) fn initialize(id: u64, version: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "initialize",
        "params": {
            "protocolVersion": version,
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1" }
        }
    })
}

pub(super) fn initialized() -> Value {
    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
}

pub(super) fn line(message: &Value) -> Vec<u8> {
    serde_json::to_vec(message).unwrap()
}

/// The lines of a session that starts with the handshake, then `requests`.
pub(super) fn handshake_then(requests: &[Value]) -> Vec<Vec<u8>> {
    let mut lines = vec![line(&initialize(0, CLIENT_VERSION)), line(&initialized())];
    lines.extend(requests.iter().map(line));
    lines
}

/// Sends `lines`, waits for `replies` answers, then leaves (closes the server's
/// stdin); returns every line the server wrote until it closed its stdout.
pub(super) fn session(ctx: &Ctx, lines: &[Vec<u8>], replies: usize) -> Vec<Value> {
    session_with(ctx, lines, replies, OwnExe::at(None))
}

pub(super) fn session_with(ctx: &Ctx, lines: &[Vec<u8>], replies: usize, own: OwnExe) -> Vec<Value> {
    let mut input = Vec::new();
    for line in lines {
        input.extend_from_slice(line);
        input.push(b'\n');
    }
    let (mut to_server, server_in) = tokio::io::duplex(PIPE_BYTES);
    let (server_out, from_server) = tokio::io::duplex(PIPE_BYTES);
    let client = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async move {
            // A server that stopped reading early is what some tests check.
            to_server.write_all(&input).await.ok();
            let mut from_server = BufReader::new(from_server).lines();
            let mut got = Vec::new();
            while got.len() < replies {
                let next = tokio::time::timeout(REPLY_WAIT, from_server.next_line()).await;
                let Some(line) = next.expect("a reply in time").unwrap() else {
                    break;
                };
                got.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            drop(to_server);
            loop {
                let next = tokio::time::timeout(REPLY_WAIT, from_server.next_line()).await;
                let Some(line) = next.expect("the server stops once the client left").unwrap() else {
                    break;
                };
                got.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            got
        })
    });
    serve_io(ctx, server_in, server_out, own).unwrap();
    client.join().unwrap()
}

/// The answer to request `id`.
pub(super) fn reply(replies: &[Value], id: u64) -> &Value {
    replies
        .iter()
        .find(|r| r["id"] == id)
        .expect("a reply to every request")
}

/// One request in a session of its own, after the handshake: its answer.
pub(super) fn call(ctx: &Ctx, request: &Value) -> Value {
    let replies = session(ctx, &handshake_then(std::slice::from_ref(request)), 2);
    let id = request["id"].as_u64().unwrap();
    reply(&replies, id).clone()
}
