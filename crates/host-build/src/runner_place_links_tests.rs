#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

/// A home `…/Users/alice` with a tool folder, a rustup folder and a private one.
fn layout() -> (tempfile::TempDir, Home, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("Users/alice");
    for dir in [".tools/bin", ".tools/lib/y", ".rustup/toolchains/dev", ".ssh"] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }
    (tmp, Home::of(&home), home.join(".tools"))
}

/// `../` as many times as `dir` is deep: from it to the top.
fn to_top(dir: &Path) -> String {
    "../".repeat(dir.components().count() - 1)
}

#[test]
fn a_target_inside_the_source_becomes_the_shortest_relative_path_however_it_was_spelled() {
    let (_tmp, home, source) = layout();
    let link = source.join("bin/x");
    let inside = PathBuf::from("../lib/y");
    let real = source.join("lib/y").display().to_string();
    // Climbing to the top and back down through the user's name.
    let climbing = PathBuf::from(format!(
        "{}{}",
        to_top(&source.join("bin")),
        real.trim_start_matches('/')
    ));
    assert_eq!(
        relink(&link, &climbing, &source, &home),
        Relink::To(inside.clone())
    );
    // Another letter case (the same folder on a case-insensitive volume, none on
    // a case-sensitive one: never kept as spelled), and the data volume's real path.
    let upper = PathBuf::from(real.replace("alice", "ALICE"));
    let expected = if upper.exists() {
        Relink::To(inside.clone())
    } else {
        Relink::Drop
    };
    assert_eq!(relink(&link, &upper, &source, &home), expected);
    let data = Path::new("/System/Volumes/Data").join(real.trim_start_matches('/'));
    if data.exists() {
        assert_eq!(relink(&link, &data, &source, &home), Relink::To(inside));
    }
}

#[test]
fn into_the_home_only_a_developer_tool_place_is_followed() {
    let (_tmp, home, source) = layout();
    let link = source.join("bin/x");
    let toolchain = home.path.join(".rustup/toolchains/dev");
    assert_eq!(
        relink(&link, &toolchain, &source, &home),
        Relink::Follow(toolchain)
    );
    for private in [
        home.path.join(".ssh"),
        home.path.clone(),
        home.path.parent().unwrap().to_path_buf(),
    ] {
        assert_eq!(
            relink(&link, &private, &source, &home),
            Relink::Drop,
            "{}",
            private.display()
        );
    }
    // Gone, but spelled through the home: dropped all the same.
    assert_eq!(
        relink(&link, &home.path.join("gone"), &source, &home),
        Relink::Drop
    );
}

#[test]
fn only_narrow_program_subpaths_are_followed_never_whole_manager_or_xcode_user_dirs() {
    let (_tmp, home, source) = layout();
    let link = source.join("bin/x");

    for dir in [
        ".cargo/bin",
        ".rustup/toolchains/stable",
        ".rustup/builds/stage1",
        "Library/Developer/Toolchains/swift.xctoolchain",
        "Library/Developer/Xcode/DerivedData",
        "Library/Developer/Xcode/UserData/Provisioning Profiles",
        "Library/Developer/CoreSimulator/Devices",
        "Applications/Xcode.app/Contents/Developer",
        "Applications/Safari.app",
        ".pyenv/versions/3.12.1",
        ".nvm/versions/node/v22",
        ".sdkman/candidates/java/21",
        ".asdf/installs/nodejs/22",
        ".volta/tools/image/node/22",
        ".local/share/mise/installs/python/3.12",
    ] {
        fs::create_dir_all(home.path.join(dir)).unwrap();
    }
    fs::write(home.path.join(".cargo/credentials.toml"), "token").unwrap();
    fs::write(home.path.join(".cargo/bin/rustc"), "bin").unwrap();

    for refused in [
        ".cargo",
        ".cargo/credentials.toml",
        ".cargo/bin",
        ".rustup",
        ".rustup/toolchains",
        ".rustup/builds/stage1",
        "Library/Developer",
        "Library/Developer/Toolchains",
        "Library/Developer/Xcode/DerivedData",
        "Library/Developer/Xcode/UserData/Provisioning Profiles",
        "Library/Developer/CoreSimulator/Devices",
        "Applications/Safari.app",
        ".pyenv",
        ".pyenv/versions",
        ".nvm",
        ".nvm/versions/node",
        ".sdkman",
        ".sdkman/candidates/java",
        ".asdf",
        ".asdf/installs/nodejs",
        ".volta",
        ".volta/tools/image/node",
        ".local/share/mise",
        ".local/share/mise/installs/python",
    ] {
        let target = home.path.join(refused);
        assert_eq!(
            relink(&link, &target, &source, &home),
            Relink::Drop,
            "must refuse {refused}"
        );
    }

    for allowed in [
        ".cargo/bin/rustc",
        ".rustup/toolchains/stable",
        "Library/Developer/Toolchains/swift.xctoolchain",
        "Applications/Xcode.app",
        ".pyenv/versions/3.12.1",
        ".nvm/versions/node/v22",
        ".sdkman/candidates/java/21",
        ".asdf/installs/nodejs/22",
        ".volta/tools/image/node/22",
        ".local/share/mise/installs/python/3.12",
    ] {
        let target = home.path.join(allowed);
        assert_eq!(
            relink(&link, &target, &source, &home),
            Relink::Follow(target),
            "must allow {allowed}"
        );
    }
}

#[test]
fn outside_the_home_a_link_stays_or_is_spelled_by_its_real_path() {
    let (_tmp, home, source) = layout();
    let link = source.join("bin/x");
    assert_eq!(relink(&link, Path::new("/bin/sh"), &source, &home), Relink::Keep);
    assert_eq!(
        relink(&link, Path::new("/nowhere/at/all"), &source, &home),
        Relink::Keep
    );
    let climbing = PathBuf::from(format!("{}bin/sh", to_top(&source.join("bin"))));
    assert_eq!(
        relink(&link, &climbing, &source, &home),
        Relink::To(fs::canonicalize("/bin/sh").unwrap())
    );
}

#[test]
fn every_link_of_a_clone_is_found_without_following_it() {
    let tmp = tempfile::tempdir().unwrap();
    let clone = tmp.path().join("clone");
    fs::create_dir_all(clone.join("a/b")).unwrap();
    symlink("/nowhere", clone.join("a/b/x")).unwrap();
    symlink(tmp.path(), clone.join("loop")).unwrap();
    let found = links(&clone, Path::new("/src"));
    let mut names: Vec<_> = found.iter().map(|(_, in_source, _)| in_source.clone()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![PathBuf::from("/src/a/b/x"), PathBuf::from("/src/loop")]
    );
}

#[test]
fn a_change_a_few_levels_down_changes_the_fingerprint() {
    let tmp = tempfile::tempdir().unwrap();
    let deep = tmp.path().join("t/lib/rustlib");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("components"), "rustc").unwrap();
    let before = fingerprint(&tmp.path().join("t"));
    assert_eq!(before, fingerprint(&tmp.path().join("t")));
    fs::write(deep.join("components"), "rustc\nrust-src").unwrap();
    assert_ne!(before, fingerprint(&tmp.path().join("t")));
}
