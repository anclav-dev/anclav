//! The host build bridge end to end on macOS: the real sandboxed adapter, its
//! `Script-Gated` approval and the run that follows it.

#![cfg(target_os = "macos")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anclav_app::{HostBuildTrustStore, ProfileService, ProjectOptions};
use anclav_domain::{FolderGuard, ProfileId};
use anclav_runtime_krun::HostLimits;
use anclav_store_fs::{FileVault, FsHostBuildTrustStore, FsProfiles};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;

struct SandboxFixture {
    _dir: tempfile::TempDir,
    project: PathBuf,
    profile_id: ProfileId,
    profiles: FsProfiles,
    trust: FsHostBuildTrustStore,
    adapter: LocalSandboxedMacAdapter,
}

fn setup_sandbox_fixture() -> SandboxFixture {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let scratch = dir.path().join("scratch");
    let fake_home = dir.path().join("home");
    let bin_dir = dir.path().join("bin");
    let project = dir.path().join("demo");
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(project.join("src")).unwrap();

    // Deterministic stub `cargo` script so the test runs offline without toolchain caches.
    let stub_cargo = bin_dir.join("cargo");
    fs::write(
        &stub_cargo,
        "#!/bin/sh\nprintf 'cwd=%s home=%s user=alice host=my-mac\\n' \"$(pwd)\" \"$HOME\"\n",
    )
    .unwrap();
    fs::set_permissions(&stub_cargo, Permissions::from_mode(0o755)).unwrap();

    fs::write(
        project.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(project.join("build.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();

    let layout = Layout::new(&data);
    let profiles = FsProfiles::new(layout.clone());
    let trust = FsHostBuildTrustStore::new(layout);
    let host = HostLimits::new(&data);
    let vault = FileVault::new(data.join("vault"));
    let psvc = ProfileService::new(&profiles, &host, &vault);
    let mut rng = StdRng::seed_from_u64(42);
    let profile = psvc.create("mac-dev", &mut rng).unwrap();
    let canonical_home = fake_home.canonicalize().unwrap();
    let canonical_data = data.canonicalize().unwrap();
    let canonical_bin = bin_dir.canonicalize().unwrap();
    let canonical_project = project.canonicalize().unwrap();
    let guard = FolderGuard {
        home: canonical_home.clone(),
        data_dir: canonical_data.clone(),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };
    psvc.add_project(
        &profile.id,
        canonical_project,
        ProjectOptions {
            name: Some("demo"),
            ignore: vec![],
            allow_private_keys: false,
            keep_git_identity: false,
            guard: &guard,
        },
        &mut rng,
    )
    .unwrap();

    let mut cfg = LocalSandboxedMacConfig::new(scratch, canonical_home, "alice".into(), "my-mac".into());
    cfg.anclav_home = Some(canonical_data);
    cfg.tool_dirs = vec![canonical_bin.clone()];
    let adapter = LocalSandboxedMacAdapter {
        inner: LocalSandboxedMac::new(cfg),
    };

    SandboxFixture {
        _dir: dir,
        project,
        profile_id: profile.id,
        profiles,
        trust,
        adapter,
    }
}

fn expect_needs_approval(outcome: HostBuildOutcome) -> (Vec<String>, String) {
    match outcome {
        HostBuildOutcome::NeedsApproval {
            changed_scripts,
            digest,
        } => Some((changed_scripts, digest)),
        HostBuildOutcome::Completed { .. } => None,
    }
    .unwrap()
}

#[test]
fn local_adapter_enforces_script_gated_and_runs_sandboxed_after_approval() {
    let fx = setup_sandbox_fixture();
    let svc = HostBuildService::new(&fx.profiles, &fx.trust, &fx.adapter);

    // First run pauses with NeedsApproval.
    let first = svc
        .run(
            &fx.profile_id,
            "demo",
            HostBuildProgram::try_from("cargo").unwrap(),
            vec!["check".into()],
        )
        .unwrap();
    let (scripts, digest) = expect_needs_approval(first);
    assert!(scripts.contains(&"Cargo.toml".to_owned()));
    assert!(scripts.contains(&"build.rs".to_owned()));
    assert_eq!(digest.len(), 64);

    // Approving persists the digest + per-script hashes and unlocks click-free rebuilds.
    let (snapshot, _) = evaluate_directory(&fx.project, None).unwrap();
    assert_eq!(snapshot.digest.as_str(), digest);
    svc.approve(&fx.profile_id, "demo", &digest, snapshot.scripts)
        .unwrap();
    assert_eq!(
        fx.trust.get(&fx.profile_id, "demo").unwrap().map(|a| a.digest),
        Some(digest.clone())
    );

    if Path::new("/usr/bin/sandbox-exec").is_file() {
        // Regular source edit keeps the digest identical and auto-allows.
        fs::write(
            fx.project.join("src/main.rs"),
            "fn main() { println!(\"v2\"); }\n",
        )
        .unwrap();
        let completed = svc
            .run(
                &fx.profile_id,
                "demo",
                HostBuildProgram::try_from("cargo").unwrap(),
                vec!["check".into()],
            )
            .unwrap();
        let (exit_code, timed_out, redacted_stdout) = match completed {
            HostBuildOutcome::Completed {
                exit_code,
                timed_out,
                redacted_stdout,
                ..
            } => Some((exit_code, timed_out, redacted_stdout)),
            HostBuildOutcome::NeedsApproval { .. } => None,
        }
        .unwrap();
        assert_eq!(exit_code, 0);
        assert!(!timed_out);
        assert!(redacted_stdout.contains("cwd=/work/demo"), "{redacted_stdout}");
        assert!(redacted_stdout.contains("home=/home/user"), "{redacted_stdout}");
        assert!(!redacted_stdout.contains("alice"), "{redacted_stdout}");
        assert!(!redacted_stdout.contains("my-mac"), "{redacted_stdout}");
    }

    // Modifying build.rs invalidates the approved digest and reports ONLY build.rs.
    fs::write(
        fx.project.join("build.rs"),
        "fn main() { println!(\"changed\"); }\n",
    )
    .unwrap();
    let after_script_edit = svc
        .run(
            &fx.profile_id,
            "demo",
            HostBuildProgram::try_from("cargo").unwrap(),
            vec!["check".into()],
        )
        .unwrap();
    let (changed_scripts, new_digest) = expect_needs_approval(after_script_edit);
    assert_ne!(new_digest, digest);
    assert!(changed_scripts.contains(&"build.rs".to_owned()));
    assert!(
        !changed_scripts.contains(&"Cargo.toml".to_owned()),
        "unchanged Cargo.toml must not be flagged: {changed_scripts:?}"
    );

    assert!(svc.revoke(&fx.profile_id, "demo").unwrap());
    assert!(fx.trust.get(&fx.profile_id, "demo").unwrap().is_none());
}
