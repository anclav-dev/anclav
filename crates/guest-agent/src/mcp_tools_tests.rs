#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::net::UnixListener;
use std::path::Path;
use std::thread;

use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;

const CLIENT_VERSION: &str = "2025-11-25";

fn init_messages(requests: &[Value]) -> Vec<Vec<u8>> {
    let mut lines = vec![
        serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": 0,
            "method": "initialize",
            "params": {
                "protocolVersion": CLIENT_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "test-harness", "version": "1" }
            }
        }))
        .unwrap(),
        serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .unwrap(),
    ];
    lines.extend(requests.iter().map(|r| serde_json::to_vec(r).unwrap()));
    lines
}

fn run_session(env: &McpEnv, requests: &[Value]) -> Vec<Value> {
    let expected = 1 + requests.len();
    let mut input = Vec::new();
    for line in init_messages(requests) {
        input.extend_from_slice(&line);
        input.push(b'\n');
    }
    let (mut to_server, server_in) = tokio::io::duplex(1024 * 1024);
    let (server_out, from_server) = tokio::io::duplex(1024 * 1024);
    let client = thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async move {
            to_server.write_all(&input).await.unwrap();
            let mut lines = BufReader::new(from_server).lines();
            let mut replies = Vec::new();
            while replies.len() < expected {
                let Some(line) = lines.next_line().await.unwrap() else {
                    break;
                };
                replies.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            drop(to_server);
            while let Some(line) = lines.next_line().await.unwrap() {
                replies.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            replies
        })
    });
    serve_io(env, server_in, server_out).unwrap();
    client.join().unwrap()
}

fn reply_for(replies: &[Value], id: u64) -> &Value {
    replies.iter().find(|r| r["id"] == id).unwrap()
}

fn serve_vsock(
    sock: &Path,
    responses: Vec<HostBuildWireResponse>,
) -> thread::JoinHandle<Vec<HostBuildWireRequest>> {
    let listener = UnixListener::bind(sock).unwrap();
    thread::spawn(move || {
        let mut asked = Vec::new();
        for resp in responses {
            let (mut conn, _) = listener.accept().unwrap();
            asked.push(read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap());
            write_frame(&mut conn, &resp, MAX_RESPONSE_BYTES).unwrap();
        }
        asked
    })
}

#[test]
fn list_tools_reflects_live_enabled_list_and_request_computer_tool() {
    let tmp = TempDir::new().unwrap();
    let tools_file = tmp.path().join("computer-tools.json");
    std::fs::write(&tools_file, br#"["clang++","xcodebuild"]"#).unwrap();

    let env = McpEnv {
        tools_file: tools_file.clone(),
        socket: None,
        cwd: Some(PathBuf::from("/home/dev/work/web-shop")),
        home: Some(PathBuf::from("/home/dev")),
    };
    let replies = run_session(
        &env,
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })],
    );
    assert!(reply_for(&replies, 0)["result"]["capabilities"]["tools"]["listChanged"] == true);
    let tools = reply_for(&replies, 1)["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["run_clang__", "run_xcodebuild", REQUEST_TOOL_NAME]);

    // When toggled to empty, only request_computer_tool remains.
    std::fs::write(&tools_file, b"[]").unwrap();
    let replies = run_session(
        &env,
        &[json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })],
    );
    let tools = reply_for(&replies, 1)["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec![REQUEST_TOOL_NAME]);
}

