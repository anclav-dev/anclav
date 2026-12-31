#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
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

use super::{SERVER_NAME, remove_direct_mcp_wiring, sync_direct_mcp_wiring_in};
use crate::direct_mcp::{McpEnv, REQUEST_TOOL_NAME, serve_io};
use crate::direct_tools::{
    COMPUTER_TOOLS_FILE, HOST_BUILD_PATH_FILE, HOST_TOOLS_MCP_BIN_NAME, LOCAL_BIN_REL,
};

fn serve_bridge(
    sock: &Path,
    responses: Vec<HostBuildWireResponse>,
) -> thread::JoinHandle<Vec<HostBuildWireRequest>> {
    let listener = UnixListener::bind(sock).unwrap();
    thread::spawn(move || {
        let mut received = Vec::new();
        for resp in responses {
            let (mut conn, _) = listener.accept().unwrap();
            received.push(read_frame(&mut conn, MAX_REQUEST_BYTES).unwrap());
            write_frame(&mut conn, &resp, MAX_RESPONSE_BYTES).unwrap();
        }
        received
    })
}

#[test]
fn direct_mcp_serves_live_tools_list_and_forwards_calls_over_bridge() {
    let tmp = TempDir::new().unwrap();
    let run = tmp.path().join("run");
    let home = tmp.path().join("home");
    let cwd = home.join("work/app");
    fs::create_dir_all(&run).unwrap();
    fs::create_dir_all(&cwd).unwrap();
    fs::write(run.join(COMPUTER_TOOLS_FILE), br#"["swift"]"#).unwrap();
    let sock = run.join("host-build-1.sock");
    fs::write(run.join(HOST_BUILD_PATH_FILE), format!("{}\n", sock.display())).unwrap();

    let server = serve_bridge(
        &sock,
        vec![
            HostBuildWireResponse::Completed {
                exit_code: 0,
                timed_out: false,
                stdout: "built\n".into(),
                stderr: String::new(),
                duration_ms: 42,
            },
            HostBuildWireResponse::EnableResult {
                enabled: true,
                reason: None,
            },
        ],
    );

    let env = McpEnv {
        run_dir: run,
        cwd: Some(cwd),
        home: Some(home),
    };
    let msgs = [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_swift","arguments":{"args":["--version"]}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":REQUEST_TOOL_NAME,"arguments":{"name":"blender"}}}),
    ];
    let mut input = Vec::new();
    for m in &msgs {
        input.extend_from_slice(&serde_json::to_vec(m).unwrap());
        input.push(b'\n');
    }
    let (mut to_srv, srv_in) = tokio::io::duplex(256 * 1024);
    let (srv_out, from_srv) = tokio::io::duplex(256 * 1024);
    let client = thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async move {
            to_srv.write_all(&input).await.unwrap();
            let mut lines = BufReader::new(from_srv).lines();
            let mut replies = Vec::new();
            while replies.len() < 4 {
                let Some(line) = lines.next_line().await.unwrap() else {
                    break;
                };
                replies.push(serde_json::from_str::<Value>(&line).unwrap());
            }
            drop(to_srv);
            replies
        })
    });
    serve_io(&env, srv_in, srv_out).unwrap();
    let replies = client.join().unwrap();

    let list = replies.iter().find(|r| r["id"] == 1).unwrap()["result"]["tools"]
        .as_array()
        .unwrap();
    let names: Vec<&str> = list.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["run_swift", REQUEST_TOOL_NAME]);

    let run_res = &replies.iter().find(|r| r["id"] == 2).unwrap()["result"];
    assert_eq!(run_res["isError"], Value::Bool(false));
    let req_res = &replies.iter().find(|r| r["id"] == 3).unwrap()["result"];
    assert_eq!(req_res["isError"], Value::Bool(false));
    assert_eq!(
        server.join().unwrap(),
        vec![
            HostBuildWireRequest::Run(HostBuildRun {
                project: "app".into(),
                program: "swift".into(),
                args: vec!["--version".into()],
                cwd_rel: None,
            }),
            HostBuildWireRequest::RequestEnable {
                name: "blender".into(),
            },
        ]
    );
}

