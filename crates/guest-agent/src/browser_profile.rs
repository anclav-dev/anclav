//! The browser's profile folder on the machine's own disk (ADR 0009): what it
//! keeps (sign-ins, cookies, site data, history, bookmarks, permissions, form
//! data, the open tabs) stays from one start to the next, as a normal
//! browser's does. Our privacy settings are put back on every start
//! (`user.js`); a normal browser's settings, which Camoufox turns off for
//! automation, are given once, and the person may change them after.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, chown, fchown};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use rustix::fs::{CWD, Mode, OFlags, fstat, mkdirat, openat};
use rustix::io::Errno;

use crate::browser_plan::{
    KEPT_MARK, KEPT_PREFS, PREFS, PROFILE_SUBDIR, XDG_USER_DIRS, XDG_USER_DIRS_CONF, download_dir_prefs,
};

const DIR_MODE: Mode = Mode::RWXU
    .union(Mode::RGRP)
    .union(Mode::XGRP)
    .union(Mode::ROTH)
    .union(Mode::XOTH);
const FILE_MODE: Mode = Mode::RUSR.union(Mode::WUSR).union(Mode::RGRP).union(Mode::ROTH);
const MAX_XDG_CONFIG_BYTES: u64 = 4096;

/// `home`'s browser profile folder, made as the browser's first start makes it
/// (each missing folder on the way owned by `uid`:`gid`), so work on its data
/// can come before the browser ever ran.
pub fn folder(home: &Path, uid: u32, gid: u32) -> Result<PathBuf> {
    let mut dir = home.to_owned();
    for part in Path::new(PROFILE_SUBDIR).components() {
        dir.push(part);
        if !dir.exists() {
            fs::create_dir(&dir)?;
            chown(&dir, Some(uid), Some(gid))?;
        }
    }
    Ok(dir)
}

/// Ensures `~/Downloads` exists and writes English XDG user-dir config files
/// (`~/.config/user-dirs.dirs` and `~/.config/user-dirs.conf`), pinning every
/// directory fd with `openat`/`O_NOFOLLOW` so root never follows symlinks or
/// non-regular files inside the user's home.
pub fn ensure_xdg_dirs(home: &Path, uid: u32, gid: u32) -> Result<()> {
    let home_fd = openat(
        CWD,
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let _downloads = ensure_owned_dir_at(&home_fd, "Downloads", uid, gid)?;
    let config_fd = ensure_owned_dir_at(&home_fd, ".config", uid, gid)?;
    write_owned_file_at(&config_fd, "user-dirs.dirs", XDG_USER_DIRS, uid, gid)?;
    write_owned_file_at(&config_fd, "user-dirs.conf", XDG_USER_DIRS_CONF, uid, gid)?;
    Ok(())
}

fn ensure_owned_dir_at(parent: &OwnedFd, name: &str, uid: u32, gid: u32) -> Result<OwnedFd> {
    match mkdirat(parent, name, DIR_MODE) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(e) => return Err(e.into()),
    }
    let dir_fd = openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    let stat = fstat(&dir_fd)?;
    if stat.st_uid != uid || stat.st_gid != gid {
        fchown(&dir_fd, Some(uid), Some(gid))?;
    }
    Ok(dir_fd)
}

fn write_owned_file_at(parent: &OwnedFd, name: &str, content: &str, uid: u32, gid: u32) -> Result<()> {
    let fd = openat(
        parent,
        name,
        OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        FILE_MODE,
    )?;
    let mut file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("expected regular file at {name}");
    }
    if meta.uid() == uid && meta.gid() == gid && u64::try_from(content.len()).ok() == Some(meta.len()) {
        let mut existing = Vec::with_capacity(content.len());
        Read::take(&file, MAX_XDG_CONFIG_BYTES).read_to_end(&mut existing)?;
        if existing == content.as_bytes() {
            return Ok(());
        }
    }
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(content.as_bytes())?;
    fchown(&file, Some(uid), Some(gid))?;
    Ok(())
}

/// Makes `home`'s browser profile ready for a start, owned by `uid`:`gid`, with
/// the persona's preferences (`user.js` lines) forced beside ours.
pub fn prepare(home: &Path, uid: u32, gid: u32, persona: &str) -> Result<()> {
    let own = |path: &Path| chown(path, Some(uid), Some(gid));
    ensure_xdg_dirs(home, uid, gid)?;
    let dir = folder(home, uid, gid)?;
    let enforced = dir.join("user.js");
    let downloads = download_dir_prefs(home);
    fs::write(&enforced, format!("{PREFS}{downloads}{persona}"))?;
    own(&enforced)?;
    let mark = dir.join(KEPT_MARK);
    if !mark.exists() {
        // Read by the browser at its start like any setting the person made;
        // it writes them back as its own.
        let prefs = dir.join("prefs.js");
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&prefs)?
            .write_all(KEPT_PREFS.as_bytes())?;
        own(&prefs)?;
        fs::write(&mark, "")?;
        own(&mark)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
}
