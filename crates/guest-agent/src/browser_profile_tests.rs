use std::fs;
use std::path::Path;

use anclav_domain::LEGACY_TAB_SLEEPER_REL_DIR;

use super::*;

/// Our own ids, which chown to needs no root.
fn me(dir: &Path) -> (u32, u32) {
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(dir).unwrap();
    (m.uid(), m.gid())
}

#[test]
fn a_never_started_browsers_folder_is_made_as_its_first_start_would() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let dir = folder(home.path(), uid, gid).unwrap();
    assert_eq!(dir, home.path().join(PROFILE_SUBDIR));
    assert!(
        dir.is_dir() && fs::read_dir(&dir).unwrap().next().is_none(),
        "empty"
    );
    prepare(home.path(), uid, gid, "").unwrap();
    assert!(
        dir.join("prefs.js").exists(),
        "a later start still gives its settings once"
    );
    assert_eq!(folder(home.path(), uid, gid).unwrap(), dir);
}

#[test]
fn ours_and_the_personas_come_back_every_start_a_normal_browsers_once() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    prepare(home.path(), uid, gid, "user_pref(\"browser.startup.page\", 3);\n").unwrap();
    let profile = home.path().join(PROFILE_SUBDIR);
    let prefs = profile.join("prefs.js");
    assert!(
        fs::read_to_string(&prefs)
            .unwrap()
            .contains("\"signon.rememberSignons\", true")
    );
    // The person turned saved passwords off; the browser saved it.
    fs::write(&prefs, "user_pref(\"signon.rememberSignons\", false);\n").unwrap();
    fs::write(profile.join("user.js"), "changed").unwrap();
    let other = "user_pref(\"browser.startup.page\", 0);\n";
    prepare(home.path(), uid, gid, other).unwrap();
    assert_eq!(
        fs::read_to_string(&prefs).unwrap(),
        "user_pref(\"signon.rememberSignons\", false);\n",
        "given once"
    );
    assert_eq!(
        fs::read_to_string(profile.join("user.js")).unwrap(),
        format!("{PREFS}{}{other}", download_dir_prefs(home.path()))
    );
}

#[test]
fn prepare_creates_english_downloads_and_xdg_config_and_rejects_symlinks() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    prepare(home.path(), uid, gid, "").unwrap();

    let downloads = home.path().join("Downloads");
    assert!(downloads.is_dir());
    let dirs_file = home.path().join(".config/user-dirs.dirs");
    let conf_file = home.path().join(".config/user-dirs.conf");
    assert_eq!(fs::read_to_string(&dirs_file).unwrap(), XDG_USER_DIRS);
    assert_eq!(fs::read_to_string(&conf_file).unwrap(), XDG_USER_DIRS_CONF);

    // Idempotent second call succeeds and leaves content intact.
    ensure_xdg_dirs(home.path(), uid, gid).unwrap();

    // Replacing user-dirs.dirs with a symlink is rejected safely.
    let target = home.path().join("target.txt");
    fs::write(&target, "untouched").unwrap();
    fs::remove_file(&dirs_file).unwrap();
    std::os::unix::fs::symlink(&target, &dirs_file).unwrap();
    assert!(ensure_xdg_dirs(home.path(), uid, gid).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");

    // Replacing .config itself with a symlink to another directory is also rejected.
    let other_home = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), other_home.path().join(".config")).unwrap();
    assert!(ensure_xdg_dirs(other_home.path(), uid, gid).is_err());
    assert!(!outside.path().join("user-dirs.dirs").exists());
}