#[test]
fn direct_mcp_wiring_preserves_user_configs_skips_uninstalled_and_cleans_up() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();

    // Fresh home with no installed harnesses: enabling creates nothing.
    sync_direct_mcp_wiring_in(&home, true, &[]).unwrap();
    assert!(!home.join(".claude.json").exists());
    assert!(!home.join(".codex/config.toml").exists());
    assert!(!home.join(".config/opencode/opencode.json").exists());
    assert!(!home.join(".kimi-code/config.toml").exists());

    // Existing configs & Claude slot dir with unrelated user settings.
    fs::write(
        home.join(".claude.json"),
        r#"{"mcpServers":{"other":{"command":"npx"}},"theme":"dark"}"#,
    )
    .unwrap();
    let slot = home.join(".config/claude-accounts/work");
    fs::create_dir_all(&slot).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    fs::write(
        home.join(".codex/config.toml"),
        "# keep comment\nmodel = \"o3\"\n",
    )
    .unwrap();
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    fs::write(
        home.join(".config/opencode/opencode.json"),
        r#"{"$schema":"https://opencode.ai/config.json","providers":{"x":{}}}"#,
    )
    .unwrap();
    fs::create_dir_all(home.join(".local/bin")).unwrap();
    fs::write(home.join(".local/bin/kimi"), "#!/bin/sh\n").unwrap();

    sync_direct_mcp_wiring_in(&home, true, &[]).unwrap();
    let expected_cmd = home
        .join(LOCAL_BIN_REL)
        .join(HOST_TOOLS_MCP_BIN_NAME)
        .to_string_lossy()
        .into_owned();

    let claude: Value = serde_json::from_slice(&fs::read(home.join(".claude.json")).unwrap()).unwrap();
    assert_eq!(claude["theme"], "dark");
    assert_eq!(claude["mcpServers"]["other"]["command"], "npx");
    assert_eq!(claude["mcpServers"][SERVER_NAME]["command"], expected_cmd);
    assert!(
        fs::read_to_string(slot.join(".claude.json"))
            .unwrap()
            .contains(&expected_cmd)
    );

    let codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(
        codex.contains("# keep comment") && codex.contains(&expected_cmd),
        "{codex}"
    );
    let opencode: Value =
        serde_json::from_slice(&fs::read(home.join(".config/opencode/opencode.json")).unwrap()).unwrap();
    assert_eq!(opencode["mcp"][SERVER_NAME]["command"][0], expected_cmd);
    assert!(
        fs::read_to_string(home.join(".kimi-code/config.toml"))
            .unwrap()
            .contains(&expected_cmd)
    );

    // Removing deletes ONLY computer-tools and keeps all user entries & comments.
    remove_direct_mcp_wiring(&home);
    let claude_after: Value = serde_json::from_slice(&fs::read(home.join(".claude.json")).unwrap()).unwrap();
    assert_eq!(claude_after["theme"], "dark");
    assert_eq!(claude_after["mcpServers"]["other"]["command"], "npx");
    assert!(claude_after["mcpServers"].get(SERVER_NAME).is_none());
    assert!(
        !fs::read_to_string(slot.join(".claude.json"))
            .unwrap()
            .contains(SERVER_NAME)
    );
    let codex_after = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(codex_after.contains("# keep comment") && codex_after.contains("model = \"o3\""));
    assert!(!codex_after.contains(SERVER_NAME));
    let opencode_after: Value =
        serde_json::from_slice(&fs::read(home.join(".config/opencode/opencode.json")).unwrap()).unwrap();
    assert!(opencode_after.get("mcp").is_none());
    assert!(opencode_after["providers"].get("x").is_some());
    assert!(!home.join(".kimi-code/config.toml").exists());
}

#[test]
fn direct_mcp_wiring_detects_legacy_harness_directory() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir_all(home.join(anclav_domain::LEGACY_DIRECT_HARNESS_DIR).join("codex")).unwrap();

    sync_direct_mcp_wiring_in(&home, true, &[]).unwrap();

    let codex = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(codex.contains(SERVER_NAME), "{codex}");
    assert!(!home.join(".claude.json").exists());
    assert!(!home.join(".config/opencode/opencode.json").exists());
    assert!(!home.join(".kimi-code/config.toml").exists());
}

#[test]
fn direct_mcp_emits_tools_list_changed_when_computer_tools_file_updates() {
    let tmp = TempDir::new().unwrap();
    let run = tmp.path().join("run");
    let home = tmp.path().join("home");
    fs::create_dir_all(&run).unwrap();
    fs::create_dir_all(&home).unwrap();
    let tools_file = run.join(COMPUTER_TOOLS_FILE);
    fs::write(&tools_file, b"[]").unwrap();

    let env = McpEnv {
        run_dir: run,
        cwd: None,
        home: Some(home),
    };
    let (mut to_srv, srv_in) = tokio::io::duplex(64 * 1024);
    let (srv_out, from_srv) = tokio::io::duplex(64 * 1024);
    let client = thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        rt.block_on(async move {
            let init = [
                json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            ];
            for msg in &init {
                let mut line = serde_json::to_vec(msg).unwrap();
                line.push(b'\n');
                to_srv.write_all(&line).await.unwrap();
            }
            let mut lines = BufReader::new(from_srv).lines();
            let init_reply: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            assert_eq!(
                init_reply["result"]["capabilities"]["tools"]["listChanged"],
                Value::Bool(true)
            );
            // Simulate enabling `node` while the MCP server is already running.
            fs::write(&tools_file, br#"["node"]"#).unwrap();
            let notif_line = tokio::time::timeout(std::time::Duration::from_secs(3), lines.next_line())
                .await
                .expect("expected notifications/tools/list_changed")
                .unwrap()
                .unwrap();
            let notif: Value = serde_json::from_str(&notif_line).unwrap();
            assert_eq!(notif["method"], "notifications/tools/list_changed");

            let mut req = serde_json::to_vec(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})).unwrap();
            req.push(b'\n');
            to_srv.write_all(&req).await.unwrap();
            let list_reply: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            let names: Vec<&str> = list_reply["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap())
                .collect();
            assert_eq!(names, vec!["run_node", REQUEST_TOOL_NAME]);
            drop(to_srv);
        });
    });
    serve_io(&env, srv_in, srv_out).unwrap();
    client.join().unwrap();
}
