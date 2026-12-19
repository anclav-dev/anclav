use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anclav_domain::{CustomToolKind, Grant, HostBuildMode, Isolation, profile_subject, tool_capability};
use anclav_host_build::{Cage, FoundTool, ToolKind, ToolSetId};
use anclav_store_fs::{Layout, ProgramDirs, Vault};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::computer_tools_cache::enabled_plan_from;
use crate::error::Code;

fn test_core(dir: &Path) -> Core {
    let layout = Layout::new(dir);
    let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
    Core::new(layout, vault, PathBuf::new(), PathBuf::new())
}

/// Returns a temporary directory outside `/tmp` on Linux (`check_tool_root` forbids `/tmp`).
fn safe_test_root() -> tempfile::TempDir {
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("HOME")
            .map_or_else(|| PathBuf::from("/var/cache"), PathBuf::from)
            .join(".cache/anclav-test-tools");
        fs::create_dir_all(&base).unwrap();
        tempfile::Builder::new().prefix("t6-").tempdir_in(&base).unwrap()
    }
    #[cfg(not(target_os = "linux"))]
    {
        tempfile::tempdir().unwrap()
    }
}

fn make_exec(path: &Path) {
    fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn sample_tools() -> Vec<FoundTool> {
    vec![
        FoundTool {
            id: "apple/xcodebuild".into(),
            set: ToolSetId::Apple,
            name: "xcodebuild".into(),
            kind: ToolKind::Program,
            version: Some("16.2".into()),
            path: PathBuf::from("/usr/bin/xcodebuild"),
            read_root: PathBuf::from("/Applications/Xcode.app"),
            custom: false,
        },
        FoundTool {
            id: "rust/cargo".into(),
            set: ToolSetId::Rust,
            name: "cargo".into(),
            kind: ToolKind::Program,
            version: Some("1.86.0".into()),
            path: PathBuf::from("/opt/rust/bin/cargo"),
            read_root: PathBuf::from("/opt/rust"),
            custom: false,
        },
        FoundTool {
            id: "rust/rustup".into(),
            set: ToolSetId::Rust,
            name: "rustup".into(),
            kind: ToolKind::Manager,
            version: None,
            path: PathBuf::from("/opt/rust/toolchains"),
            read_root: PathBuf::from("/opt/rust/toolchains"),
            custom: false,
        },
    ]
}

#[test]
fn isolation_and_grant_caps_enforce_cage_and_session_rules() {
    assert_eq!(
        isolation_for(Cage::Seatbelt, HostBuildMode::Restricted),
        Isolation::Caged
    );
    assert_eq!(
        isolation_for(Cage::Bubblewrap, HostBuildMode::Restricted),
        Isolation::Caged
    );
    assert_eq!(
        isolation_for(Cage::None, HostBuildMode::Restricted),
        Isolation::NoCage
    );
    assert_eq!(
        isolation_for(Cage::Seatbelt, HostBuildMode::Full),
        Isolation::Uncaged
    );
    assert_eq!(isolation_for(Cage::None, HostBuildMode::Full), Isolation::Uncaged);

    let dir = tempfile::tempdir().unwrap();
    let core = test_core(dir.path());
    let mut rng = StdRng::seed_from_u64(31);
    let profile = core.profile_service().create("tools", &mut rng).unwrap();
    core.profile_service()
        .set_host_build_mode(&profile.id, HostBuildMode::Restricted)
        .unwrap();

    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_tools(), 1_765_000_000);

    let status = set_set_enabled_in_core(&core, &cache, profile.id.as_str(), ToolSetId::Rust, true).unwrap();
    assert_eq!(status.cage, Cage::Seatbelt);
    assert_eq!(status.scanned_at, 1_765_000_000);
    let rust_set = status.sets.iter().find(|s| s.id == ToolSetId::Rust).unwrap();
    assert!(rust_set.tools.iter().all(|t| t.enabled));

    let status = set_grant_in_core(&core, &cache, profile.id.as_str(), "rust/cargo", Grant::Always).unwrap();
    let cargo = status
        .sets
        .iter()
        .flat_map(|s| &s.tools)
        .find(|t| t.id == "rust/cargo")
        .unwrap();
    assert_eq!(cargo.grant, Grant::Always);
    assert_eq!(
        core.permissions
            .get_permission(
                &profile_subject(profile.id.as_str()),
                &tool_capability("rust/cargo")
            )
            .unwrap()
            .grant,
        Grant::Always
    );

    // Grant::Session NEVER persists to disk (disk stores Ask).
    let _ = set_grant_in_core(&core, &cache, profile.id.as_str(), "rust/cargo", Grant::Session).unwrap();
    assert_eq!(
        core.permissions
            .get_permission(
                &profile_subject(profile.id.as_str()),
                &tool_capability("rust/cargo")
            )
            .unwrap()
            .grant,
        Grant::Ask
    );

    // NoCage clamps Always back to Ask on disk.
    cache.seed_for_tests(Cage::None, sample_tools(), 1_765_000_001);
    let status = set_grant_in_core(&core, &cache, profile.id.as_str(), "rust/cargo", Grant::Always).unwrap();
    let cargo = status
        .sets
        .iter()
        .flat_map(|s| &s.tools)
        .find(|t| t.id == "rust/cargo")
        .unwrap();
    assert_eq!(cargo.grant, Grant::Ask);
}

