#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;

use anclav_domain::{HostBuildMode, SyncLimits};
use anclav_guest_protocol::host_build::{
    HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, read_frame,
    write_frame,
};
use anclav_host_build::{
    BuildOutcome, BuildRequest, BuildRunner, HostBuildError, LogRedactor, RedactConfig, TrustDecision,
    evaluate_directory,
};
use anclav_vmm_protocol::{HostBuildSpec, ProjectSpec};
use serde_json::json;
use tempfile::TempDir;

use super::*;

const SECRET_USER: &str = "tester_real_user";
const SECRET_HOST: &str = "MacStudio-PrivateHost";

fn send_request(sock: &Path, req: &HostBuildWireRequest) -> HostBuildWireResponse {
    let mut stream = UnixStream::connect(sock).unwrap();
    write_frame(&mut stream, req, MAX_REQUEST_BYTES).unwrap();
    read_frame(&mut stream, MAX_RESPONSE_BYTES).unwrap()
}

fn send_check(sock: &Path, project: &str) -> HostBuildWireResponse {
    send_request(
        sock,
        &HostBuildWireRequest {
            project: project.into(),
            tool: "cargo".into(),
            args: vec!["check".into()],
            cwd_rel: None,
        },
    )
}

fn assert_no_host_leak(resp: &HostBuildWireResponse, home: &Path, project_dir: &Path) {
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

fn make_test_spec(tmp: &Path, project_dir: &Path) -> HostBuildSpec {
    let fake_home = tmp.join(format!("Users/{SECRET_USER}"));
    let anclav_home = tmp.join("anclav-home");
    let scratch_root = tmp.join("scratch");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&anclav_home).unwrap();
    fs::create_dir_all(&scratch_root).unwrap();

    HostBuildSpec {
        enabled: true,
        mode: HostBuildMode::Restricted,
        profile_id: "mac-dev".into(),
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
    }
}

fn make_project_spec(name: &str, host_path: PathBuf) -> ProjectSpec {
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
struct PolicyAndRedactRunner {
    spec: HostBuildSpec,
    barrier: Option<Arc<Barrier>>,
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
        })
    }
}

fn spawn_listener(
    sock: &Path,
    spec: HostBuildSpec,
    runner: Arc<dyn BuildRunner>,
    flusher: Option<SyncFlusher>,
) -> ProjectAllowlist {
    let listener = bind_socket(sock).unwrap();
    let mode = fs::metadata(sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "host-build.sock must be 0600");
    let allowlist = new_project_allowlist(spec.projects.clone());
    let shared = Arc::clone(&allowlist);
    let spec = Arc::new(spec);
    thread::spawn(move || serve_with_runner(&listener, &spec, &shared, &runner, flusher.as_ref(), None));
    allowlist
}

