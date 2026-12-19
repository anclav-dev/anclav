//! Shared fixtures for the computer-tools bridge's tests: a spec over an enabled tool,
//! a recording observer, a runner with real policy and redaction, and a socket client.

#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::Duration;

use anclav_domain::{
    Grant, HostBuildMode, Isolation, Permission, PermissionsState, SyncLimits, profile_subject,
    tool_capability,
};
use anclav_guest_protocol::host_build::{
    HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};
use anclav_host_build::{
    BuildOutcome, BuildRequest, BuildRunner, HostBuildError, LogRedactor, RedactConfig, TrustDecision,
    evaluate_directory,
};
use anclav_vmm_protocol::{EnabledToolSpec, HostBuildSpec, ProjectSpec};
use serde_json::json;

use crate::{Bridge, BridgeObserver, Live, SyncFlush, bind_socket, serve_listener};

pub(crate) const SECRET_USER: &str = "tester_real_user";
pub(crate) const SECRET_HOST: &str = "MacStudio-PrivateHost";
pub(crate) const CARGO_TOOL_ID: &str = "rust/cargo";

#[derive(Default)]
pub(crate) struct RecordingObserver {
    asks_seq: AtomicU64,
    runs_seq: AtomicU64,
    logs: Mutex<Vec<String>>,
}

impl RecordingObserver {
    pub(crate) fn asks_seq(&self) -> u64 {
        self.asks_seq.load(Ordering::Acquire)
    }

    pub(crate) fn runs_seq(&self) -> u64 {
        self.runs_seq.load(Ordering::Acquire)
    }

    pub(crate) fn logs(&self) -> Vec<String> {
        self.logs.lock().unwrap().clone()
    }
}

impl BridgeObserver for RecordingObserver {
    fn on_asks_changed(&self) {
        self.asks_seq.fetch_add(1, Ordering::AcqRel);
    }

    fn on_runs_changed(&self) {
        self.runs_seq.fetch_add(1, Ordering::AcqRel);
    }

    fn on_log(&self, message: &str) {
        self.logs.lock().unwrap().push(message.to_owned());
    }
}

pub(crate) fn send_request(sock: &Path, req: &HostBuildWireRequest) -> HostBuildWireResponse {
    let mut stream = UnixStream::connect(sock).unwrap();
    write_frame(&mut stream, req, MAX_REQUEST_BYTES).unwrap();
    read_frame(&mut stream, MAX_RESPONSE_BYTES).unwrap()
}

pub(crate) fn run_request(project: &str, program: &str, args: &[&str]) -> HostBuildWireRequest {
    HostBuildWireRequest::Run(HostBuildRun {
        project: project.into(),
        program: program.into(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd_rel: None,
    })
}

pub(crate) fn send_check(sock: &Path, project: &str) -> HostBuildWireResponse {
    send_request(sock, &run_request(project, "cargo", &["check"]))
}

pub(crate) fn send_enable(sock: &Path, name: &str) -> HostBuildWireResponse {
    send_request(
        sock,
        &HostBuildWireRequest::RequestEnable {
            name: name.to_owned(),
        },
    )
}

pub(crate) fn assert_no_host_leak(resp: &HostBuildWireResponse, home: &Path, project_dir: &Path) {
    let serialized = serde_json::to_string(resp).unwrap();
    let home_str = home.to_string_lossy();
    let proj_str = project_dir.to_string_lossy();
    assert!(
        !serialized.contains(SECRET_USER),
        "response leaked host username: {serialized}"
    );
    assert!(
        !serialized.contains(SECRET_HOST),
        "response leaked host hostname: {serialized}"
    );
    assert!(
        !serialized.contains(home_str.as_ref()),
        "response leaked host home path: {serialized}"
    );
    assert!(
        !serialized.contains(proj_str.as_ref()),
        "response leaked host project path: {serialized}"
    );
}

pub(crate) fn make_test_spec(tmp: &Path, project_dir: &Path) -> HostBuildSpec {
    let fake_home = tmp.join(format!("Users/{SECRET_USER}"));
    let anclav_home = tmp.join("anclav-home");
    let scratch_root = tmp.join("scratch");
    let tools = tmp.join("developer-tools");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&anclav_home).unwrap();
    fs::create_dir_all(&scratch_root).unwrap();
    fs::create_dir_all(&tools).unwrap();
    let cargo = tools.join("cargo");
    fs::write(&cargo, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&cargo, fs::Permissions::from_mode(0o755)).unwrap();

    HostBuildSpec {
        enabled: true,
        mode: HostBuildMode::Restricted,
        profile_id: "mac-dev".into(),
        enabled_tools: vec![EnabledToolSpec {
            id: CARGO_TOOL_ID.into(),
            name: "cargo".into(),
            program_path: cargo,
        }],
        read_roots: Vec::new(),
        permissions_path: anclav_home.join("permissions.json"),
        projects: BTreeMap::from([("demo".into(), project_dir.to_path_buf())]),
        trust_store_path: anclav_home.join("host-build-trust.json"),
        anclav_home,
        scratch_root,
        host_home: fake_home,
        host_username: SECRET_USER.into(),
        host_hostname: SECRET_HOST.into(),
        extra_readonly_roots: Vec::new(),
        developer_dir: None,
        cargo_home_readonly: None,
        rustup_home_readonly: None,
        tool_search_path: None,
        tool_dirs: vec![tools],
    }
}

