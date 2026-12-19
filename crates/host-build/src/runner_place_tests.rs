#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

#[test]
fn what_lies_in_the_home_is_cloned_once_and_again_only_when_it_changed() {
    let tmp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(tmp.path()).unwrap().join("home");
    let tools = home.join(".tools-of-alice");
    fs::create_dir_all(tools.join("bin")).unwrap();
    fs::write(tools.join("bin/tool"), "one").unwrap();
    let outside = fs::canonicalize(tmp.path()).unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    let base = tmp.path().join("scratch");
    let mut place = Place::new(&base, None).unwrap();
    let root = place.root().to_path_buf();
    let name = root.file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(name.len(), 32);
    assert!(name.bytes().all(|b| b.is_ascii_hexdigit()));

    assert_eq!(place.view(&outside, &home).unwrap(), outside);
    let first = place.view(&tools, &home).unwrap();
    assert!(first.starts_with(&root));
    assert!(!first.to_string_lossy().contains("alice"));
    assert_eq!(fs::read_to_string(first.join("bin/tool")).unwrap(), "one");
    assert_eq!(place.view(&tools, &home).unwrap(), first, "made once");
    assert_eq!(place.within(&tools.join("bin")).unwrap(), first.join("bin"));

    // A changed source (an entry added) gets a fresh clone; the old one goes.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(tools.join("new"), "two").unwrap();
    let second = place.view(&tools, &home).unwrap();
    assert_ne!(second, first);
    assert!(second.join("new").exists());
    assert!(!first.exists());

    drop(place);
    assert!(!root.exists(), "the place goes with the runner");
}

#[test]
fn a_file_keeps_its_name_a_folder_only_its_extension() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("Mine.app");
    fs::create_dir_all(&app).unwrap();
    let file = tmp.path().join("cargo");
    fs::write(&file, "").unwrap();
    assert_eq!(clone_name(&app), "d.app");
    assert_eq!(clone_name(tmp.path()), "d");
    assert_eq!(clone_name(&file), "cargo");
}

#[test]
fn no_link_of_a_clone_leads_back_into_the_home() {
    let tmp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(tmp.path()).unwrap().join("home");
    let toolchains = home.join(".rustup/toolchains");
    // `rustup toolchain link`: to a narrow tool place (followed and
    // readable) and to one elsewhere in the home (dropped: Full mode).
    let kept = home.join("Library/Developer/Toolchains/dev.xctoolchain");
    let elsewhere = home.join("src/rust/build");
    for build in [&kept, &elsewhere] {
        fs::create_dir_all(build.join("bin")).unwrap();
        fs::write(build.join("bin/rustc"), "rustc").unwrap();
    }
    fs::create_dir_all(toolchains.join("stable/bin")).unwrap();
    std::os::unix::fs::symlink(&kept, toolchains.join("dev")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, toolchains.join("mine")).unwrap();
    std::os::unix::fs::symlink(home.join("gone"), toolchains.join("stable/bin/old")).unwrap();
    std::os::unix::fs::symlink(toolchains.join("stable/bin"), toolchains.join("stable/again")).unwrap();
    let mut place = Place::new(&tmp.path().join("scratch"), None).unwrap();
    let clone = place.view(&toolchains, &home).unwrap();
    for (at, _, target) in links(&clone, &toolchains) {
        let text = target.to_string_lossy();
        assert!(
            !target.starts_with(&home) && !text.contains("home"),
            "{} still names the home",
            at.display()
        );
    }
    assert_eq!(fs::read_to_string(clone.join("dev/bin/rustc")).unwrap(), "rustc");
    assert!(
        fs::symlink_metadata(clone.join("mine")).is_err(),
        "a build elsewhere in the home is not followed"
    );
    assert!(
        fs::symlink_metadata(clone.join("stable/bin/old")).is_err(),
        "a link to a gone file goes"
    );
    let again = fs::canonicalize(clone.join("stable/again")).unwrap();
    assert!(again.starts_with(fs::canonicalize(&clone).unwrap()));
    assert!(fs::read_link(clone.join("stable/again")).unwrap().is_relative());
}

#[test]
fn case_variant_and_missing_home_paths_are_cloned_or_dropped_never_passed_raw() {
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let home = root.join("Users/alice");
    let existing = home.join("sdks/tool");
    fs::create_dir_all(existing.join("bin")).unwrap();
    fs::write(existing.join("bin/t"), "ok").unwrap();

    // Case-variant spelling of a missing home folder (never exists on either
    // case-sensitive or case-insensitive volumes) and of the existing folder.
    let missing_upper = PathBuf::from(
        home.join("missing-sdk")
            .display()
            .to_string()
            .replace("alice", "ALICE"),
    );
    let missing_bin = PathBuf::from(
        home.join("missing-bin")
            .display()
            .to_string()
            .replace("alice", "ALICE"),
    );
    let existing_upper = PathBuf::from(existing.display().to_string().replace("alice", "ALICE"));

    let mut cfg =
        LocalSandboxedMacConfig::new(root.join("scratch"), home.clone(), "alice".into(), "host".into());
    cfg.extra_readonly_roots = vec![existing.clone(), missing_upper.clone()];
    cfg.tool_search_path = format!(
        "/usr/bin:{}:{}:{}",
        existing_upper.join("bin").display(),
        missing_bin.display(),
        home.join("gone/bin").display()
    );

    let mut place = Place::new(&root.join("scratch"), None).unwrap();
    let (seen_cfg, _) = place.seen_config(&cfg, false).unwrap();

    assert_eq!(
        seen_cfg.extra_readonly_roots.len(),
        1,
        "missing home root dropped"
    );
    assert!(
        !seen_cfg.extra_readonly_roots[0]
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains("alice"),
        "existing home root cloned neutrally"
    );
    assert!(
        !seen_cfg.tool_search_path.to_ascii_lowercase().contains("alice"),
        "no raw or case-variant home path in PATH: {}",
        seen_cfg.tool_search_path
    );
    // Case-variant path into an existing cloned source maps into the clone.
    let mapped = place.within(&existing_upper.join("bin")).unwrap();
    assert!(mapped.starts_with(place.root()));
}
