//! A command the machine lacks is asked of the computer (ADR 0030), for any name:
//! no list of tools anywhere in the machine.
//!
//! When the bridge is on, the shells' «command not found» hooks (bash's
//! `command_not_found_handle`, zsh's `command_not_found_handler`) hand the
//! command to `host-build --missing`, which asks the computer about that one
//! name and, if it has it, runs it there. They are set system-wide: one file in
//! `/etc/profile.d` (login shells), named by `BASH_ENV` (every non-interactive
//! bash), sourced from `/etc/bash.bashrc` (interactive bash, and a command run
//! over ssh: bash started by sshd reads that file instead of `BASH_ENV`) and
//! `/etc/zsh/zshenv` (every zsh, when zsh is installed). The line goes first in
//! bash's file, before Debian's early `return` for shells that are not
//! interactive, and last in zsh's, after Debian's repair of a bare `PATH`.
//!
//! Both are configuration files of their packages, so an update of bash or zsh
//! would stop at dpkg's question about the changed file (no terminal: the update
//! fails). While the bridge is on, an apt setting keeps the machine's version of
//! any changed configuration file, as answering «keep» would; the package's new
//! one is left beside it. Nothing is rewritten when it is already as it should be.
//!
//! Programs that start a command themselves (`execvp`, not through a shell) find
//! no hook. For them a folder at the end of `PATH` fills as the computer confirms
//! names: one small launcher per confirmed name. Being last, it never shadows a
//! Linux program: Linux tools always win. It starts empty on every boot.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "called from run on Linux; unit-tested on all hosts")
)]

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anclav_domain::EnvVar;

/// The hook, relative to the root of the machine's file system.
const HOOK_FILE: &str = "etc/profile.d/host-tools.sh";
/// Where confirmed names get their launcher, relative to the root.
const FALLBACK_DIR: &str = "var/lib/host-tools/bin";
/// The shells' own system-wide start files, relative to the root, and where the
/// line goes in each: first in bash's (Debian's returns early for a shell that is
/// not interactive), last in zsh's (no early return; Debian's first repairs a
/// bare `PATH`, which the hook would otherwise have extended already).
const SHELL_START_FILES: [(&str, Place); 2] =
    [("etc/bash.bashrc", Place::First), ("etc/zsh/zshenv", Place::Last)];
/// apt's setting that keeps a changed configuration file through updates.
const APT_KEEP_FILE: &str = "etc/apt/apt.conf.d/90keep-changed-config";
const APT_KEEP_TEXT: &str = "Dpkg::Options { \"--force-confdef\"; \"--force-confold\"; };\n";
/// The forwarder the hooks and launchers run.
const FORWARDER: &str = "/usr/local/bin/host-build";
/// The hook, then the launchers: readable and runnable by everyone.
const PUBLIC_MODE: u32 = 0o755;
const HOOK_MODE: u32 = 0o644;

/// The fallback folder as the machine sees it.
pub fn fallback_dir() -> PathBuf {
    Path::new("/").join(FALLBACK_DIR)
}

/// The hook's text: the fallback folder last on `PATH`, both shells' handlers.
pub fn hook_text() -> String {
    let dir = fallback_dir();
    let dir = dir.display();
    format!(
        "# Commands this machine lacks are asked of the computer it runs on.\n\
         case \":$PATH:\" in *\":{dir}:\"*) ;; *) PATH=\"$PATH:{dir}\"; export PATH ;; esac\n\
         command_not_found_handle() {{ {FORWARDER} --missing \"$@\"; }}\n\
         command_not_found_handler() {{ {FORWARDER} --missing \"$@\"; }}\n"
    )
}

/// The line the shells' start files get.
fn source_line() -> String {
    format!("[ -r /{HOOK_FILE} ] && . /{HOOK_FILE}")
}

/// `BASH_ENV`, so every non-interactive bash reads the hook.
pub fn bash_env() -> Option<EnvVar> {
    EnvVar::new("BASH_ENV", &format!("/{HOOK_FILE}")).ok()
}