#[test]
fn call_tool_runs_enabled_tool_and_requests_disabled_tool_over_bridge() {
    let tmp = TempDir::new().unwrap();
    let tools_file = tmp.path().join("computer-tools.json");
    std::fs::write(&tools_file, br#"["xcodebuild"]"#).unwrap();
    let sock = tmp.path().join("bridge.sock");
    let server = serve_vsock(
        &sock,
        vec![
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "Build Succeeded\n".into(),
                stderr: String::new(),
                duration_ms: 88,
            },
            HostBuildWireResponse::EnableResult {
                enabled: true,
                reason: None,
            },
        ],
    );

    let env = McpEnv {
        tools_file,
        socket: Some(sock),
        cwd: Some(PathBuf::from("/home/dev/work/web-shop")),
        home: Some(PathBuf::from("/home/dev")),
    };
    let replies = run_session(
        &env,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "run_xcodebuild",
                    "arguments": {
                        "args": ["-scheme", "App"],
                        "cwd": "ios"
                    }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": REQUEST_TOOL_NAME,
                    "arguments": { "name": "blender" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "run_blender",
                    "arguments": {}
                }
            }),
        ],
    );

    let run_reply = &reply_for(&replies, 1)["result"];
    assert_eq!(run_reply["isError"], Value::Bool(false));
    let body: Value = serde_json::from_str(run_reply["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["exit_code"], 0);
    assert_eq!(body["stdout"], "Build Succeeded\n");

    let req_reply = &reply_for(&replies, 2)["result"];
    assert_eq!(req_reply["isError"], Value::Bool(false));
    let req_body: Value = serde_json::from_str(req_reply["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(req_body["enabled"], Value::Bool(true));
    assert_eq!(req_body["tool"], "blender");

    // Disabled tool returns JSON-RPC invalid_params with a hint.
    let disabled_err = &reply_for(&replies, 3)["error"];
    assert!(
        disabled_err["message"]
            .as_str()
            .unwrap()
            .contains(REQUEST_TOOL_NAME)
    );

    let asked = server.join().unwrap();
    assert_eq!(
        asked,
        vec![
            HostBuildWireRequest::Run(HostBuildRun {
                project: "web-shop".into(),
                program: "xcodebuild".into(),
                args: vec!["-scheme".into(), "App".into()],
                cwd_rel: Some("ios".into()),
            }),
            HostBuildWireRequest::RequestEnable {
                name: "blender".into(),
            },
        ]
    );
}

#[test]
fn sanitized_mcp_names_disambiguate_collisions_and_reject_traversal() {
    let entries = mcp_tool_entries(&["foo.bar".into(), "foo_bar".into()]);
    assert_eq!(
        entries,
        vec![
            ("run_foo_bar".into(), "foo.bar".into()),
            ("run_foo_bar_2".into(), "foo_bar".into()),
        ]
    );
    assert!(is_invoked_as_mcp("/usr/local/bin/host-tools-mcp"));
    assert!(is_invoked_as_mcp("host-tools-mcp"));
    assert!(!MCP_BIN_NAME.contains("anclav") && !MCP_BIN_NAME.contains("enclave"));
    assert!(!is_invoked_as_mcp("/usr/local/bin/guest-agent"));
    assert!(call::normalize_rel_cwd(Path::new("../outside")).is_err());
    assert_eq!(
        call::normalize_rel_cwd(Path::new("./a/b")).unwrap(),
        Some("a/b".into())
    );
}

#[test]
fn call_tool_prefers_exact_mcp_name_over_raw_program_fallback() {
    let tmp = TempDir::new().unwrap();
    let tools_file = tmp.path().join("computer-tools.json");
    std::fs::write(&tools_file, br#"["run_z","z"]"#).unwrap();
    let sock = tmp.path().join("bridge.sock");
    let server = serve_vsock(
        &sock,
        vec![
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "from z\n".into(),
                stderr: String::new(),
                duration_ms: 1,
            },
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "from run_z\n".into(),
                stderr: String::new(),
                duration_ms: 1,
            },
        ],
    );
    let env = McpEnv {
        tools_file,
        socket: Some(sock),
        cwd: Some(PathBuf::from("/home/dev/work/app")),
        home: Some(PathBuf::from("/home/dev")),
    };
    let _ = run_session(
        &env,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "run_z", "arguments": {} }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "run_run_z", "arguments": {} }
            }),
        ],
    );
    let asked = server.join().unwrap();
    assert_eq!(
        asked,
        vec![
            HostBuildWireRequest::Run(HostBuildRun {
                project: "app".into(),
                program: "z".into(),
                args: vec![],
                cwd_rel: None,
            }),
            HostBuildWireRequest::Run(HostBuildRun {
                project: "app".into(),
                program: "run_z".into(),
                args: vec![],
                cwd_rel: None,
            }),
        ]
    );
}

#[test]
fn absolute_cwd_rejects_backslash_and_nul_and_output_and_error_names_are_bounded() {
    let tmp = TempDir::new().unwrap();
    let tools_file = tmp.path().join("computer-tools.json");
    std::fs::write(&tools_file, br#"["swift"]"#).unwrap();
    let sock = tmp.path().join("bridge.sock");
    // Multi-byte UTF-8 character ('é' = 2 bytes) straddling the 64 KiB boundary.
    let huge_stdout = format!("{}é{}", "a".repeat(65_535), "b".repeat(1024));
    let server = serve_vsock(
        &sock,
        vec![HostBuildWireResponse::Completed {
            exit_code: 0,
            timed_out: false,
            stdout: huge_stdout,
            stderr: String::new(),
            duration_ms: 10,
        }],
    );
    let env = McpEnv {
        tools_file,
        socket: Some(sock),
        cwd: Some(PathBuf::from("/home/dev/work/web-shop")),
        home: Some(PathBuf::from("/home/dev")),
    };
    let huge_unknown = "x".repeat(200);
    let replies = run_session(
        &env,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "run_swift",
                    "arguments": { "cwd": "/home/dev/work/web-shop/sub\\evil" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "run_swift",
                    "arguments": { "cwd": "/home/dev/work/web-shop/sub\u{0000}evil" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "run_swift", "arguments": {} }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": huge_unknown, "arguments": {} }
            }),
        ],
    );

    assert_eq!(reply_for(&replies, 1)["result"]["isError"], Value::Bool(true));
    assert_eq!(reply_for(&replies, 2)["result"]["isError"], Value::Bool(true));

    let out_reply = &reply_for(&replies, 3)["result"];
    assert_eq!(out_reply["isError"], Value::Bool(false));
    let body: Value = serde_json::from_str(out_reply["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["truncated"], Value::Bool(true));
    let out_str = body["stdout"].as_str().unwrap();
    assert_eq!(out_str.len(), 65_535, "clipped cleanly before 2-byte UTF-8 char");

    let err_msg = reply_for(&replies, 4)["error"]["message"].as_str().unwrap();
    assert!(
        !err_msg.contains(&"x".repeat(65)),
        "unknown tool name must be capped: {err_msg}"
    );
    assert_eq!(
        server.join().unwrap().len(),
        1,
        "rejected cwds never hit the bridge"
    );
}
