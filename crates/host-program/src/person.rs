//! Programs anclav starts on this computer for the person (a terminal, the
//! file manager, the web browser, an editor), without what the app's own
//! package set for itself. A Linux `AppImage` run puts its mount first on
//! `PATH` and sets `APPDIR`, `APPIMAGE` and more: a program that outlives the
//! app would keep naming a mount that is gone, a folder name in the shared
//! temporary folder that another user may then create.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;

/// What an `AppImage` run sets for itself: the same names the desktop
/// updater's relaunch clears. The first four only name the run and go; the
/// others are lists of folders, of which only the run's own go.
pub const APPIMAGE_VARS: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "LD_LIBRARY_PATH",
    "XDG_DATA_DIRS",
    "GSETTINGS_SCHEMA_DIR",
    "WEBKIT_EXEC_PATH",
    "GIO_MODULE_DIR",
    "GST_PLUGIN_SYSTEM_PATH",
];
const RUN_NAMES: usize = 4;

/// `program`, to be started for the person: the person's environment, less
/// what a Linux `AppImage` run set for itself.
pub fn for_the_person(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    if cfg!(target_os = "linux")
        && let Some(appdir) = std::env::var_os("APPDIR").filter(|d| Path::new(d).is_absolute())
    {
        for (name, value) in cleaned(Path::new(&appdir), |name| std::env::var_os(name)) {
            match value {
                Some(value) => cmd.env(name, value),
                None => cmd.env_remove(name),
            };
        }
    }
    cmd
}

/// What [`for_the_person`] sets for the variables `get` reads: each folder
/// list without the folders inside `appdir` (gone when emptied), the run's own
/// names gone.
fn cleaned(appdir: &Path, get: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, Option<OsString>)> {
    let mut out: Vec<_> = APPIMAGE_VARS[..RUN_NAMES].iter().map(|n| (*n, None)).collect();
    for &name in APPIMAGE_VARS[RUN_NAMES..].iter().chain(&["PATH"]) {
        let Some(value) = get(name) else {
            continue;
        };
        let kept: Vec<_> = std::env::split_paths(&value)
            .filter(|dir| !dir.starts_with(appdir))
            .collect();
        let joined = std::env::join_paths(&kept).ok().filter(|j| !j.is_empty());
        if joined.as_ref() != Some(&value) {
            out.push((name, joined));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_s_names_go_and_only_its_own_folders_leave_the_lists() {
        let appdir = Path::new("/tmp/.mount_anclavAbC");
        let env = |name: &str| match name {
            "PATH" => Some(OsString::from("/tmp/.mount_anclavAbC/usr/bin:/usr/bin:/bin")),
            "XDG_DATA_DIRS" => Some(OsString::from("/usr/share:/usr/local/share")),
            "LD_LIBRARY_PATH" => Some(OsString::from("/tmp/.mount_anclavAbC/usr/lib")),
            _ => None,
        };
        let got = cleaned(appdir, env);
        for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
            assert!(got.contains(&(name, None)), "{name}");
        }
        assert!(got.contains(&("PATH", Some(OsString::from("/usr/bin:/bin")))));
        assert!(got.contains(&("LD_LIBRARY_PATH", None)), "emptied: gone");
        assert!(
            !got.iter().any(|(n, _)| *n == "XDG_DATA_DIRS"),
            "the person's own: as it is"
        );
    }
}