#[test]
fn folder_and_prepare_refuse_symlinks_in_profile_dir_and_files() {
    let outside = tempfile::tempdir().unwrap();
    let target_file = outside.path().join("sensitive.txt");
    fs::write(&target_file, "secret-data").unwrap();

    // 1. Symlink at `.local/share/browser` is refused by both `folder()` and `prepare()`.
    let h1 = tempfile::tempdir().unwrap();
    let (uid, gid) = me(h1.path());
    fs::create_dir_all(h1.path().join(".local/share")).unwrap();
    std::os::unix::fs::symlink(outside.path(), h1.path().join(PROFILE_SUBDIR)).unwrap();
    assert!(folder(h1.path(), uid, gid).is_err());
    assert!(prepare(h1.path(), uid, gid, "").is_err());
    assert!(!outside.path().join("user.js").exists());

    // 2. Symlink at ancestor `.local` is refused.
    let h2 = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), h2.path().join(".local")).unwrap();
    assert!(folder(h2.path(), uid, gid).is_err());
    assert!(prepare(h2.path(), uid, gid, "").is_err());

    // 3. Symlink at `user.js` is refused and target is untouched.
    let h3 = tempfile::tempdir().unwrap();
    let dir3 = folder(h3.path(), uid, gid).unwrap();
    std::os::unix::fs::symlink(&target_file, dir3.join("user.js")).unwrap();
    assert!(prepare(h3.path(), uid, gid, "").is_err());
    assert_eq!(fs::read_to_string(&target_file).unwrap(), "secret-data");

    // 4. Symlink at `prefs.js` is refused and target is untouched.
    let h4 = tempfile::tempdir().unwrap();
    let dir4 = folder(h4.path(), uid, gid).unwrap();
    std::os::unix::fs::symlink(&target_file, dir4.join("prefs.js")).unwrap();
    assert!(prepare(h4.path(), uid, gid, "").is_err());
    assert_eq!(fs::read_to_string(&target_file).unwrap(), "secret-data");

    // 5. Symlink at `.settings-given` (both existing target and dangling) is refused.
    let h5 = tempfile::tempdir().unwrap();
    let dir5 = folder(h5.path(), uid, gid).unwrap();
    std::os::unix::fs::symlink(&target_file, dir5.join(KEPT_MARK)).unwrap();
    assert!(prepare(h5.path(), uid, gid, "").is_err());
    assert_eq!(fs::read_to_string(&target_file).unwrap(), "secret-data");

    let dangling_target = outside.path().join("must-not-be-created");
    fs::remove_file(dir5.join(KEPT_MARK)).unwrap();
    std::os::unix::fs::symlink(&dangling_target, dir5.join(KEPT_MARK)).unwrap();
    assert!(prepare(h5.path(), uid, gid, "").is_err());
    assert!(!dangling_target.exists());
}

#[test]
fn prepare_tab_sleeper_writes_extension_clears_when_disabled_and_refuses_symlinks() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let profile = home.path().join(PROFILE_SUBDIR);
    let chrome_css = profile.join("chrome/userChrome.css");

    // Disabled on a fresh profile leaves chrome/userChrome.css absent.
    prepare_tab_sleeper(home.path(), uid, gid, 0).unwrap();
    assert!(!chrome_css.exists());
    assert!(!home.path().join(TAB_SLEEPER_REL_DIR).exists());

    // Enabled writes manifest.json, background.js, and userChrome.css.
    prepare_tab_sleeper(home.path(), uid, gid, 15).unwrap();
    let ext_dir = home.path().join(TAB_SLEEPER_REL_DIR);
    assert_eq!(
        fs::read_to_string(ext_dir.join("manifest.json")).unwrap(),
        tab_sleeper_manifest_json()
    );
    assert_eq!(
        fs::read_to_string(ext_dir.join("background.js")).unwrap(),
        tab_sleeper_background_js(15)
    );
    assert_eq!(
        fs::read_to_string(&chrome_css).unwrap(),
        DISCARDED_TAB_USER_CHROME_CSS
    );

    // Disabling clears existing userChrome.css to empty string.
    prepare_tab_sleeper(home.path(), uid, gid, 0).unwrap();
    assert_eq!(fs::read_to_string(&chrome_css).unwrap(), "");

    // Symlink at userChrome.css is refused on both enable and disable.
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.css");
    fs::write(&secret, "keep").unwrap();
    fs::remove_file(&chrome_css).unwrap();
    std::os::unix::fs::symlink(&secret, &chrome_css).unwrap();
    assert!(prepare_tab_sleeper(home.path(), uid, gid, 15).is_err());
    assert!(prepare_tab_sleeper(home.path(), uid, gid, 0).is_err());
    assert_eq!(fs::read_to_string(&secret).unwrap(), "keep");

    // Symlink at tab-sleeper dir is refused.
    let h2 = tempfile::tempdir().unwrap();
    fs::create_dir_all(h2.path().join(".local/share")).unwrap();
    std::os::unix::fs::symlink(outside.path(), h2.path().join(TAB_SLEEPER_REL_DIR)).unwrap();
    assert!(prepare_tab_sleeper(h2.path(), uid, gid, 10).is_err());
    assert!(!outside.path().join("manifest.json").exists());
}