#[test]
fn custom_tool_rejects_missing_sensitive_symlinks_and_bad_names() {
    let dir = safe_test_root();
    let data = dir.path().join("data");
    let fake_home = dir.path().join("home");
    let ssh_dir = fake_home.join(".ssh");
    let tools_dir = dir.path().join("tools");
    let bin = tools_dir.join("packer");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&ssh_dir).unwrap();
    fs::create_dir_all(&tools_dir).unwrap();
    make_exec(&bin);
    let ssh_bin = ssh_dir.join("evil");
    make_exec(&ssh_bin);
    let data_bin = data.join("inside-anclav");
    make_exec(&data_bin);
    let symlink_bin = tools_dir.join("linked-packer");
    std::os::unix::fs::symlink(&bin, &symlink_bin).unwrap();

    let canonical_home = fs::canonicalize(&fake_home).unwrap();
    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(37);
    let profile = core.profile_service().create("custom-bad", &mut rng).unwrap();
    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_tools(), 1_765_000_000);

    assert_eq!(
        add_custom_in_core_with_home(
            &core,
            &cache,
            profile.id.as_str(),
            CustomToolKind::Program,
            "/definitely/missing/bin",
            "missing",
            &canonical_home,
        )
        .unwrap_err()
        .code,
        Code::Missing
    );
    assert_eq!(
        add_custom_in_core_with_home(
            &core,
            &cache,
            profile.id.as_str(),
            CustomToolKind::Library,
            bin.to_str().unwrap(),
            "notdir",
            &canonical_home,
        )
        .unwrap_err()
        .code,
        Code::NotAFolder
    );
    let etc_path = if cfg!(target_os = "macos") {
        "/private/etc"
    } else {
        "/etc"
    };
    for (kind, bad_path, label) in [
        (CustomToolKind::Program, bin.to_str().unwrap(), "bad/name"),
        (CustomToolKind::Program, ssh_bin.to_str().unwrap(), "ssh_bin"),
        (CustomToolKind::Library, ssh_dir.to_str().unwrap(), "ssh_dir"),
        (CustomToolKind::Program, data_bin.to_str().unwrap(), "anclav_bin"),
        (CustomToolKind::Library, etc_path, "etc_dir"),
        (CustomToolKind::Program, symlink_bin.to_str().unwrap(), "sym_bin"),
    ] {
        assert_eq!(
            add_custom_in_core_with_home(
                &core,
                &cache,
                profile.id.as_str(),
                kind,
                bad_path,
                label,
                &canonical_home,
            )
            .unwrap_err()
            .code,
            Code::HostBuildTool,
            "expected rejection for {label} ({bad_path})"
        );
    }
}

#[test]
fn custom_tool_lifecycle_stores_canonical_rejects_duplicates_and_removes() {
    let dir = safe_test_root();
    let data = dir.path().join("data");
    let fake_home = dir.path().join("home");
    let tools_dir = dir.path().join("tools");
    let bin = tools_dir.join("packer");
    let bin_two = tools_dir.join("packer-v2");
    let lib_dir = dir.path().join("vendor-sdk");
    fs::create_dir_all(&data).unwrap();
    fs::create_dir_all(&fake_home).unwrap();
    fs::create_dir_all(&tools_dir).unwrap();
    fs::create_dir_all(&lib_dir).unwrap();
    make_exec(&bin);
    make_exec(&bin_two);

    let canonical_home = fs::canonicalize(&fake_home).unwrap();
    let core = test_core(&data);
    let mut rng = StdRng::seed_from_u64(38);
    let profile = core.profile_service().create("custom", &mut rng).unwrap();
    let cache = ToolsCache::default();
    cache.seed_for_tests(Cage::Seatbelt, sample_tools(), 1_765_000_000);

    let status = add_custom_in_core_with_home(
        &core,
        &cache,
        profile.id.as_str(),
        CustomToolKind::Program,
        bin.to_str().unwrap(),
        "packer",
        &canonical_home,
    )
    .unwrap();
    let canonical_bin = fs::canonicalize(&bin).unwrap();
    let custom_set = status.sets.iter().find(|s| s.id == ToolSetId::Custom).unwrap();
    assert_eq!(custom_set.tools.len(), 1);
    assert!(custom_set.tools[0].enabled && custom_set.tools[0].custom);
    assert_eq!(custom_set.tools[0].id, "custom/packer");
    assert_eq!(custom_set.tools[0].path, canonical_bin.to_str().unwrap());

    assert_eq!(
        add_custom_in_core_with_home(
            &core,
            &cache,
            profile.id.as_str(),
            CustomToolKind::Program,
            bin_two.to_str().unwrap(),
            "packer",
            &canonical_home,
        )
        .unwrap_err()
        .code,
        Code::HostBuildTool
    );
    let stored = core
        .permissions
        .custom_tools(&profile_subject(profile.id.as_str()))
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].path, canonical_bin.to_str().unwrap());

    let _ = add_custom_in_core_with_home(
        &core,
        &cache,
        profile.id.as_str(),
        CustomToolKind::Sdk,
        lib_dir.to_str().unwrap(),
        "vendor-sdk",
        &canonical_home,
    )
    .unwrap();
    let state = core.permissions.load().unwrap();
    let (enabled_tools, read_roots) = enabled_plan_from(&[], &state, &profile.id);
    assert_eq!(enabled_tools.len(), 1);
    assert_eq!(enabled_tools[0].id, "custom/packer");
    assert!(!read_roots.is_empty());

    let after = remove_custom_in_core(&core, &cache, profile.id.as_str(), "custom/packer").unwrap();
    let custom_set = after.sets.iter().find(|s| s.id == ToolSetId::Custom).unwrap();
    assert_eq!(custom_set.tools.len(), 1);
    assert_eq!(custom_set.tools[0].id, "custom/vendor-sdk");
    assert!(
        !core
            .permissions
            .get_permission(
                &profile_subject(profile.id.as_str()),
                &tool_capability("custom/packer")
            )
            .unwrap()
            .enabled
    );
}
