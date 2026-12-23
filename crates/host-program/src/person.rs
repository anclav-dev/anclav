//! Programs anclav starts on this computer for the person (a terminal, the
//! file manager, the web browser, an editor), without what the app's own
//! package set for itself. A Linux `AppImage` run puts its mount first on
//! `PATH` and sets `APPDIR`, `APPIMAGE` and more: a program that outlives the
//! app would keep naming a mount that is gone, a folder name in the shared
//! temporary folder that another user may then create.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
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
    "WEBKIT_INJECTED_BUNDLE_PATH",
    "GIO_MODULE_DIR",
    "GDK_PIXBUF_MODULE_FILE",
    "GDK_PIXBUF_MODULEDIR",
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
        let appdir_path = Path::new(&appdir);
        for (name, value) in cleaned(appdir_path, |name| std::env::var_os(name)) {
            match value {
                Some(value) => cmd.env(name, value),
                None => cmd.env_remove(name),
            };
        }
        // AppRun chdirs into $APPDIR so WebKitGTK resolves its bundled helper
        // processes relatively; restore the person's working directory for
        // external programs unless the caller overrides it later.
        let canonical_appdir =
            std::fs::canonicalize(appdir_path).unwrap_or_else(|_| appdir_path.to_path_buf());
        if let Ok(cwd) = std::env::current_dir()
            && let Some(dir) = restored_cwd(appdir_path, &canonical_appdir, &cwd, |name| {
                std::env::var_os(name)
            })
        {
            cmd.current_dir(dir);
        }
    }
    cmd
}

/// When `cwd` is inside the `AppImage` mount (`appdir` / `canonical_appdir`),
/// picks the first existing directory from `OWD` then `HOME` outside the mount.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn restored_cwd(
    appdir: &Path,
    canonical_appdir: &Path,
    cwd: &Path,
    get: impl Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    if !cwd.starts_with(appdir) && !cwd.starts_with(canonical_appdir) {
        return None;
    }
    for name in ["OWD", "HOME"] {
        let Some(raw) = get(name) else { continue };
        let path = PathBuf::from(raw);
        if !path.is_dir() || path.starts_with(appdir) || path.starts_with(canonical_appdir) {
            continue;
        }
        if std::fs::canonicalize(&path).is_ok_and(|c| c.starts_with(canonical_appdir)) {
            continue;
        }
        return Some(path);
    }
    None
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
            "WEBKIT_INJECTED_BUNDLE_PATH" => Some(OsString::from(
                "/tmp/.mount_anclavAbC/usr/lib/webkit2gtk-4.1/injected-bundle",
            )),
            "GDK_PIXBUF_MODULE_FILE" => Some(OsString::from(
                "/tmp/.mount_anclavAbC/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache",
            )),
            "GDK_PIXBUF_MODULEDIR" => Some(OsString::from(
                "/tmp/.mount_anclavAbC/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders",
            )),
            _ => None,
        };
        let got = cleaned(appdir, env);
        for name in [
            "APPDIR",
            "APPIMAGE",
            "ARGV0",
            "OWD",
            "LD_LIBRARY_PATH",
            "WEBKIT_INJECTED_BUNDLE_PATH",
            "GDK_PIXBUF_MODULE_FILE",
            "GDK_PIXBUF_MODULEDIR",
        ] {
            assert!(got.contains(&(name, None)), "{name}");
        }
        assert!(got.contains(&("PATH", Some(OsString::from("/usr/bin:/bin")))));
        assert!(
            !got.iter().any(|(n, _)| *n == "XDG_DATA_DIRS"),
            "the person's own: as it is"
        );
    }

    #[test]
    fn restored_cwd_falls_back_to_home_when_owd_is_invalid_or_inside_appdir() {
        let tmp = tempfile::tempdir().unwrap();
        let appdir = tmp.path().join("mount");
        let home = tmp.path().join("home");
        let owd_ok = tmp.path().join("owd");
        std::fs::create_dir_all(&appdir).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&owd_ok).unwrap();
        let missing = tmp.path().join("deleted");
        let canon = std::fs::canonicalize(&appdir).unwrap();

        // Valid OWD outside mount wins.
        assert_eq!(
            restored_cwd(&appdir, &canon, &appdir, |k| match k {
                "OWD" => Some(owd_ok.clone().into_os_string()),
                "HOME" => Some(home.clone().into_os_string()),
                _ => None,
            }),
            Some(owd_ok)
        );
        // Missing OWD or OWD inside APPDIR falls back to HOME.
        for bad_owd in [
            missing.into_os_string(),
            OsString::new(),
            appdir.clone().into_os_string(),
        ] {
            assert_eq!(
                restored_cwd(&appdir, &canon, &appdir, |k| match k {
                    "OWD" => Some(bad_owd.clone()),
                    "HOME" => Some(home.clone().into_os_string()),
                    _ => None,
                }),
                Some(home.clone())
            );
        }
        // CWD already outside APPDIR is untouched.
        assert_eq!(
            restored_cwd(&appdir, &canon, &home, |_| Some(home.clone().into_os_string())),
            None
        );
    }
}
