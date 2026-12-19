#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::fs::symlink;

use tempfile::TempDir;

use super::*;
use crate::discover_version::version_in_path;

fn program(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn app(apps: &Path, bundle: &str, exe: &str, version: &str) -> PathBuf {
    let app = apps.join(bundle);
    program(&app.join("Contents/MacOS").join(exe));
    fs::write(
        app.join("Contents/Info.plist"),
        format!(
            "<?xml version=\"1.0\"?><plist><dict><key>CFBundleExecutable</key><string>{exe}</string>\
             <key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
        ),
    )
    .unwrap();
    app
}

fn probe(root: &Path, path_dirs: Vec<PathBuf>) -> Probe {
    Probe {
        home: root.join("home"),
        path_dirs,
        apple_developer_dir: None,
        apple_sdks: false,
        fixed_places: false,
        applications: root.join("Applications"),
        rustup_home: None,
        java_home: None,
        macos_stub_dir: None,
    }
}

#[test]
fn finds_programs_on_path_apps_and_managers_with_their_versions() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let node = root.join("home/.nvm/versions/node/v22.12.0/bin/node");
    program(&node);
    let cellar = root.join("brew/Cellar/git/2.47.1/bin/git");
    program(&cellar);
    fs::create_dir_all(root.join("brew/bin")).unwrap();
    symlink(&cellar, root.join("brew/bin/git")).unwrap();
    fs::create_dir_all(root.join("home/.rustup/toolchains/stable-aarch64-apple-darwin")).unwrap();
    let blender = app(&root.join("Applications"), "Blender.app", "Blender", "4.3.2");

    let found = discover(&probe(
        &root,
        vec![node.parent().unwrap().to_path_buf(), root.join("brew/bin")],
    ));
    let by_id = |id: &str| found.iter().find(|t| t.id == id).cloned();

    let node = by_id("node/node").unwrap();
    assert_eq!(node.version.as_deref(), Some("22.12.0"));
    assert_eq!(
        node.read_root,
        root.join("home/.nvm/versions/node/v22.12.0"),
        "the install, not its bin"
    );
    let git = by_id("common/git").unwrap();
    assert_eq!(git.version.as_deref(), Some("2.47.1"));
    assert_eq!(git.path, root.join("brew/bin/git"), "found where PATH names it");
    let rustup = by_id("rust/rustup").unwrap();
    assert_eq!(rustup.kind, ToolKind::Manager);
    assert_eq!(rustup.read_root, root.join("home/.rustup/toolchains"));
    let blender_tool = by_id("blender/Blender").unwrap();
    assert_eq!(
        blender_tool.path,
        blender.join("Contents/MacOS/Blender"),
        "an app runs its own program"
    );
    assert_eq!(blender_tool.read_root, blender);
    assert_eq!(blender_tool.version.as_deref(), Some("4.3.2"));
    assert!(by_id("rust/cargo").is_none(), "nothing found that is not there");
}

#[test]
fn a_file_without_an_execute_bit_or_a_folder_is_not_a_program() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let bin = root.join("bin");
    fs::create_dir_all(bin.join("cargo")).unwrap();
    fs::write(bin.join("rustc"), "").unwrap();
    assert!(discover(&probe(&root, vec![bin])).is_empty());
}

#[test]
fn versions_come_from_folder_names_never_from_program_names() {
    assert_eq!(
        version_in_path(Path::new("/p/versions/3.11.11/bin/python3")).as_deref(),
        Some("3.11.11")
    );
    assert_eq!(
        version_in_path(Path::new("/sdks/MacOSX15.2.sdk")).as_deref(),
        Some("15.2")
    );
    assert_eq!(version_in_path(Path::new("/opt/homebrew/bin/python3.13")), None);
    assert_eq!(version_in_path(Path::new("/usr/bin/git")), None);
    assert_eq!(version_in_path(Path::new("/x/1..2/bin/y")), None);
}