pub(crate) fn write_tool_grant(path: &Path, profile_id: &str, tool_id: &str, grant: Grant) {
    let mut state = fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<PermissionsState>(&b).ok())
        .unwrap_or_default();
    state.set(
        &profile_subject(profile_id),
        &tool_capability(tool_id),
        Permission { enabled: true, grant },
    );
    fs::write(path, serde_json::to_vec(&state).unwrap()).unwrap();
}

pub(crate) fn make_project_spec(name: &str, host_path: PathBuf) -> ProjectSpec {
    ProjectSpec {
        name: name.to_owned(),
        host_path,
        guest_path: format!("/home/dev/work/{name}"),
        ignore: Vec::new(),
        binding: "b1".into(),
        allow_private_keys: false,
        limits: SyncLimits::default(),
        keep_git_identity: false,
    }
}

/// Deterministic `BuildRunner` that runs real `Script-Gated` policy evaluation and real
/// `LogRedactor` without requiring macOS `sandbox-exec`, plus optional barrier for concurrency tests.
pub(crate) struct PolicyAndRedactRunner {
    pub(crate) spec: HostBuildSpec,
    pub(crate) barrier: Option<Arc<Barrier>>,
}

impl BuildRunner for PolicyAndRedactRunner {
    fn run(&self, req: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        if let Some(ref b) = self.barrier {
            b.wait();
            b.wait();
        }
        let (_, decision) = evaluate_directory(&req.project_dir, req.approved_baseline.as_ref())?;
        if let TrustDecision::NeedsApproval {
            changed_scripts,
            digest,
        } = decision
        {
            return Err(HostBuildError::PolicyDenied {
                digest: digest.into_string(),
                changed_scripts,
            });
        }

        let canonical_project = fs::canonicalize(&req.project_dir).unwrap();
        let canonical_home = fs::canonicalize(&self.spec.host_home).unwrap();
        let redactor = LogRedactor::new(&RedactConfig {
            project_name: req.project_name.clone(),
            host_project_dir: canonical_project.clone(),
            snapshot_dir: None,
            scratch_home: None,
            scratch_tmp: None,
            work_root: None,
            scratch_root: None,
            host_home: canonical_home.clone(),
            host_username: self.spec.host_username.clone(),
            host_hostname: self.spec.host_hostname.clone(),
        });
        let raw_out = format!(
            "Compiling {} on {} by {} in {}",
            canonical_project.display(),
            self.spec.host_hostname,
            self.spec.host_username,
            canonical_home.display()
        );
        Ok(BuildOutcome {
            exit_code: 0,
            timed_out: false,
            redacted_stdout: redactor.redact_captured_output(raw_out.as_bytes(), false),
            redacted_stderr: String::new(),
            duration_ms: 42,
            stdout_truncated: false,
            stderr_truncated: false,
            landlock: None,
        })
    }
}

pub(crate) fn spawn_listener(
    sock: &Path,
    spec: HostBuildSpec,
    runner: Arc<dyn BuildRunner>,
    flusher: Option<SyncFlush>,
) -> Live {
    spawn_listener_with(
        sock,
        spec,
        runner,
        flusher,
        None,
        Isolation::Caged,
        Duration::from_secs(5),
    )
}

pub(crate) fn spawn_listener_with(
    sock: &Path,
    spec: HostBuildSpec,
    runner: Arc<dyn BuildRunner>,
    flusher: Option<SyncFlush>,
    observer: Option<Arc<RecordingObserver>>,
    isolation: Isolation,
    ask_timeout: Duration,
) -> Live {
    let listener = bind_socket(sock).unwrap();
    let mode = fs::metadata(sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "host-build.sock must be 0600");
    let live = match observer {
        Some(obs) => Live::with_observer(&spec, obs),
        None => Live::new(&spec),
    };
    let mut bridge = Bridge::new(spec, live.clone(), runner)
        .with_isolation(isolation)
        .with_ask_timeout(ask_timeout)
        .recording_in(sock.parent().unwrap());
    if let Some(flush) = flusher {
        bridge = bridge.flushing_with(flush);
    }
    let bridge = Arc::new(bridge);
    thread::spawn(move || serve_listener(&listener, &bridge));
    live
}

pub(crate) fn wait_for_ask(live: &Live) -> anclav_domain::ToolAsk {
    for _ in 0..200 {
        if let Some(ask) = live.asks().into_iter().next() {
            return ask;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for an open ToolAsk");
}

pub(crate) fn write_trust_approval(path: &Path, profile: &str, project: &str, digest: &str) {
    let table = json!({
        profile: {
            project: {
                "digest": digest,
                "approved_at": 1_733_976_500u64,
                "scripts": {}
            }
        }
    });
    fs::write(path, serde_json::to_vec(&table).unwrap()).unwrap();
}
