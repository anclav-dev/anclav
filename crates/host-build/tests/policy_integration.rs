//! Portable integration tests for `anclav-host-build`: snapshot path checks, log
//! redaction and the `Script-Gated` trust policy over a project directory.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

use anclav_host_build::{
    HostBuildError, LogRedactor, RedactConfig, TrustDecision, create_snapshot, evaluate_directory,
};
use tempfile::TempDir;

#[test]
fn symlink_escape_inside_project_is_rejected_before_snapshot() {
    let tmp = TempDir::new().unwrap();
    let secret = tmp.path().join("id_ed25519");
    fs::write(&secret, "TOP-SECRET").unwrap();

    let project = tmp.path().join("my-project");
    let scratch = tmp.path().join("scratch");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}").unwrap();
    symlink(&secret, project.join("src/stolen_key")).unwrap();

    let err = create_snapshot(&project, &scratch, "my-project").unwrap_err();
    assert!(matches!(err, HostBuildError::SymlinkEscape { .. }));
    assert!(
        !scratch.exists() || fs::read_dir(&scratch).unwrap().next().is_none(),
        "scratch dir must not retain files after symlink-escape rejection"
    );
}

#[test]
fn log_redactor_scrubs_host_identity_completely() {
    let redactor = LogRedactor::new(&RedactConfig {
        project_name: "demo-mac".to_owned(),
        host_project_dir: PathBuf::from("/Users/secretuser/Projects/demo-mac"),
        snapshot_dir: Some(PathBuf::from(
            "/private/var/folders/ab/cd/T/build-9/work/demo-mac",
        )),
        scratch_home: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9/home")),
        scratch_tmp: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9/tmp")),
        work_root: Some(PathBuf::from("/private/var/folders/ab/cd/T/build-9")),
        scratch_root: Some(PathBuf::from("/private/var/folders/ab/cd/T")),
        host_home: PathBuf::from("/Users/secretuser"),
        host_username: "secretuser".to_owned(),
        host_hostname: "Secret-MacBook-Pro.local".to_owned(),
    });

    let raw = concat!(
        "error[E0425]: /private/var/folders/ab/cd/T/build-9/work/demo-mac/src/main.rs:5\n",
        "note: host /Users/secretuser/Projects/demo-mac by secretuser@Secret-MacBook-Pro.local\n",
        "home: /Users/secretuser/.cargo/config.toml\n",
    );
    let clean = redactor.redact_text(raw);

    assert!(!clean.contains("secretuser"));
    assert!(!clean.contains("Secret-MacBook-Pro"));
    assert!(!clean.contains("/Users/"));
    assert!(!clean.contains("/var/folders/"));
    assert!(clean.contains("/work/demo-mac/src/main.rs:5"));
    assert!(clean.contains("user@workstation"));
    assert!(clean.contains("/home/user/.cargo/config.toml"));
}

#[test]
fn script_gated_policy_directory_lifecycle() {
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(project.join("Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
    fs::write(project.join("Package.swift"), "// swift-tools-version: 5.9\n").unwrap();
    fs::write(project.join("package.json"), "{\"name\":\"app\"}\n").unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();

    // First run without baseline requires approval.
    let (snap1, dec1) = evaluate_directory(&project, None).unwrap();
    assert!(matches!(dec1, TrustDecision::NeedsApproval { .. }));
    let approved1 = snap1.into_baseline();

    // Regular `.rs` and `.swift` edits auto-allow with zero manual clicks.
    fs::write(project.join("src/main.rs"), "fn main() { let _ = 1; }\n").unwrap();
    fs::write(project.join("src/App.swift"), "let x = 42\n").unwrap();
    let (_, dec2) = evaluate_directory(&project, Some(&approved1)).unwrap();
    assert_eq!(
        dec2,
        TrustDecision::AutoAllow {
            digest: approved1.digest.clone()
        }
    );

    // Adding `build.rs` and editing `Package.swift` + `package.json` requires approval.
    fs::write(project.join("build.rs"), "fn main() {}\n").unwrap();
    fs::write(project.join("Package.swift"), "// swift-tools-version: 6.0\n").unwrap();
    fs::write(
        project.join("package.json"),
        "{\"name\":\"app\",\"scripts\":{}}\n",
    )
    .unwrap();
    let (snap3, dec3) = evaluate_directory(&project, Some(&approved1)).unwrap();
    assert_eq!(
        dec3,
        TrustDecision::NeedsApproval {
            changed_scripts: vec![
                "Package.swift".to_owned(),
                "build.rs".to_owned(),
                "package.json".to_owned(),
            ],
            digest: snap3.digest.clone(),
        }
    );

    // Approving the new digest restores click-free source-only rebuilds.
    let approved2 = snap3.into_baseline();
    fs::write(project.join("src/App.swift"), "let x = 99\n").unwrap();
    let (_, dec4) = evaluate_directory(&project, Some(&approved2)).unwrap();
    assert_eq!(
        dec4,
        TrustDecision::AutoAllow {
            digest: approved2.digest
        }
    );
}
