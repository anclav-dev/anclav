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

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, fchown};
use std::path::{Component, Path, PathBuf};

use anclav_domain::{
    DISCARDED_TAB_USER_CHROME_CSS, TAB_SLEEPER_REL_DIR, tab_sleeper_background_js, tab_sleeper_manifest_json,
};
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
const MAX_COMPARE_BYTES: usize = 64 * 1024;

fn open_home_dir(home: &Path) -> Result<OwnedFd> {
    Ok(openat(
        CWD,
        home,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

fn ensure_rel_dir_at(home_fd: &OwnedFd, rel: &str, uid: u32, gid: u32) -> Result<OwnedFd> {
    let mut components = Path::new(rel).components();
    let Some(Component::Normal(first)) = components.next() else {
        bail!("invalid relative subdir: {rel}");
    };
    let Some(first_name) = first.to_str() else {
        bail!("non-UTF8 relative subdir: {rel}");
    };
    let mut dir_fd = ensure_owned_dir_at(home_fd, first_name, uid, gid)?;
    for comp in components {
        let Component::Normal(part) = comp else {
            bail!("invalid relative subdir component in {rel}");
        };
        let Some(name) = part.to_str() else {
            bail!("non-UTF8 relative subdir component in {rel}");
        };
        dir_fd = ensure_owned_dir_at(&dir_fd, name, uid, gid)?;
    }
    Ok(dir_fd)
}

/// `home`'s browser profile folder, made as the browser's first start makes it
/// (each missing folder on the way owned by `uid`:`gid` via `openat`/`O_NOFOLLOW`
/// + `fchown`), so work on its data can come before the browser ever ran.
pub fn folder(home: &Path, uid: u32, gid: u32) -> Result<PathBuf> {
    let home_fd = open_home_dir(home)?;
    let _profile_fd = ensure_rel_dir_at(&home_fd, PROFILE_SUBDIR, uid, gid)?;
    Ok(home.join(PROFILE_SUBDIR))
}

/// Ensures `~/Downloads` exists and writes English XDG user-dir config files
/// (`~/.config/user-dirs.dirs` and `~/.config/user-dirs.conf`), pinning every
/// directory fd with `openat`/`O_NOFOLLOW` so root never follows symlinks or
/// non-regular files inside the user's home.
pub fn ensure_xdg_dirs(home: &Path, uid: u32, gid: u32) -> Result<()> {
    let home_fd = open_home_dir(home)?;
    ensure_xdg_dirs_at(&home_fd, uid, gid)
}

fn ensure_xdg_dirs_at(home_fd: &OwnedFd, uid: u32, gid: u32) -> Result<()> {
    let _downloads = ensure_owned_dir_at(home_fd, "Downloads", uid, gid)?;
    let config_fd = ensure_owned_dir_at(home_fd, ".config", uid, gid)?;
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

fn open_existing_dir_at(parent: &OwnedFd, name: &str) -> Result<Option<OwnedFd>> {
    match openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => Ok(Some(fd)),
        Err(Errno::NOENT) => Ok(None),
        Err(e) => Err(e.into()),
    }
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
    if meta.uid() == uid
        && meta.gid() == gid
        && u64::try_from(content.len()).ok() == Some(meta.len())
        && content.len() <= MAX_COMPARE_BYTES
    {
        let mut existing = Vec::with_capacity(content.len());
        Read::take(&file, meta.len()).read_to_end(&mut existing)?;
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

fn append_owned_file_at(parent: &OwnedFd, name: &str, content: &str, uid: u32, gid: u32) -> Result<()> {
    let fd = openat(
        parent,
        name,
        OFlags::WRONLY
            | OFlags::CREATE
            | OFlags::APPEND
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC,
        FILE_MODE,
    )?;
    let mut file = File::from(fd);
    let meta = file.metadata()?;
    if !meta.is_file() {
        bail!("expected regular file at {name}");
    }
    file.write_all(content.as_bytes())?;
    fchown(&file, Some(uid), Some(gid))?;
    Ok(())
}

fn mark_exists_at(dir: &OwnedFd, name: &str) -> Result<bool> {
    match openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => {
            if !File::from(fd).metadata()?.is_file() {
                bail!("expected regular file at {name}");
            }
            Ok(true)
        }
        Err(Errno::NOENT) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Makes `home`'s browser profile ready for a start, owned by `uid`:`gid`, with
/// the persona's preferences (`user.js` lines) forced beside ours. Every step
/// pins directory and file descriptors with `openat`/`O_NOFOLLOW` + `fchown`.
pub fn prepare(home: &Path, uid: u32, gid: u32, persona: &str) -> Result<()> {
    let home_fd = open_home_dir(home)?;
    ensure_xdg_dirs_at(&home_fd, uid, gid)?;
    let profile_fd = ensure_rel_dir_at(&home_fd, PROFILE_SUBDIR, uid, gid)?;
    let downloads = download_dir_prefs(home);
    let enforced = format!("{PREFS}{downloads}{persona}");
    write_owned_file_at(&profile_fd, "user.js", &enforced, uid, gid)?;
    if !mark_exists_at(&profile_fd, KEPT_MARK)? {
        // Read by the browser at its start like any setting the person made;
        // it writes them back as its own.
        append_owned_file_at(&profile_fd, "prefs.js", KEPT_PREFS, uid, gid)?;
        write_owned_file_at(&profile_fd, KEPT_MARK, "", uid, gid)?;
    }
    Ok(())
}

/// Writes or disables the built-in `anclav-tab-sleeper` `WebExtension` and its
/// discarded-tab `userChrome.css` cue under `home` using `openat`/`O_NOFOLLOW`
/// + `fchown` (ADR 0033).
pub fn prepare_tab_sleeper(home: &Path, uid: u32, gid: u32, discard_minutes: u32) -> Result<()> {
    let home_fd = open_home_dir(home)?;
    let profile_fd = ensure_rel_dir_at(&home_fd, PROFILE_SUBDIR, uid, gid)?;
    if discard_minutes > 0 {
        let ext_fd = ensure_rel_dir_at(&home_fd, TAB_SLEEPER_REL_DIR, uid, gid)?;
        write_owned_file_at(&ext_fd, "manifest.json", tab_sleeper_manifest_json(), uid, gid)?;
        let bg = tab_sleeper_background_js(discard_minutes);
        write_owned_file_at(&ext_fd, "background.js", &bg, uid, gid)?;
        let chrome_fd = ensure_owned_dir_at(&profile_fd, "chrome", uid, gid)?;
        write_owned_file_at(
            &chrome_fd,
            "userChrome.css",
            DISCARDED_TAB_USER_CHROME_CSS,
            uid,
            gid,
        )?;
    } else if let Some(chrome_fd) = open_existing_dir_at(&profile_fd, "chrome")?
        && mark_exists_at(&chrome_fd, "userChrome.css")?
    {
        write_owned_file_at(&chrome_fd, "userChrome.css", "", uid, gid)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "browser_profile_tests.rs"]
mod tests;
