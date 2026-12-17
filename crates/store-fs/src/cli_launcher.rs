//! The `anclav` command line as other programs start it later: ssh's
//! `ProxyCommand` in the `Host` entries, the MCP clients' configs, the
//! browsers' native host. Each keeps the path and runs it when anclav may not
//! be running, so the path must outlive this run.
//!
//! A Linux `AppImage` runs from a mount made for this run only (`$APPDIR`, in the
//! shared temporary folder, a new name at each start): a path in it is gone
//! when the app quits, and its name is then free for another user to take. The
//! `AppImage`'s stable launcher is its own file (`$APPIMAGE --cli …`, see
//! `AppRun` in `scripts/package-linux.sh`), reached through a small script in
//! the data directory ([`Layout::cli_launcher`]).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::json::private_dir;
use crate::layout::Layout;
use crate::owned::only_ours_from_root;

/// The launcher runs; only its owner may read or change it.
const LAUNCHER_MODE: u32 = 0o700;

/// Where the command line is for programs that run it later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliPlace {
    /// A path that stays: other programs may keep it.
    Stable(PathBuf),
    /// A path gone when this run ends (an `AppImage`'s mount), with no launcher
    /// that stays to put in its place: nothing may keep it.
    Temporary(PathBuf, TemporaryCause),
}

/// Why an `AppImage` run has no launcher that stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemporaryCause {
    /// The `AppImage` file, or a folder above it, can be changed by others.
    SharedFolder,
    /// `$APPIMAGE` names no file anclav can use (gone, not a file, not plain UTF-8).
    NoAppImage,
    /// The launcher could not be written in the data directory.
    LauncherNotWritten,
}

impl CliPlace {
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::Stable(p) | Self::Temporary(p, _) => p,
        }
    }

    #[must_use]
    pub fn temporary(&self) -> Option<TemporaryCause> {
        match self {
            Self::Stable(_) => None,
            Self::Temporary(_, cause) => Some(*cause),
        }
    }
}

/// The `AppImage` run this process may belong to, from the variables its runtime
/// sets (and every program it starts inherits).
#[derive(Debug, Clone, Default)]
pub struct AppImageRun {
    /// `$APPDIR`: the mount (or extracted copy) this run's files are in.
    pub appdir: Option<PathBuf>,
    /// `$APPIMAGE`: the `AppImage` file it started from.
    pub appimage: Option<PathBuf>,
}

impl AppImageRun {
    #[must_use]
    pub fn from_env() -> Self {
        let absolute = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        Self {
            appdir: absolute("APPDIR"),
            appimage: absolute("APPIMAGE"),
        }
    }
}

/// `cli` as other programs should start it: itself, unless it lies inside this
/// run's `AppImage` mount. Then the launcher in `layout`'s data directory for the
/// `AppImage` file (written only when it changed), as long as that file and its
/// folder are the person's alone; otherwise [`CliPlace::Temporary`].
///
/// The variables alone prove nothing (a program started from another `AppImage`
/// inherits them): only a `cli` inside `$APPDIR` is this run's.
#[must_use]
pub fn stable_cli(layout: &Layout, cli: &Path, run: &AppImageRun) -> CliPlace {
    let inside = |dir: &Path| {
        let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        cli.starts_with(dir) || canonical(cli).starts_with(canonical(dir))
    };
    if !run.appdir.as_deref().is_some_and(inside) {
        return CliPlace::Stable(cli.to_path_buf());
    }
    let launcher = layout.cli_launcher();
    let image = run
        .appimage
        .as_deref()
        .ok_or(TemporaryCause::NoAppImage)
        .and_then(personal_file);
    let written = image.and_then(|image| {
        write_launcher(&launcher, &image).map_err(|e| {
            eprintln!(
                "anclav: the command line's launcher {} was not written: {e}",
                launcher.display()
            );
            TemporaryCause::LauncherNotWritten
        })
    });
    match written {
        Ok(()) => CliPlace::Stable(launcher),
        Err(cause) => CliPlace::Temporary(cli.to_path_buf(), cause),
    }
}

/// The canonical `path` when it is a plain-named regular file that no one but
/// the person (or the system) can change or replace: it and every folder above
/// it (`only_ours_from_root`).
fn personal_file(path: &Path) -> Result<PathBuf, TemporaryCause> {
    let real = path
        .canonicalize()
        .ok()
        .filter(|r| r.is_file() && r.to_str().is_some_and(|s| !s.chars().any(char::is_control)))
        .ok_or(TemporaryCause::NoAppImage)?;
    if only_ours_from_root(&real) {
        Ok(real)
    } else {
        Err(TemporaryCause::SharedFolder)
    }
}

/// Whether `path`, a command line other programs keep, is gone or dies with
/// the run that wrote it: missing, in macOS App Translocation, or in an
/// `AppImage`'s mount (or extracted copy) in the temporary folder. A bare or
/// relative command (`anclav`, `npx`) is looked up by the program that runs it,
/// on its `PATH`: never dead, and never one anclav wrote.
#[must_use]
pub fn is_dead_cli(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let temporary = path.components().any(|c| {
        let c = c.as_os_str().to_string_lossy();
        c == "AppTranslocation" || c.starts_with(".mount_") || c.starts_with("appimage_extracted_")
    });
    temporary || !path.exists()
}

/// The launcher's text: the `AppImage`'s command line with every argument.
fn launcher_script(image: &Path) -> io::Result<String> {
    let image = image
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "AppImage path is not plain UTF-8"))?;
    Ok(format!(
        "#!/bin/sh\nexec '{}' --cli \"$@\"\n",
        image.replace('\'', "'\\''")
    ))
}

fn write_launcher(path: &Path, image: &Path) -> io::Result<()> {
    let text = launcher_script(image)?;
    let current = fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.mode() & 0o777 == LAUNCHER_MODE)
        && fs::read(path).is_ok_and(|b| b == text.as_bytes());
    if current {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(LAUNCHER_MODE)
        .open(&tmp)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.set_permissions(fs::Permissions::from_mode(LAUNCHER_MODE)))
        .and_then(|()| file.sync_all());
    drop(file);
    written.and_then(|()| fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
#[path = "cli_launcher_tests.rs"]
mod tests;
