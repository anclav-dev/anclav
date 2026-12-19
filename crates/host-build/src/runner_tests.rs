//! Unit tests for the sandboxed runner's read-only roots and environment.

use super::*;
use tempfile::TempDir;

#[test]
fn unstaged_builds_read_nothing_of_the_cargo_or_rustup_homes() {
    let tmp = TempDir::new().unwrap();
    let cargo_home = tmp.path().join("cargo");
    let rustup_home = tmp.path().join("rustup");
    fs::create_dir_all(cargo_home.join("registry")).unwrap();
    fs::create_dir_all(&rustup_home).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        tmp.path().join("home"),
        "alice".into(),
        "host".into(),
    );
    cfg.cargo_home_readonly = Some(cargo_home.clone());
    cfg.rustup_home_readonly = Some(rustup_home.clone());

    let none = ToolchainLinks::default();
    let cargo_roots = collect_readonly_roots(&cfg, &none);
    assert!(
        cargo_roots
            .iter()
            .all(|r| !r.starts_with(canonicalize_if_exists(&rustup_home))),
        "nothing of the person's rustup home but its toolchains, once staged"
    );
    assert!(
        cargo_roots
            .iter()
            .all(|r| !r.starts_with(canonicalize_if_exists(&cargo_home))),
        "nothing of the person's cargo home but proxies"
    );
    assert!(cargo_roots.is_empty(), "nothing staged, nothing extra");
}

#[test]
fn xcode_is_read_whole_and_the_command_line_tools_as_they_are() {
    use crate::runner_env::developer_root;
    assert_eq!(
        developer_root(Path::new("/Applications/Xcode-beta.app/Contents/Developer")),
        PathBuf::from("/Applications/Xcode-beta.app")
    );
    assert_eq!(
        developer_root(Path::new("/Library/Developer/CommandLineTools")),
        PathBuf::from("/Library/Developer/CommandLineTools")
    );
}

#[test]
fn the_sdk_is_found_in_xcode_and_in_the_command_line_tools() {
    use crate::runner_env::macos_sdk;
    let tmp = TempDir::new().unwrap();
    let clt = tmp.path().join("clt");
    fs::create_dir_all(clt.join("SDKs/MacOSX99.sdk")).unwrap();
    std::os::unix::fs::symlink("MacOSX99.sdk", clt.join("SDKs/MacOSX.sdk")).unwrap();
    let xcode = tmp.path().join("Xcode.app/Contents/Developer");
    fs::create_dir_all(xcode.join("Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk")).unwrap();
    let real = |p: PathBuf| fs::canonicalize(p).unwrap();
    assert_eq!(macos_sdk(&clt), Some(real(clt.join("SDKs/MacOSX99.sdk"))));
    assert_eq!(
        macos_sdk(&xcode),
        Some(real(
            xcode.join("Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk")
        ))
    );
    assert_eq!(macos_sdk(tmp.path()), None);
}

#[test]
fn path_keeps_only_folders_a_build_may_start_programs_from() {
    use crate::runner_env::runnable_path;
    let roots = [PathBuf::from("/Library/Developer/CommandLineTools")];
    let own = Path::new("/private/tmp/scratch/work");
    let path = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:relative:\
                /Library/Developer/CommandLineTools/usr/bin:/private/tmp/scratch/work/toolchain/bin:/Users/alice/bin";
    assert_eq!(
        runnable_path(path, &roots, &[own]),
        "/usr/bin:/bin:/Library/Developer/CommandLineTools/usr/bin:/private/tmp/scratch/work/toolchain/bin"
    );
}

#[test]
fn request_program_path_and_read_roots_reject_sensitive_paths_and_symlinks() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("Users/alice");
    let sdk = home.join("sdks/game-sdk");
    let ssh = home.join(".ssh");
    let anclav = home.join("Library/Application Support/Anclav");
    for d in [&sdk, &ssh, &anclav, &home.join("bin")] {
        fs::create_dir_all(d).unwrap();
    }
    let tool = sdk.join("mytool");
    fs::write(&tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let ssh_tool = ssh.join("evil");
    fs::write(&ssh_tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&ssh_tool, fs::Permissions::from_mode(0o755)).unwrap();
    let top_home_tool = home.join("direct");
    fs::write(&top_home_tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&top_home_tool, fs::Permissions::from_mode(0o755)).unwrap();
    let link_to_ssh = root.join("sneaky-link");
    symlink(&ssh, &link_to_ssh).unwrap();

    let mut cfg =
        LocalSandboxedMacConfig::new(root.join("scratch"), home.clone(), "alice".into(), "host".into());
    cfg.anclav_home = Some(anclav.clone());

    // Valid program_path + read_root passes and returns canonical root.
    let mut ok_req = BuildRequest::new("app", &root, "mytool", vec![]);
    ok_req.program_path = Some(tool.clone());
    ok_req.read_roots = vec![sdk.clone()];
    let initial = enabled_program(&tool, "mytool", None).unwrap();
    assert_eq!(
        validated_mac_request_roots(&cfg, &ok_req, &initial).unwrap(),
        vec![sdk]
    );

    // Sensitive read_roots (direct, symlink, real home, anclav home, Xcode user
    // data, rustup root, Homebrew var/etc) are refused.
    for bad_root in [
        ssh.clone(),
        link_to_ssh,
        home.clone(),
        anclav,
        home.join("Library/Developer"),
        home.join("Library/Developer/Xcode/DerivedData"),
        home.join("Library/Developer/Xcode/UserData/Provisioning Profiles"),
        home.join("Library/Developer/CoreSimulator/Devices"),
        home.join("Library/MobileDevice/Provisioning Profiles"),
        home.join(".rustup"),
        PathBuf::from("/opt/homebrew/var"),
        PathBuf::from("/usr/local/etc"),
    ] {
        let mut req = BuildRequest::new("app", &root, "mytool", vec![]);
        req.program_path = Some(tool.clone());
        req.read_roots = vec![bad_root.clone()];
        assert!(
            matches!(
                validated_mac_request_roots(&cfg, &req, &initial),
                Err(HostBuildError::InvalidSandboxPath { .. })
            ),
            "must refuse read_root {}",
            bad_root.display()
        );
    }

    // Explicitly enabled Homebrew Cellar path is accepted (not blocked by default /opt deny).
    let mut brew_req = BuildRequest::new("app", &root, "mytool", vec![]);
    brew_req.program_path = Some(tool.clone());
    brew_req.read_roots = vec![PathBuf::from("/opt/homebrew/Cellar/ffmpeg/7.0")];
    assert!(validated_mac_request_roots(&cfg, &brew_req, &initial).is_ok());

    // Program inside `.ssh` or directly inside `real_home` is refused.
    for bad_prog in [ssh_tool, top_home_tool] {
        let mut req = BuildRequest::new("app", &root, "evil", vec![]);
        req.program_path = Some(bad_prog.clone());
        let prog = enabled_program(&bad_prog, "evil", None).unwrap();
        assert!(
            matches!(
                validated_mac_request_roots(&cfg, &req, &prog),
                Err(HostBuildError::InvalidSandboxPath { .. })
            ),
            "must refuse program_path {}",
            bad_prog.display()
        );
    }
}