#[test]
fn a_tool_of_the_persons_own_is_checked_and_named_plainly() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let packer = root.join("tools/bin/packer");
    program(&packer);
    let sdk = root.join("sdks/console-sdk");
    fs::create_dir_all(&sdk).unwrap();

    let tool = custom_tool(ToolKind::Program, &packer, "packer").unwrap();
    assert_eq!(tool.id, "custom/packer");
    assert!(tool.custom);
    assert_eq!(tool.read_root, root.join("tools"));
    assert!(custom_tool(ToolKind::Sdk, &sdk, "console-sdk").is_some());
    assert!(
        custom_tool(ToolKind::Program, &sdk, "console-sdk").is_none(),
        "a folder is no program"
    );
    assert!(
        custom_tool(ToolKind::Library, &packer, "packer").is_none(),
        "a file is no library folder"
    );
    assert!(
        custom_tool(ToolKind::Program, &packer, "../packer").is_none(),
        "names stay plain"
    );
    assert!(custom_tool(ToolKind::Program, &root.join("missing"), "x").is_none());
}

#[test]
fn program_root_never_climbs_into_home_cargo_or_local() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("home");
    let cargo = home.join(".cargo/bin/cargo");
    let uv = home.join(".local/bin/uv");
    let home_bin_tool = home.join("bin/ninja");
    let direct_home = home.join("direct");
    for p in [&cargo, &uv, &home_bin_tool, &direct_home] {
        program(p);
    }

    let found = discover(&probe(
        &root,
        vec![home.join(".cargo/bin"), home.join(".local/bin"), home.join("bin")],
    ));
    let by_id = |id: &str| found.iter().find(|t| t.id == id).cloned().unwrap();

    assert_eq!(by_id("rust/cargo").read_root, home.join(".cargo/bin"));
    assert_eq!(by_id("python/uv").read_root, home.join(".local/bin"));
    assert_eq!(by_id("common/ninja").read_root, home.join("bin"));
    assert_eq!(program_root(&direct_home, Some(&home)), direct_home);
    assert_eq!(
        program_root(Path::new("/opt/homebrew/bin/tool"), Some(&home)),
        Path::new("/opt/homebrew/bin")
    );
    assert_eq!(
        program_root(Path::new("/usr/local/bin/tool"), Some(&home)),
        Path::new("/usr/local/bin/tool")
    );
}

#[test]
fn macos_java_stub_without_jdk_is_skipped_and_later_homebrew_java_is_found() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let stub_bin = root.join("usr/bin");
    program(&stub_bin.join("java"));

    // Only the Apple `/usr/bin/java` stub exists and no JDK is installed -> not found.
    let mut p = probe(&root, vec![stub_bin.clone()]);
    p.macos_stub_dir = Some(stub_bin.clone());
    assert!(
        discover(&p).iter().all(|t| t.id != "java/java"),
        "raw macOS /usr/bin/java stub without a JDK must not be reported"
    );

    // Real Homebrew OpenJDK later on PATH is found once the stub is skipped.
    let brew_java = root.join("opt/homebrew/Cellar/openjdk/21.0.4/bin/java");
    program(&brew_java);
    let brew_bin = root.join("opt/homebrew/bin");
    fs::create_dir_all(&brew_bin).unwrap();
    symlink(&brew_java, brew_bin.join("java")).unwrap();

    p.path_dirs = vec![stub_bin, brew_bin.clone()];
    let java = discover(&p).into_iter().find(|t| t.id == "java/java").unwrap();
    assert_eq!(java.path, brew_bin.join("java"));
    assert_eq!(java.read_root, root.join("opt/homebrew/Cellar/openjdk/21.0.4"));
    assert_eq!(java.version.as_deref(), Some("21.0.4"));
}

#[test]
fn macos_java_stub_resolves_real_jdk_from_java_home_or_user_jvm_bundle() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let stub_bin = root.join("usr/bin");
    program(&stub_bin.join("java"));

    // Real JDK via `JAVA_HOME`: returns `(jdk_home/bin/java, read_root = jdk_home)`.
    let jdk_home = root.join("jdks/21.0.5");
    program(&jdk_home.join("bin/java"));
    let mut p = probe(&root, vec![stub_bin.clone()]);
    p.macos_stub_dir = Some(stub_bin.clone());
    p.java_home = Some(jdk_home.clone());
    let java = discover(&p).into_iter().find(|t| t.id == "java/java").unwrap();
    assert_eq!(java.path, jdk_home.join("bin/java"));
    assert_eq!(java.read_root, jdk_home);
    assert_eq!(java.version.as_deref(), Some("21.0.5"));

    // Real JDK via `~/Library/Java/JavaVirtualMachines/*/Contents/Home/bin/java`.
    let bundle_home = root.join("home/Library/Java/JavaVirtualMachines/temurin-17.jdk/Contents/Home");
    program(&bundle_home.join("bin/java"));
    p.java_home = None;
    let java = discover(&p).into_iter().find(|t| t.id == "java/java").unwrap();
    assert_eq!(java.path, bundle_home.join("bin/java"));
    assert_eq!(java.read_root, bundle_home);
}