fn write_trust_approval(path: &Path, profile: &str, project: &str, digest: &str) {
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

#[test]
fn listener_refuses_unknown_project_enforces_approval_and_redacts_output() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join(format!("Users/{SECRET_USER}/src/demo"));
    fs::create_dir_all(&project_dir).unwrap();
    fs::write(
        project_dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(project_dir.join("build.rs"), "fn main() {}\n").unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let flushed = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let flushed_log = Arc::clone(&flushed);
    let sync_hook: SyncFlusher = Arc::new(move |project, _| {
        flushed_log.lock().unwrap().push(project.to_owned());
    });
    let _allowlist = spawn_listener(&sock, spec.clone(), runner, Some(sync_hook));

    // 1. Unknown project is strictly refused (guest cannot pass a host path).
    let resp = send_check(&sock, &project_dir.to_string_lossy());
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);

    // 2. Unsupported tool is refused.
    let resp = send_request(
        &sock,
        &HostBuildWireRequest {
            project: "demo".into(),
            tool: "sh".into(),
            args: vec!["-c".into(), "id".into()],
            cwd_rel: None,
        },
    );
    assert_eq!(
        resp,
        HostBuildWireResponse::Refused {
            reason: "unsupported build tool".into()
        }
    );

    // 3. Unapproved build scripts return NeedsApproval with digest and relative script paths.
    let resp = send_check(&sock, "demo");
    let digest = match &resp {
        HostBuildWireResponse::NeedsApproval {
            changed_scripts,
            digest,
        } => {
            assert!(changed_scripts.contains(&"Cargo.toml".to_owned()));
            assert!(changed_scripts.contains(&"build.rs".to_owned()));
            assert_eq!(digest.len(), 64);
            digest.clone()
        }
        other => panic!("expected NeedsApproval, got {other:?}"),
    };
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);

    // 4. Write approval to trust store JSON (matching FsHostBuildTrustStore schema) -> Completed!
    write_trust_approval(&spec.trust_store_path, "mac-dev", "demo", &digest);

    let resp = send_check(&sock, "demo");
    match &resp {
        HostBuildWireResponse::Completed {
            exit_code,
            timed_out,
            stdout,
            duration_ms,
            ..
        } => {
            assert_eq!(*exit_code, 0);
            assert!(!timed_out);
            assert_eq!(*duration_ms, 42);
            assert!(stdout.contains("/work/demo"));
            assert!(stdout.contains("workstation"));
            assert!(stdout.contains("/home/user"));
        }
        other => panic!("expected Completed, got {other:?}"),
    }
    assert_no_host_leak(&resp, &spec.host_home, &project_dir);
    assert!(
        flushed.lock().unwrap().iter().any(|p| p == "demo"),
        "target project sync must flush before build runs"
    );
}

#[test]
fn overlapping_concurrent_build_is_refused_immediately() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("demo");
    fs::create_dir_all(&project_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &project_dir);
    let sock = tmp.path().join("host-build.sock");
    let barrier = Arc::new(Barrier::new(2));
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: Some(Arc::clone(&barrier)),
    });
    let _allowlist = spawn_listener(&sock, spec, runner, None);

    let sock_first = sock.clone();
    let first = thread::spawn(move || send_check(&sock_first, "demo"));

    // Wait until the first request has entered runner.run() and holds the single build slot.
    barrier.wait();

    let overlap = send_check(&sock, "demo");
    assert_eq!(
        overlap,
        HostBuildWireResponse::Refused {
            reason: "a build is already running".into()
        }
    );

    // Release the first build so it finishes cleanly.
    barrier.wait();
    assert!(matches!(
        first.join().unwrap(),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}

#[test]
fn live_project_detach_and_attach_updates_allowlist_immediately() {
    let tmp = TempDir::new().unwrap();
    let demo_dir = tmp.path().join("demo");
    let extra_dir = tmp.path().join("extra");
    fs::create_dir_all(&demo_dir).unwrap();
    fs::create_dir_all(&extra_dir).unwrap();

    let spec = make_test_spec(tmp.path(), &demo_dir);
    let sock = tmp.path().join("host-build.sock");
    let runner = Arc::new(PolicyAndRedactRunner {
        spec: spec.clone(),
        barrier: None,
    });
    let allowlist = spawn_listener(&sock, spec, runner, None);

    // Initially `demo` is allowed and `extra` is unknown.
    assert!(matches!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
    assert_eq!(
        send_check(&sock, "extra"),
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );

    // Live control update: detach `demo` and attach `extra`.
    replace_projects(&allowlist, &[make_project_spec("extra", extra_dir)]);

    // Detached project is refused immediately; newly attached project runs without VM restart.
    assert_eq!(
        send_check(&sock, "demo"),
        HostBuildWireResponse::Refused {
            reason: "unknown project".into()
        }
    );
    assert!(matches!(
        send_check(&sock, "extra"),
        HostBuildWireResponse::Completed { exit_code: 0, .. }
    ));
}
