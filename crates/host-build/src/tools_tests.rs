#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::os::unix::fs::symlink;

use tempfile::TempDir;

use super::*;

fn program(dir: &Path, name: &str, mode: u32) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    path
}

#[test]
fn the_developer_directory_and_its_toolchain_answer_for_any_of_their_programs() {
    let tmp = TempDir::new().unwrap();
    let dev = tmp.path().join("Developer");
    program(&dev.join("usr/bin"), "xcodebuild", 0o755);
    program(&dev.join(DEFAULT_TOOLCHAIN_BIN), "swiftc", 0o755);
    program(&dev.join("usr/bin"), "notes.txt", 0o644);
    let tools = DeveloperTools::new(Some(&dev), None);

    let found = tools.find("xcodebuild").unwrap();
    assert!(!found.rust_toolchain);
    assert_eq!(
        found.path,
        fs::canonicalize(&dev).unwrap().join("usr/bin/xcodebuild")
    );
    assert!(tools.find("swiftc").is_some());
    assert_eq!(tools.find("notes.txt"), None, "not executable");
    assert_eq!(tools.find("missing"), None);
}

#[test]
fn names_that_are_paths_or_odd_are_never_looked_up() {
    let tmp = TempDir::new().unwrap();
    let dev = tmp.path().join("Developer");
    program(&dev.join("usr/bin"), "tool", 0o755);
    program(&dev.join("usr"), "outside", 0o755);
    let tools = DeveloperTools::new(Some(&dev), None);
    for bad in [
        "../outside",
        "",
        "-tool",
        ".tool",
        "usr/bin/tool",
        "/usr/bin/xcrun",
        "a b",
    ] {
        assert_eq!(tools.find(bad), None, "{bad}");
    }
}

#[test]
fn a_link_leaving_the_developer_directory_is_not_a_developer_tool() {
    let tmp = TempDir::new().unwrap();
    let dev = tmp.path().join("Developer");
    let bin = dev.join("usr/bin");
    let clang = program(&bin, "clang", 0o755);
    symlink(&clang, bin.join("cc")).unwrap();
    let elsewhere = program(&tmp.path().join("elsewhere"), "secret-tool", 0o755);
    symlink(&elsewhere, bin.join("escape")).unwrap();
    let tools = DeveloperTools::new(Some(&dev), None);
    assert!(tools.find("cc").is_some(), "a link within the directory is fine");
    assert_eq!(tools.find("escape"), None);
}

#[test]
fn of_the_cargo_home_only_rustups_programs_count_and_they_are_the_rust_toolchain() {
    let tmp = TempDir::new().unwrap();
    let home = tmp.path().join("cargo");
    let bin = home.join("bin");
    program(&bin, "cargo", 0o755);
    program(&bin, "cargo-installed-by-the-person", 0o755);
    let tools = DeveloperTools::new(None, Some(&home));
    assert!(tools.find("cargo").unwrap().rust_toolchain);
    assert_eq!(tools.find("cargo-installed-by-the-person"), None);
    assert_eq!(tools.find("xcrun"), None, "no developer directory, no launcher");
}

#[test]
fn nothing_configured_finds_nothing_and_an_added_folder_counts_whole() {
    let tmp = TempDir::new().unwrap();
    assert_eq!(DeveloperTools::default().find("xcrun"), None);
    let dir = tmp.path().join("toolchain");
    program(&dir, "mytool", 0o755);
    let tools = DeveloperTools::default().with_dir(&dir);
    assert!(tools.find("mytool").is_some());
}