#[test]
fn the_tab_sleeper_of_an_earlier_version_goes_and_never_through_a_link() {
    let home = tempfile::tempdir().unwrap();
    let (uid, gid) = me(home.path());
    let legacy = home.path().join(LEGACY_TAB_SLEEPER_REL_DIR);
    fs::create_dir_all(&legacy).unwrap();
    let old_folder = legacy.parent().unwrap().file_name().unwrap().to_str().unwrap();
    let old_manifest = format!(
        "{{\"browser_specific_settings\": {{\"gecko\": {{\"id\": \"tab-sleeper@{old_folder}.local\"}}}}}}"
    );
    fs::write(legacy.join("manifest.json"), &old_manifest).unwrap();
    fs::write(legacy.join("background.js"), "old").unwrap();
    // Another program's folder of the same shape, its manifest naming another
    // folder: it stays.
    let other = home.path().join(".local/share/other-app/tab-sleeper");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("manifest.json"), &old_manifest).unwrap();
    fs::write(other.join("background.js"), "theirs").unwrap();
    prepare_tab_sleeper(home.path(), uid, gid, 15).unwrap();
    assert!(
        !legacy.parent().unwrap().exists(),
        "the folder named after the project is gone"
    );
    assert!(
        home.path().join(".local/share").exists(),
        "the shared folders stay"
    );
    assert_eq!(fs::read_to_string(other.join("background.js")).unwrap(), "theirs");

    // A link where the old folder was: nothing behind it is touched.
    let outside = tempfile::tempdir().unwrap();
    let kept = outside.path().join("tab-sleeper");
    fs::create_dir_all(&kept).unwrap();
    fs::write(kept.join("manifest.json"), &old_manifest).unwrap();
    let h2 = tempfile::tempdir().unwrap();
    fs::create_dir_all(h2.path().join(".local/share")).unwrap();
    let old_parent = h2.path().join(LEGACY_TAB_SLEEPER_REL_DIR);
    std::os::unix::fs::symlink(outside.path(), old_parent.parent().unwrap()).unwrap();
    prepare_tab_sleeper(h2.path(), uid, gid, 15).unwrap();
    assert_eq!(
        fs::read_to_string(kept.join("manifest.json")).unwrap(),
        old_manifest
    );
    assert!(
        h2.path().join(TAB_SLEEPER_REL_DIR).join("manifest.json").exists(),
        "the browser's own is made"
    );

    // A file where the old folder was: the browser still gets its tab sleeper.
    let h3 = tempfile::tempdir().unwrap();
    let legacy_parent = h3.path().join(LEGACY_TAB_SLEEPER_REL_DIR);
    let legacy_parent = legacy_parent.parent().unwrap();
    fs::create_dir_all(legacy_parent.parent().unwrap()).unwrap();
    fs::write(legacy_parent, "not a folder").unwrap();
    prepare_tab_sleeper(h3.path(), uid, gid, 15).unwrap();
    assert_eq!(fs::read_to_string(legacy_parent).unwrap(), "not a folder");
}
