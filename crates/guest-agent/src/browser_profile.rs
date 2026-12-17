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
    DISCARDED_TAB_USER_CHROME_CSS, TAB_SLEEPER_FILES, TAB_SLEEPER_REL_DIR, tab_sleeper_background_js,
    tab_sleeper_manifest_json,
};
use anyhow::{Result, bail};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, fstat, mkdirat, openat, unlinkat};
use rustix::io::Errno;

use crate::browser_limits::FONT_CACHE_DIR;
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
/// The earlier tab sleeper's own folder, inside the folder named after us.
const LEGACY_SLEEPER_DIR: &str = "tab-sleeper";
/// Its manifest was a few hundred bytes.
const LEGACY_MANIFEST_MAX: u64 = 4096;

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

/// At most `max` bytes of the plain file `rel` under `home`, opened without
/// following a link anywhere on the way (the user owns the home; this runs as
/// root); `None` when it is not there or not a plain file.
pub fn read_in_home(home: &Path, rel: &Path, max: u64) -> Option<Vec<u8>> {
    let names: Vec<&str> = rel
        .components()
        .map(|c| match c {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let (file, dirs) = names.split_last()?;
    let mut dir = open_home_dir(home).ok()?;
    for name in dirs {
        dir = open_existing_dir_at(&dir, name).ok()??;
    }
    read_file_at(&dir, file, max)
}

/// At most `max` bytes of the plain file `name` in `dir`, not through a link;
/// `None` when it is not there or not a plain file.
fn read_file_at(dir: &OwnedFd, name: &str, max: u64) -> Option<Vec<u8>> {
    let fd = openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let file = File::from(fd);
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Makes `home`'s browser profile ready for a start, owned by `uid`:`gid`, with
/// the persona's preferences (`user.js` lines) forced beside ours. Every step
/// pins directory and file descriptors with `openat`/`O_NOFOLLOW` + `fchown`.
pub fn prepare(home: &Path, uid: u32, gid: u32, persona: &str) -> Result<()> {
    let home_fd = open_home_dir(home)?;
    ensure_xdg_dirs_at(&home_fd, uid, gid)?;
    // The browser's font cache: kept between its starts (while an agent may
    // drive it, it sees no other hidden folder of the home, `browser_limits`).
    ensure_rel_dir_at(&home_fd, FONT_CACHE_DIR, uid, gid)?;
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
    remove_legacy_tab_sleeper(&home_fd);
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

/// Writes `files` (name, text) into the folder `rel` under `home`, each folder
/// on the way and each file owned by `uid`:`gid`, never through a link.
pub fn write_in_home(home: &Path, rel: &str, files: &[(&str, &str)], uid: u32, gid: u32) -> Result<()> {
    let home_fd = open_home_dir(home)?;
    let dir_fd = ensure_rel_dir_at(&home_fd, rel, uid, gid)?;
    for (name, content) in files {
        write_owned_file_at(&dir_fd, name, content, uid, gid)?;
    }
    Ok(())
}

/// Removes the tab sleeper where earlier versions put it:
/// `~/.local/share/<folder>/tab-sleeper`, the folder named after this project.
/// The machine is told no name of ours, so that folder is known by what it
/// holds: its tab sleeper's manifest gives the id `tab-sleeper@<folder>.local`.
/// Its own files go, then the two folders when empty (one still holding
/// something stays), never through a link (the user owns the home; this runs as
/// root). Best effort: whatever the user left there only ends the cleanup, never
/// the browser's start.
fn remove_legacy_tab_sleeper(home_fd: &OwnedFd) {
    let Ok(Some(local)) = open_existing_dir_at(home_fd, ".local") else {
        return;
    };
    let Ok(Some(share)) = open_existing_dir_at(&local, "share") else {
        return;
    };
    let Ok(entries) = rustix::fs::Dir::read_from(&share) else {
        return;
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_str().ok().map(str::to_owned))
        .filter(|name| name != "." && name != "..")
        .collect();
    for name in names {
        let Ok(Some(folder)) = open_existing_dir_at(&share, &name) else {
            continue;
        };
        let Ok(Some(sleeper)) = open_existing_dir_at(&folder, LEGACY_SLEEPER_DIR) else {
            continue;
        };
        let id = format!("\"tab-sleeper@{name}.local\"");
        let ours = read_file_at(&sleeper, "manifest.json", LEGACY_MANIFEST_MAX)
            .is_some_and(|manifest| String::from_utf8_lossy(&manifest).contains(&id));
        if !ours {
            continue;
        }
        for file in TAB_SLEEPER_FILES {
            let _ = unlinkat(&sleeper, file, AtFlags::empty());
        }
        let _ = unlinkat(&folder, LEGACY_SLEEPER_DIR, AtFlags::REMOVEDIR);
        let _ = unlinkat(&share, name.as_str(), AtFlags::REMOVEDIR);
    }
}

#[cfg(test)]
#[path = "browser_profile_tests.rs"]
mod tests;
