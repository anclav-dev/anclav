//! The server as a client meets it on the wire: the handshake and the versions
//! it offers, bad and oversized input, and the end of a session.

use std::pin::Pin;
use std::task::{Context, Poll};

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};

use super::own_exe::{ERR_REPLACED, OwnExe, REPLACED_MSG};
use super::test_client::{
    CLIENT_VERSION, handshake_then, initialize, initialized, line, reply, session, session_with,
};
use super::tools::INSTRUCTIONS;
use super::{DISABLED_MSG, MAX_MCP_LINE_BYTES, serve_io};
use crate::ctx::Ctx;

const INVALID_REQUEST: i64 = -32_600;
const METHOD_NOT_FOUND: i64 = -32_601;
const INVALID_PARAMS: i64 = -32_602;

fn ping(id: u64) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "ping" })
}

#[test]
fn initialize_agrees_on_a_version_and_lists_the_compact_tools() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    for (asked, agreed) in [
        ("2025-11-25", "2025-11-25"),
        ("2025-06-18", "2025-06-18"),
        ("2025-03-26", "2025-03-26"),
        ("2024-11-05", "2024-11-05"),
        // Unknown, or past the handshake: the newest version that has one.
        ("2099-01-01", "2025-11-25"),
        ("2026-07-28", "2025-11-25"),
    ] {
        let init = session(&ctx, &[line(&initialize(1, asked))], 1).remove(0);
        assert_eq!(init["result"]["protocolVersion"], agreed, "{asked}");
        assert_eq!(init["result"]["serverInfo"]["name"], "anclav");
        assert_eq!(init["result"]["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
        assert!(init["result"]["capabilities"]["tools"].is_object());
    }

    let list = json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list" });
    let replies = session(&ctx, &handshake_then(&[ping(4), list]), 3);
    assert_eq!(replies.len(), 3, "a notification gets no reply: {replies:?}");
    assert_eq!(reply(&replies, 4)["result"], json!({}));
    let list = &reply(&replies, 5)["result"];
    let names: Vec<&str> = list["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "profiles", "network", "modules", "folders", "servers", "system", "browser"
        ]
    );
    let schema_bytes = serde_json::to_string(list).unwrap().len();
    assert!(
        schema_bytes < 6000,
        "tools/list schema must stay compact (< 6000 bytes), got {schema_bytes}"
    );
}

#[test]
fn the_newest_protocol_is_offered_and_served_without_a_handshake() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {}
    });
    let discover = json!({
        "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": meta }
    });
    let call = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "_meta": meta, "name": "system", "arguments": { "action": "status" } }
    });
    let replies = session(&ctx, &[line(&discover), line(&call)], 2);
    let found = &reply(&replies, 1)["result"];
    for version in [
        "2024-11-05",
        "2025-03-26",
        "2025-06-18",
        "2025-11-25",
        "2026-07-28",
    ] {
        assert!(
            found["supportedVersions"]
                .as_array()
                .unwrap()
                .contains(&json!(version)),
            "{version}: {found}"
        );
    }
    assert_eq!(found["instructions"], INSTRUCTIONS);
    let refused = &reply(&replies, 2)["result"];
    assert_eq!(refused["isError"], true);
    assert_eq!(refused["content"][0]["text"], DISABLED_MSG);
}

#[test]
fn bad_requests_are_refused_and_the_session_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut lines = handshake_then(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "nope/foo" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "rm_all" } }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": "bad" }),
    ]);
    // Not JSON, or not UTF-8: no id to answer, so nothing is said.
    lines.push(b"{not-json".to_vec());
    lines.push(vec![0xff, 0xfe]);
    lines.push(line(&ping(7)));
    let replies = session(&ctx, &lines, 5);
    assert_eq!(replies.len(), 5, "{replies:?}");
    assert_eq!(reply(&replies, 1)["error"]["code"], METHOD_NOT_FOUND);
    assert_eq!(reply(&replies, 2)["error"]["code"], INVALID_PARAMS);
    let bad_params = replies
        .iter()
        .find(|r| r["id"] == 3 || (r["id"].is_null() && r.get("error").is_some()))
        .unwrap();
    let code = bad_params["error"]["code"].as_i64().unwrap();
    assert!(code == INVALID_REQUEST || code == INVALID_PARAMS, "{bad_params}");
    assert!(bad_params.get("result").is_none());
    assert_eq!(reply(&replies, 7)["result"], json!({}));
}

#[test]
fn an_oversized_message_is_never_read_whole_and_the_session_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut lines = handshake_then(&[]);
    lines.push(vec![b'a'; MAX_MCP_LINE_BYTES + 128]);
    let pad = "a".repeat(MAX_MCP_LINE_BYTES);
    lines.push(line(
        &json!({ "jsonrpc": "2.0", "id": 8, "method": "ping", "params": { "pad": pad } }),
    ));
    lines.push(line(&ping(9)));
    let replies = session(&ctx, &lines, 3);
    assert_eq!(replies.len(), 3, "{replies:?}");
    assert_eq!(reply(&replies, 8)["error"]["code"], INVALID_REQUEST);
    assert_eq!(reply(&replies, 9)["result"], json!({}));
}

#[test]
fn a_replaced_executable_answers_the_next_request_and_ends_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let exe = dir.path().join("anclav");
    std::fs::write(&exe, "old").unwrap();
    let own = OwnExe::at(Some(exe.clone()));
    let new = dir.path().join("anclav.new");
    std::fs::write(&new, "new").unwrap();
    std::fs::rename(&new, &exe).unwrap();

    let lines = [
        line(&initialize(1, CLIENT_VERSION)),
        line(&initialized()),
        line(&ping(2)),
    ];
    let replies = session_with(&ctx, &lines, 1, own);
    assert_eq!(replies.len(), 1, "nothing after the refusal: {replies:?}");
    assert_eq!(replies[0]["id"], 1);
    assert_eq!(replies[0]["error"]["code"], ERR_REPLACED.0);
    assert_eq!(replies[0]["error"]["message"], REPLACED_MSG);
}

/// Gives the client's bytes, then fails as a broken stdin does.
struct BreaksAfter(Vec<u8>);

impl AsyncRead for BreaksAfter {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.0.is_empty() {
            return Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "stdin broken",
            )));
        }
        let n = buf.remaining().min(self.0.len());
        buf.put_slice(&self.0[..n]);
        self.0.drain(..n);
        Poll::Ready(Ok(()))
    }
}

#[test]
fn a_broken_stdin_ends_the_session_after_answering_what_came() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    let mut input = Vec::new();
    for message in handshake_then(&[ping(11)]) {
        input.extend_from_slice(&message);
        input.push(b'\n');
    }
    let (server_out, mut from_server) = tokio::io::duplex(1024 * 1024);
    serve_io(&ctx, BreaksAfter(input), server_out, OwnExe::at(None)).unwrap();
    let mut out = String::new();
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(from_server.read_to_string(&mut out))
        .unwrap();
    assert!(out.contains("\"id\":11"), "{out}");
}
