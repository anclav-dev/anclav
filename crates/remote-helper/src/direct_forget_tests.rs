use std::fs;
use std::path::Path;

use super::*;

struct Stopped;
impl Units for Stopped {
    fn state(&self, _: &str) -> Result<String> {
        Ok("inactive".into())
    }
    fn start(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn stop(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn stop_lock(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    fn fifo(&self, _: &Path) -> Result<()> {
        unreachable!()
    }
}

fn places(dir: &Path) -> Places {
    Places {
        data: dir.join("data"),
        runs: dir.join("runs"),
    }
}

/// A home as a Direct VPS profile leaves it: signed in to sites in its
/// browser and to three harnesses, with the person's own files beside.
fn used_home(home: &Path) {
    for (path, text) in [
        (format!("{BROWSER_DATA_DIR}/cookies.sqlite"), "session"),
        (format!("{BROWSER_DATA_DIR}/logins.json"), "saved logins"),
        (format!("{BROWSER_ADDONS_DIR}/ext/manifest.json"), "{}"),
        (format!("{HARNESSES_DIR}/claude/1.0/claude"), "bin"),
        (".claude/.credentials.json".to_owned(), "secret-value"),
        (".claude/settings.json".to_owned(), "the person's"),
        (".codex/auth.json".to_owned(), "secret-value"),
        (
            ".gemini/antigravity-cli/antigravity-oauth-token".to_owned(),
            "secret-value",
        ),
        (".gemini/antigravity-cli/settings.json".to_owned(), "the person's"),
        ("work/repo/README.md".to_owned(), "keep me"),
        (".ssh/authorized_keys".to_owned(), "ssh-ed25519 AAAA"),
    ] {
        let at = home.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    fs::create_dir_all(home.join(BIN_DIR)).unwrap();
    std::os::unix::fs::symlink(
        home.join(HARNESSES_DIR).join("claude/1.0/claude"),
        home.join(BIN_DIR).join("claude"),
    )
    .unwrap();
    fs::write(home.join(BIN_DIR).join("mine"), "the person's").unwrap();
}

#[test]
fn forgetting_a_direct_profile_takes_its_browser_and_sign_ins_and_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    used_home(&home);
    let places = places(dir.path());
    fs::create_dir_all(places.profile("shop")).unwrap();

    forget_direct(&places, "shop", &Stopped, Some(&home)).unwrap();

    for gone in [
        BROWSER_DATA_DIR,
        BROWSER_ADDONS_DIR,
        HARNESSES_DIR,
        ".claude/.credentials.json",
        ".codex/auth.json",
        ".gemini/antigravity-cli/antigravity-oauth-token",
        ".local/bin/claude",
    ] {
        assert!(fs::symlink_metadata(home.join(gone)).is_err(), "{gone} stayed");
    }
    for kept in [
        ".claude/settings.json",
        ".gemini/antigravity-cli/settings.json",
        "work/repo/README.md",
        ".ssh/authorized_keys",
        ".local/bin/mine",
    ] {
        assert!(home.join(kept).is_file(), "{kept} went");
    }
    assert!(!places.profile("shop").exists());
}

#[test]
fn a_new_profile_never_starts_in_a_deleted_ones_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let places = places(dir.path());
    used_home(&home);

    let refused = check_new(&places, "research", &home).unwrap_err().to_string();
    assert!(refused.contains("~/.claude/.credentials.json"), "{refused}");
    assert!(!refused.contains("secret-value"), "never what a file holds");
    assert!(
        !home.join(BROWSER_DATA_DIR).exists(),
        "a deleted profile's browser data is removed"
    );

    fs::remove_file(home.join(".claude/.credentials.json")).unwrap();
    fs::remove_file(home.join(".codex/auth.json")).unwrap();
    let refused = check_new(&places, "research", &home).unwrap_err().to_string();
    assert!(refused.contains("antigravity-oauth-token"), "{refused}");
    fs::remove_file(home.join(".gemini/antigravity-cli/antigravity-oauth-token")).unwrap();
    check_new(&places, "research", &home).unwrap();
}

#[test]
fn another_profiles_browser_data_is_never_taken_over() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let places = places(dir.path());
    fs::create_dir_all(home.join(BROWSER_DATA_DIR)).unwrap();
    fs::create_dir_all(places.profile("shop")).unwrap();
    let refused = check_new(&places, "research", &home).unwrap_err().to_string();
    assert!(refused.contains("profile shop"), "{refused}");
    assert!(home.join(BROWSER_DATA_DIR).exists(), "nothing of it was removed");
}

#[test]
fn forgetting_a_direct_profile_also_cleans_legacy_harness_root_and_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let sys_bin = dir.path().join("sys-bin");
    fs::create_dir_all(&sys_bin).unwrap();
    let legacy_bin = home.join(LEGACY_HARNESSES_DIR).join("codex/1.0/codex");
    fs::create_dir_all(legacy_bin.parent().unwrap()).unwrap();
    fs::write(&legacy_bin, "#!/bin/sh\n").unwrap();
    fs::create_dir_all(home.join(BIN_DIR)).unwrap();
    std::os::unix::fs::symlink(&legacy_bin, home.join(BIN_DIR).join("codex")).unwrap();
    std::os::unix::fs::symlink(&legacy_bin, sys_bin.join("codex")).unwrap();

    forget_home_with_system_bin(&home, &sys_bin).unwrap();

    assert!(fs::symlink_metadata(home.join(BIN_DIR).join("codex")).is_err());
    assert!(fs::symlink_metadata(sys_bin.join("codex")).is_err());
    assert!(!home.join(LEGACY_HARNESSES_DIR).exists());
    assert!(!home.join(".local/share/anclav").exists());
}
