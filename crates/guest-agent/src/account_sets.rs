//! Several accounts of a harness in the machine (ADR 0037), as the machine's
//! user, in the accounts child: each account but the first is a folder of
//! its own under `ACCOUNTS_DIR/<harness>/<n>`, the tool's own place is the
//! first, and the pointer file names the one the launcher uses. Nothing here
//! moves a tool's files: a switch writes the pointer, so a running session
//! keeps its account and its token is refreshed only in its own folder.
//!
//! A folder goes only when asked to (`forget`: a sign-out of that account, or
//! a copy's first start), never because a profile lacks it, and only while no
//! session runs that harness, which could write its sign-in back. It is moved
//! aside at once (its sign-in files overwritten) and the rest is swept later,
//! off the boot's and the ask's time, again at each start until done.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by the Linux-only modules")
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{ACCOUNT_POINTER, AccountAnswer, Harness, SettledSet, SlotId, harness_of_program};

use crate::accounts_places::Places;
use crate::{fd_files, fd_wipe};

/// Owner-only, as the tools keep their own folders.
const PRIVATE_DIR: u32 = 0o700;
/// The longest pointer read: a number and a line end.
const POINTER_MAX: u64 = 8;
/// The most of a pointer file replaced: anything longer is not ours.
const POINTER_FILE_MAX: u64 = 4096;
/// Where a harness's removed account folders wait to be swept.
const TRASH: &str = ".trash";
/// Monotonic suffix keeping back-to-back trash entries distinct within one tick.
static NEXT_TRASH_ID: AtomicU64 = AtomicU64::new(0);
/// Extra sign-in files per harness inside an account slot folder (beyond what
/// `SignIn::moved` yields) overwritten as soon as the folder is moved aside.
fn extra_wipe_paths(harness: Harness) -> &'static [&'static str] {
    match harness {
        Harness::ClaudeCode => &[".claude.json"],
        Harness::Kimi => &["credentials"],
        Harness::Antigravity => &[
            "antigravity-cli/antigravity-oauth-token",
            "antigravity-cli/antigravity-oauth-token-unified",
        ],
        Harness::Cursor => &["cursor/cli-config.json"],
        Harness::OpenCode => &[
            "opencode/opencode.db-wal",
            "opencode/opencode.db-shm",
            "opencode/auth.json",
        ],
        Harness::Codex | Harness::Copilot => &[],
    }
}

/// The account `harness` launches with now: the one the pointer names, or
/// the tool's own place.
pub fn active(home: &Path, harness: Harness) -> SlotId {
    if !harness.accounts_apart() {
        return SlotId::FIRST;
    }
    let pointer = home.join(harness.accounts_dir()).join(ACCOUNT_POINTER);
    // Never waits on a pipe in its place, and takes a regular file only.
    fd_files::read_path_bounded(&pointer, POINTER_MAX)
        .and_then(|bytes| SlotId::parse(&String::from_utf8_lossy(&bytes)))
        .unwrap_or(SlotId::FIRST)
}

/// Each harness's active account folder, where the person set none of its own
/// folder variables: the folder of `chosen`'s account for that harness, else
/// of the one the pointer names, unless that is the tool's own place.
pub fn point(
    home: &Path,
    own: &BTreeSet<&'static str>,
    slot_dirs: &mut BTreeMap<Harness, PathBuf>,
    chosen: Option<(Harness, SlotId)>,
) {
    for harness in Harness::ALL {
        let slot = match chosen {
            Some((h, slot)) if h == harness => slot,
            _ => active(home, harness),
        };
        let Some(dir) = harness.account_dir(slot) else {
            continue;
        };
        if harness.account_own_vars().iter().any(|var| own.contains(var)) {
            continue;
        }
        slot_dirs.insert(harness, home.join(dir));
    }
}

/// The harnesses a process of this user runs from (its program in the
/// harness's folder), read from `proc`.
pub fn running(proc: &Path) -> BTreeSet<Harness> {
    let Ok(entries) = fs::read_dir(proc) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|e| fs::read_link(e.path().join("exe")).ok())
        .filter_map(|exe| harness_of_program(&exe.to_string_lossy()))
        .collect()
}

/// What settling one harness does.
struct Plan {
    harness: Harness,
    /// Folders of accounts asked to go.
    gone: Vec<SlotId>,
    /// Folders the profile's accounts need.
    made: Vec<SlotId>,
    active: SlotId,
}

