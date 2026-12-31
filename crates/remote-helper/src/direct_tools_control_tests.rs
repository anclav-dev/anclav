use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anclav_domain::HostBuildMode;
use anclav_vmm_protocol::{ControlRequest, ControlResponse, EnabledToolSpec};
use tempfile::TempDir;

use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::BrowserSleepTracker;
use crate::direct_daemon::{ControlCtx, DirectConfig, dispatch_control};
use crate::direct_files::DirectFiles;
use crate::direct_tools::{HOST_BUILD_PATH_FILE, HOST_TOOLS_BIN_REL, HOST_TOOLS_MCP_BIN_NAME, LOCAL_BIN_REL};

fn test_ctx(home: &Path, run_dir: &Path) -> ControlCtx {
    ControlCtx {
        stop: Arc::new(AtomicBool::new(false)),
        files: Arc::new(Mutex::new(DirectFiles::new(home.to_path_buf()))),
        browser: Arc::new(Mutex::new(DirectBrowser::new(
            home.to_path_buf(),
            run_dir.to_path_buf(),
        ))),
        browser_sleep: Arc::new(Mutex::new(BrowserSleepTracker::default())),
        cfg: Arc::new(Mutex::new(DirectConfig {
            profile_id: "p1".into(),
            ..DirectConfig::default()
        })),
        secrets: Arc::default(),
        home: home.to_path_buf(),
        run_dir: run_dir.to_path_buf(),
        id: "p1".into(),
        started: Instant::now(),
        proxy_port: 18080,
        processes: Arc::default(),
    }
}

#[test]
fn control_computer_tools_keeps_mcp_when_bridge_active_with_zero_tools() {
    let tmp = TempDir::new().unwrap();
    let (home, run_dir) = (tmp.path().join("home"), tmp.path().join("run"));
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    fs::write(run_dir.join(HOST_BUILD_PATH_FILE), "host-build-1.sock\n").unwrap();
    let ctx = test_ctx(&home, &run_dir);

    assert_eq!(
        dispatch_control(
            ControlRequest::ComputerTools {
                enabled_tools: Vec::new(),
                read_roots: Vec::new()
            },
            &ctx,
        ),
        ControlResponse::Ok
    );
    assert!(!home.join(HOST_TOOLS_BIN_REL).exists());
    assert!(home.join(LOCAL_BIN_REL).join(HOST_TOOLS_MCP_BIN_NAME).is_file());
    assert!(
        fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains("computer-tools")
    );

    let _ = fs::remove_file(run_dir.join(HOST_BUILD_PATH_FILE));
    assert!(matches!(
        dispatch_control(
            ControlRequest::HostBuildMode {
                mode: HostBuildMode::Off
            },
            &ctx
        ),
        ControlResponse::Status { .. }
    ));
    assert!(!home.join(LOCAL_BIN_REL).join(HOST_TOOLS_MCP_BIN_NAME).exists());
    assert!(
        !fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains("computer-tools")
    );
}

#[test]
fn control_computer_tools_updates_env_path_and_launchers_live() {
    let tmp = TempDir::new().unwrap();
    let (home, run_dir) = (tmp.path().join("home"), tmp.path().join("run"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    let ctx = test_ctx(&home, &run_dir);

    let resp = dispatch_control(
        ControlRequest::ComputerTools {
            enabled_tools: vec![EnabledToolSpec {
                id: "swift".into(),
                name: "swift".into(),
                program_path: PathBuf::from("/usr/bin/swift"),
            }],
            read_roots: Vec::new(),
        },
        &ctx,
    );
    assert_eq!(resp, ControlResponse::Ok);
    let env_text = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(
        env_text.contains(&format!("${{PATH:+$PATH:}}$HOME/{HOST_TOOLS_BIN_REL}")),
        "{env_text}"
    );
    assert!(home.join(HOST_TOOLS_BIN_REL).join("swift").is_file());

    let resp = dispatch_control(
        ControlRequest::ComputerTools {
            enabled_tools: Vec::new(),
            read_roots: Vec::new(),
        },
        &ctx,
    );
    assert_eq!(resp, ControlResponse::Ok);
    let env_text = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(!env_text.contains(HOST_TOOLS_BIN_REL), "{env_text}");
    assert!(!home.join(HOST_TOOLS_BIN_REL).exists());
}
