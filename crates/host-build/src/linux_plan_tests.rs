//! Where a Linux run sees the computer's folders, and which it never gets.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;
use crate::bwrap::CAGE_ID;

const HOME: &str = "/home/alice";
const ANCLAV: &str = "/home/alice/.local/share/anclav-data";
const SCRATCH: &str = "/srv/scratch";

fn check(root: &str) -> Result<(), HostBuildError> {
    check_root(
        Path::new(root),
        Path::new(HOME),
        Some(Path::new(ANCLAV)),
        Path::new(SCRATCH),
    )
}

#[test]
fn tool_folders_are_bound_once_under_neutral_numbers() {
    let mut binds = ToolBinds::default();
    let sdk = binds.bind(Path::new("/home/alice/sdk-x"));
    let again = binds.bind(Path::new("/home/alice/sdk-x"));
    let inside = binds.bind(Path::new("/home/alice/sdk-x/bin/tool"));
    let file = binds.bind(Path::new("/home/alice/.cargo/bin/rustup"));
    assert_eq!(sdk, again);
    assert_eq!(inside, sdk.join("bin/tool"), "inside a bound folder: no new bind");
    // A missing path is taken as a file: it keeps its own name (rustup acts by it).
    assert_eq!(file, Path::new(CAGE_TOOLS).join("1/rustup"));
    let binds = binds.into_binds();
    assert_eq!(binds.len(), 2);
    assert!(binds.iter().all(|b| b.cage.starts_with(CAGE_TOOLS)));
    assert!(
        binds.iter().all(|b| !b.cage.to_string_lossy().contains("alice")),
        "no name of the person's reaches the cage"
    );
}

#[test]
fn the_system_s_folders_are_seen_where_they_are() {
    let mut binds = ToolBinds::default();
    assert_eq!(
        binds.bind(Path::new("/usr/lib/jvm/java-21")),
        Path::new("/usr/lib/jvm/java-21")
    );
    assert!(binds.into_binds().is_empty());
}

#[test]
fn the_home_its_secrets_and_the_system_s_live_state_are_never_tool_folders() {
    for refused in [
        "/home/alice",
        "/home",
        "/",
        "/home/alice/.ssh",
        "/home/alice/.cargo",
        "/home/alice/.rustup",
        "/home/alice/.rustup/settings.toml",
        "/home/alice/Library/Developer",
        "/home/alice/Library/Developer/Xcode/DerivedData",
        "/home/alice/Library/Developer/Xcode/UserData/Provisioning Profiles",
        "/home/alice/Library/Developer/CoreSimulator/Devices",
        "/home/alice/Library/MobileDevice/Provisioning Profiles",
        "/home/alice/.gnupg/private-keys-v1.d",
        "/home/alice/.local/share/keyrings",
        "/home/alice/.local/share",
        "/home/alice/.config/tool",
        "/home/alice/.local/share/anclav-data/profiles",
        "/srv/scratch",
        "/srv",
        "/run/user/1000",
        "/var/run",
        "/proc/self",
        "/tmp/tools",
        "/etc",
        "/home/alice/sdk/../.ssh",
    ] {
        assert!(check(refused).is_err(), "{refused} was let through");
    }
    for allowed in [
        "/home/alice/.cargo/bin",
        "/home/alice/sdk",
        "/opt/blender",
        "/usr/lib/jvm",
    ] {
        assert!(check(allowed).is_ok(), "{allowed} was refused");
    }
}

#[test]
fn our_passwd_names_only_the_neutral_user() {
    let (_, passwd) = ETC_FILES.iter().find(|(n, _)| *n == "passwd").unwrap();
    let user = passwd.lines().find(|l| l.starts_with("user:")).unwrap();
    assert!(user.contains(&format!(":{CAGE_ID}:{CAGE_ID}:")));
    assert!(user.contains(CAGE_HOME));
    assert!(ETC_FILES.iter().all(|(name, _)| !name.contains('/')));
}

#[test]
fn home_tool_dirs_neutralize_symlinks_before_binding_into_linux_cage() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use tempfile::TempDir;

    let tmp = if cfg!(target_os = "linux") {
        let base = std::env::var_os("HOME")
            .map_or_else(|| PathBuf::from("/var/cache"), PathBuf::from)
            .join(".cache/anclav-test-plan");
        fs::create_dir_all(&base).unwrap();
        tempfile::Builder::new()
            .prefix("plan-")
            .tempdir_in(&base)
            .unwrap()
    } else {
        TempDir::new().unwrap()
    };
    let root = fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("home/alice-secret");
    let project = home.join("app");
    let tool_dir = home.join("my-sdk");
    let secret = home.join("secret.txt");
    let narrow_tc = home.join(".rustup/toolchains/stable");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(tool_dir.join("bin")).unwrap();
    fs::create_dir_all(tool_dir.join("lib")).unwrap();
    fs::create_dir_all(&narrow_tc).unwrap();
    fs::write(&secret, "SECRET").unwrap();
    fs::write(tool_dir.join("lib/data.txt"), "LIB_OK").unwrap();
    fs::write(narrow_tc.join("marker"), "TC_OK").unwrap();
    let tool = tool_dir.join("bin/mytool");
    fs::write(&tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();

    // Three symlinks inside the home tool dir:
    // 1. Absolute link to a home secret -> MUST be dropped.
    symlink(&secret, tool_dir.join("bin/leak")).unwrap();
    // 2. Absolute link into the same tool dir -> MUST become shortest relative path.
    symlink(tool_dir.join("lib/data.txt"), tool_dir.join("bin/internal")).unwrap();
    // 3. Absolute link into a narrow U1 tool place -> MUST follow into neutral `/opt/tools/...`.
    symlink(&narrow_tc, tool_dir.join("bin/tc")).unwrap();

    let scratch = root.join("scratch");
    let cfg = LocalSandboxedLinuxConfig::new(
        scratch.clone(),
        home.clone(),
        "alice-secret".into(),
        "host".into(),
    );
    let (snap, _) = crate::evaluate_directory(&project, None).unwrap();
    let mut req = BuildRequest::new("app", &project, "mytool", vec![]);
    req.program_path = Some(tool.clone());
    req.read_roots = vec![tool_dir];
    req.approved_baseline = Some(snap.into_baseline());

    let mut place = Place::new(&scratch, None).unwrap();
    let checked = crate::runner_run::checked_snapshot(&req, &place.work()).unwrap();
    let prog = crate::runner_run::enabled_program(&tool, "mytool", None).unwrap();
    let bwrap = plan(&cfg, &req, &checked, &prog, None, &mut place).unwrap();

    let staged_root = &bwrap
        .read_only
        .iter()
        .find(|b| b.cage == Path::new("/opt/tools/0"))
        .unwrap()
        .host;
    assert!(
        fs::symlink_metadata(staged_root.join("bin/leak")).is_err(),
        "symlink to home secret must be dropped"
    );
    let internal_target = fs::read_link(staged_root.join("bin/internal")).unwrap();
    assert_eq!(internal_target, Path::new("../lib/data.txt"));
    let tc_target = fs::read_link(staged_root.join("bin/tc")).unwrap();
    assert!(
        tc_target.starts_with(CAGE_TOOLS) && !tc_target.to_string_lossy().contains("alice-secret"),
        "followed link must target neutral /opt/tools path: {}",
        tc_target.display()
    );
    assert!(
        bwrap.read_only.iter().any(|b| b.cage == tc_target),
        "followed target must be bind-mounted read-only at its neutral cage path"
    );
}
