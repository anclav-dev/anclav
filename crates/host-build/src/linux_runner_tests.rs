//! Which enabled program a Linux run starts.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::*;
use tempfile::TempDir;

fn executable(path: &Path, mode: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn only_an_absolute_executable_file_is_an_enabled_program() {
    let tmp = TempDir::new().unwrap();
    let tool = tmp.path().join("sdk/bin/tool");
    let plain = tmp.path().join("sdk/bin/notes");
    executable(&tool, 0o755);
    executable(&plain, 0o644);
    let found = enabled_program(&tool, "tool", None).unwrap();
    assert_eq!(found.path, tool);
    assert!(!found.rust_toolchain);
    for refused in [plain.as_path(), Path::new("sdk/bin/tool"), tmp.path()] {
        assert!(matches!(
            enabled_program(refused, "tool", None),
            Err(HostBuildError::UnsupportedTool { .. })
        ));
    }
}

#[test]
fn a_rustup_proxy_in_the_cargo_home_runs_with_the_build_s_own_homes() {
    let tmp = TempDir::new().unwrap();
    let cargo_home = tmp.path().join("cargo");
    let proxy = cargo_home.join("bin/cargo");
    let other = cargo_home.join("bin/cargo-something");
    executable(&proxy, 0o755);
    executable(&other, 0o755);
    assert!(
        enabled_program(&proxy, "cargo", Some(&cargo_home))
            .unwrap()
            .rust_toolchain
    );
    assert!(
        !enabled_program(&other, "cargo-something", Some(&cargo_home))
            .unwrap()
            .rust_toolchain
    );
    assert!(!enabled_program(&proxy, "cargo", None).unwrap().rust_toolchain);
}

#[test]
fn a_runner_without_bubblewrap_refuses_instead_of_running_uncaged() {
    if find_bwrap().is_some() {
        return;
    }
    let tmp = TempDir::new().unwrap();
    let project = tmp.path().join("app");
    fs::create_dir_all(&project).unwrap();
    let cfg = LocalSandboxedLinuxConfig::new(
        tmp.path().join("scratch"),
        tmp.path().join("home"),
        "alice".into(),
        "host".into(),
    );
    let mut req = BuildRequest::new("app", &project, "sh", Vec::new());
    req.program_path = Some(PathBuf::from("/bin/sh"));
    assert!(matches!(
        LocalSandboxedLinux::new(cfg).run(&req),
        Err(HostBuildError::SandboxNotAvailable { .. })
    ));
}