#[test]
fn macos_xcodebuild_stub_requires_xcode_not_clt_only() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let stub_bin = root.join("usr/bin");
    for name in ["xcodebuild", "xcrun", "swift", "python3", "git", "make"] {
        program(&stub_bin.join(name));
    }

    // CLT-only developer dir: has git/make/python3/swift, but NO xcodebuild.
    let clt_dir = root.join("Library/Developer/CommandLineTools");
    for name in ["git", "make", "python3"] {
        program(&clt_dir.join("usr/bin").join(name));
    }
    program(&clt_dir.join("Toolchains/XcodeDefault.xctoolchain/usr/bin/swift"));

    let mut p = probe(&root, vec![stub_bin.clone()]);
    p.macos_stub_dir = Some(stub_bin.clone());
    p.apple_developer_dir = Some(clt_dir);

    let found_ids: Vec<String> = discover(&p).into_iter().map(|t| t.id).collect();
    assert!(!found_ids.contains(&"apple/xcodebuild".to_owned()));
    assert!(found_ids.contains(&"apple/xcrun".to_owned()));
    assert!(found_ids.contains(&"apple/swift".to_owned()));
    assert!(found_ids.contains(&"python/python3".to_owned()));
    assert!(found_ids.contains(&"common/git".to_owned()));
    assert!(found_ids.contains(&"common/make".to_owned()));

    // Full Xcode developer dir: has `usr/bin/xcodebuild` -> xcodebuild is reported.
    let xcode_dir = root.join("Applications/Xcode.app/Contents/Developer");
    program(&xcode_dir.join("usr/bin/xcodebuild"));
    p.apple_developer_dir = Some(xcode_dir);

    let found_ids: Vec<String> = discover(&p).into_iter().map(|t| t.id).collect();
    assert!(found_ids.contains(&"apple/xcodebuild".to_owned()));
}

#[test]
fn macos_xcselect_stubs_are_skipped_without_developer_dir() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let stub_bin = root.join("usr/bin");
    for name in ["xcodebuild", "xcrun", "swift", "python3", "git", "make"] {
        program(&stub_bin.join(name));
    }

    let mut p = probe(&root, vec![stub_bin.clone()]);
    p.macos_stub_dir = Some(stub_bin);
    p.apple_developer_dir = None;

    let found_ids: Vec<String> = discover(&p).into_iter().map(|t| t.id).collect();
    for id in [
        "apple/xcodebuild",
        "apple/xcrun",
        "apple/swift",
        "python/python3",
        "common/git",
        "common/make",
    ] {
        assert!(
            !found_ids.contains(&id.to_owned()),
            "{id} must be skipped without developer dir"
        );
    }
}

#[test]
fn empty_rustup_toolchains_is_not_reported_and_rustup_home_is_honored() {
    let tmp = TempDir::new().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let default_toolchains = root.join("home/.rustup/toolchains");
    fs::create_dir_all(&default_toolchains).unwrap();

    // Empty `~/.rustup/toolchains` (or only hidden files like `.DS_Store`) is not installed.
    assert!(
        discover(&probe(&root, vec![]))
            .iter()
            .all(|t| t.id != "rust/rustup")
    );
    fs::write(default_toolchains.join(".DS_Store"), b"").unwrap();
    assert!(
        discover(&probe(&root, vec![]))
            .iter()
            .all(|t| t.id != "rust/rustup")
    );

    // Custom `RUSTUP_HOME` with a real toolchain entry is reported.
    let custom_rustup = root.join("custom-rustup");
    fs::create_dir_all(custom_rustup.join("toolchains/stable-x86_64-unknown-linux-gnu")).unwrap();
    let mut p = probe(&root, vec![]);
    p.rustup_home = Some(custom_rustup.clone());
    let rustup = discover(&p).into_iter().find(|t| t.id == "rust/rustup").unwrap();
    assert_eq!(rustup.read_root, custom_rustup.join("toolchains"));
}