/// Where a line goes in a start file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    First,
    Last,
}

/// A launcher's text: the forwarder, told the name (a plain name, checked).
fn launcher_text(name: &str) -> String {
    format!("#!/bin/sh\nexec {FORWARDER} -- {name} \"$@\"\n")
}

/// Puts the hook in place under `root` (or takes it away), and empties the
/// fallback folder, owned by `owner` so the person's commands can fill it.
pub fn sync_in(root: &Path, enabled: bool, owner: Option<(u32, u32)>) -> io::Result<()> {
    let hook = root.join(HOOK_FILE);
    let dir = root.join(FALLBACK_DIR);
    remove_dir_if_present(&dir)?;
    let line = source_line();
    let apt_keep = root.join(APT_KEEP_FILE);
    if !enabled {
        remove_if_present(&hook)?;
        for (file, _) in SHELL_START_FILES {
            edit_line(&root.join(file), &line, None)?;
        }
        return remove_if_present(&apt_keep);
    }
    if let Some(parent) = hook.parent() {
        fs::create_dir_all(parent)?;
    }
    write_if_changed(&hook, hook_text().as_bytes(), HOOK_MODE)?;
    // Only where apt is: the start files below are its packages' to update.
    if apt_keep.parent().is_some_and(Path::is_dir) {
        write_if_changed(&apt_keep, APT_KEEP_TEXT.as_bytes(), HOOK_MODE)?;
    }
    for (file, place) in SHELL_START_FILES {
        edit_line(&root.join(file), &line, Some(place))?;
    }
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(PUBLIC_MODE))?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::chown(&dir, Some(uid), Some(gid))?;
    }
    Ok(())
}

/// Gives `name` a launcher in `dir` once the computer confirmed it. A name that
/// already has a file there is left alone.
pub fn remember_in(dir: &Path, name: &str) -> io::Result<()> {
    if !anclav_guest_protocol::is_program_name(name) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "not a program name"));
    }
    let path = dir.join(name);
    if fs::symlink_metadata(&path).is_ok() {
        return Ok(());
    }
    write_whole(&path, launcher_text(name).as_bytes(), PUBLIC_MODE)
}

/// Puts `line` at `place` in `file` (or takes it out with `None`). A line an
/// earlier boot left elsewhere moves there. A file already so is not touched; a
/// start file that is not there stays absent.
fn edit_line(file: &Path, line: &str, place: Option<Place>) -> io::Result<()> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let count = text.lines().filter(|l| *l == line).count();
    let at = match place {
        Some(Place::First) => text.lines().next(),
        Some(Place::Last) => text.lines().last(),
        None => None,
    };
    if (place.is_some() && at == Some(line) && count == 1) || (place.is_none() && count == 0) {
        return Ok(());
    }
    let others: String = text
        .lines()
        .filter(|l| *l != line)
        .flat_map(|l| [l, "\n"])
        .collect();
    let next = match place {
        Some(Place::First) => format!("{line}\n{others}"),
        Some(Place::Last) => format!("{others}{line}\n"),
        None => others,
    };
    let mode = fs::metadata(file)?.permissions().mode() & 0o7777;
    write_whole(file, next.as_bytes(), mode)
}

/// Writes `path` whole unless it already holds `bytes` with `mode`.
fn write_if_changed(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let same = fs::read(path).is_ok_and(|old| old == bytes)
        && fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o7777 == mode);
    if same {
        Ok(())
    } else {
        write_whole(path, bytes, mode)
    }
}

/// Writes `path` whole: a temporary file beside it, renamed into place.
fn write_whole(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "no file name"))?;
    let tmp = path.with_file_name(format!(".{}.tmp", name.to_string_lossy()));
    remove_if_present(&tmp)?;
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    file.write_all(bytes)?;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.sync_all()?;
    fs::rename(&tmp, path)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn remove_dir_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "host_build_hook_tests.rs"]
mod tests;