/// Makes the accounts of the harnesses in `sets` the machine's: their folders
/// and pointers (a set with no accounts: the tool's own place). The folders a
/// set names to remove go; with `forget`, all of a harness's folders it does
/// not keep go (a copy's cleanup, leaving every account). Refused, with nothing
/// changed, when a folder would go from under a running harness, or when the
/// person set a harness's folder variable and another account would be used.
pub fn settle(
    places: &Places,
    sets: &[SettledSet],
    forget: bool,
    running: &dyn Fn(Harness) -> bool,
) -> io::Result<AccountAnswer> {
    let home = places.home();
    let mut plans = Vec::new();
    for set in sets.iter().filter(|s| s.harness.accounts_apart()) {
        let (harness, keep, active) = (set.harness, set.slots.clone(), set.active);
        let fits = keep.contains(&active) || (keep.is_empty() && active.is_first());
        if !fits {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let own = harness.account_own_vars().iter().any(|var| places.own(var));
        if own && !active.is_first() {
            return Ok(AccountAnswer::OwnFolder { harness });
        }
        // Named folders go; all others not kept only for a copy's cleanup.
        let gone: Vec<SlotId> = folders(home, harness)
            .into_iter()
            .filter(|n| !keep.contains(n) && (forget || set.remove.contains(n)))
            .collect();
        let made = keep.into_iter().filter(|n| !n.is_first()).collect();
        plans.push(Plan {
            harness,
            gone,
            made,
            active,
        });
    }
    if let Some(busy) = plans.iter().find(|p| !p.gone.is_empty() && running(p.harness)) {
        return Ok(AccountAnswer::InUse {
            harness: busy.harness,
        });
    }
    let made = plans.iter().any(|p| !p.made.is_empty());
    for plan in plans {
        apply(home, &plan)?;
    }
    if made {
        trust_projects(home);
    }
    Ok(AccountAnswer::Settled)
}

/// The projects trusted in the new folders too, as in the tool's own place.
#[cfg(target_os = "linux")]
fn trust_projects(home: &Path) {
    let Ok(entries) = fs::read_dir(home.join("work")) else {
        return;
    };
    for entry in entries.flatten() {
        // A project that is no plain folder is refused there; nothing else to do.
        let _ = crate::workspace_trust::trust_synced_dir(home, &entry.path());
    }
}

#[cfg(not(target_os = "linux"))]
fn trust_projects(_: &Path) {}

fn apply(home: &Path, plan: &Plan) -> io::Result<()> {
    let root = home.join(plan.harness.accounts_dir());
    for n in &plan.made {
        DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR)
            .create(root.join(n.to_string()))?;
    }
    // The pointer first: a launch from now on never names a folder that goes.
    if plan.active.is_first() {
        match fs::remove_file(root.join(ACCOUNT_POINTER)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    } else {
        // Written as the tools' settings are (`fd_files`): a link in its place
        // is refused, never followed; the new copy replaces the old by rename.
        let dir = fd_files::open_dir_nofollow(&root).map_err(io::Error::other)?;
        let line = format!("{}\n", plan.active).into_bytes();
        fd_files::update_fd_file(&dir, ACCOUNT_POINTER, POINTER_FILE_MAX, None, move |old| {
            Ok((old != Some(line.as_slice())).then_some(line))
        })
        .map_err(io::Error::other)?;
    }
    for n in &plan.gone {
        set_aside(plan.harness, &root, *n)?;
    }
    Ok(())
}

/// Overwrites account `n`'s sign-in in its folder, then moves the folder to
/// the harness's trash; the rest waits for [`sweep`], which may run at any
/// time and so never meets a sign-in.
fn set_aside(harness: Harness, root: &Path, n: SlotId) -> io::Result<()> {
    let folder = root.join(n.to_string());
    let sign_in = harness.sign_in();
    let rests = sign_in
        .files()
        .filter_map(|f| sign_in.moved(f).map(|(_, rest)| rest));
    // Opened step by step without following links, as the settings are.
    for rest in rests.chain(extra_wipe_paths(harness).iter().copied()) {
        fd_wipe::wipe_nofollow(&folder, rest).map_err(io::Error::other)?;
    }
    let trash = root.join(TRASH);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = NEXT_TRASH_ID.fetch_add(1, Ordering::Relaxed);
    let dest = trash.join(format!("{n}-{stamp}-{seq}"));
    for attempt in 0..32 {
        let moved = ensure_trash_dir(&trash).and_then(|()| fs::rename(&folder, &dest));
        match moved {
            Ok(()) => return Ok(()),
            // A concurrent sweep may have removed an empty `.trash` between
            // creating it and renaming into it (ENOENT on Linux, ENOENT/EINVAL
            // on APFS): recreate `.trash` and retry.
            Err(e)
                if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidInput)
                    && folder.exists()
                    && attempt < 31 =>
            {
                std::thread::yield_now();
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn ensure_trash_dir(trash: &Path) -> io::Result<()> {
    match fs::symlink_metadata(trash) {
        Ok(m) if m.is_dir() => Ok(()),
        // A link or a file in its place is never followed: it goes, as itself.
        Ok(_) => {
            match fs::remove_file(trash) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            create_private_dir(trash)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => create_private_dir(trash),
        Err(e) => Err(e),
    }
}

fn create_private_dir(path: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(PRIVATE_DIR).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(path)?.is_dir() {
                Ok(())
            } else {
                Err(e)
            }
        }
        Err(e) => Err(e),
    }
}

/// Removes what earlier removals moved aside, for every harness; what an
/// interrupted sweep left is taken by the next.
pub fn sweep(home: &Path) -> io::Result<AccountAnswer> {
    for harness in Harness::ALL.into_iter().filter(|h| h.accounts_apart()) {
        let trash = home.join(harness.accounts_dir()).join(TRASH);
        match fs::symlink_metadata(&trash) {
            Ok(m) if m.is_dir() => {}
            // A link in its place goes as a link, never what it leads to.
            Ok(_) => {
                match fs::remove_file(&trash) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
                continue;
            }
            Err(_) => continue,
        }
        let entries = match fs::read_dir(&trash) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            remove_tree(&entry.path())?;
        }
        // Leave the empty `.trash` directory in place so a concurrent
        // `set_aside` renaming into `.trash` never races with `rmdir`.
    }
    Ok(AccountAnswer::Settled)
}

/// The accounts' folders of `harness` in the machine, by their numbers.
fn folders(home: &Path, harness: Harness) -> Vec<SlotId> {
    let Ok(entries) = fs::read_dir(home.join(harness.accounts_dir())) else {
        return Vec::new();
    };
    let mut found: Vec<SlotId> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| SlotId::parse(&e.file_name().to_string_lossy()))
        .filter(|n| !n.is_first())
        .collect();
    found.sort();
    found
}

/// Removes `path` whole without overwriting (its sign-in already was); links
/// are removed as links.
fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[path = "account_sets_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "account_sets_extra_tests.rs"]
mod extra_tests;
