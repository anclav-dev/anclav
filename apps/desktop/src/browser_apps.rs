//! The desktop browsers on this computer that the session-transfer extension
//! works in (the table is `native_host::BROWSER_APPS`), their own icons, and
//! opening one at its extensions page so the person adds the extension there
//! in a few clicks. Only a browser id from the table reaches here; the program
//! and the address come from the table.

use std::path::{Path, PathBuf};

use anclav_store_fs::Layout;
use anclav_store_fs::native_host::{BROWSER_APPS, BrowserApp, browser_app};
use serde::Serialize;
use tauri::AppHandle;

use crate::browser_page::Opened;
use crate::error::{CommandError, CommandResult};
use crate::off_main;

/// Folders a Linux browser's program is looked for in besides `PATH` (an app
/// started from the desktop may get a short one).
#[cfg(not(target_os = "macos"))]
const PROGRAM_DIRS: [&str; 4] = [
    "/usr/bin",
    "/usr/local/bin",
    "/snap/bin",
    "/var/lib/flatpak/exports/bin",
];

/// Folder names a copy that is not installed sits in: the Trash (macOS, and
/// the freedesktop one on Linux).
const TRASH_NAMES: [&str; 3] = [".Trash", ".Trashes", "Trash"];

/// Whether the real path `real` of a found copy is one that is not installed:
/// in the Trash, on a mounted disk image or volume (macOS `/Volumes`), or in
/// another person's home (macOS `/Users`; Linux `/home` also holds Homebrew's
/// own user, so it is not judged there).
fn set_aside(real: &Path, home: &Path) -> bool {
    let in_trash = real
        .components()
        .any(|c| TRASH_NAMES.iter().any(|t| c.as_os_str() == *t));
    let mac = cfg!(target_os = "macos");
    let on_volume = mac && real.starts_with("/Volumes");
    let others_home = mac && real.starts_with("/Users") && !real.starts_with(home);
    in_trash || on_volume || others_home
}

/// The places the browsers are looked for in on this computer.
pub struct Places {
    dirs: Vec<PathBuf>,
    user_home: PathBuf,
}

impl Places {
    /// macOS: the system's and the person's `Applications` (where Homebrew
    /// casks go too) and Setapp's folder; elsewhere `PATH` and the usual
    /// program folders.
    #[must_use]
    pub fn of_this_computer(user_home: &Path) -> Self {
        #[cfg(target_os = "macos")]
        let dirs = vec![
            PathBuf::from("/Applications"),
            user_home.join("Applications"),
            PathBuf::from("/Applications/Setapp"),
        ];
        #[cfg(not(target_os = "macos"))]
        let dirs = {
            let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default();
            dirs.extend(PROGRAM_DIRS.iter().map(PathBuf::from));
            dirs.push(user_home.join(".local/share/flatpak/exports/bin"));
            dirs
        };
        Self::new(dirs, user_home)
    }

    fn new(dirs: Vec<PathBuf>, user_home: &Path) -> Self {
        Self {
            dirs,
            user_home: user_home.to_path_buf(),
        }
    }

    /// Whether `path` is a browser installed here: a bundle folder (macOS) or a
    /// program file, which is not, or does not lead to, a copy in the Trash,
    /// on a mounted disk image or volume, or in another person's home.
    fn installed_at(&self, path: &Path) -> bool {
        let kind_ok = if cfg!(target_os = "macos") {
            path.is_dir()
        } else {
            path.is_file()
        };
        let home = self
            .user_home
            .canonicalize()
            .unwrap_or_else(|_| self.user_home.clone());
        kind_ok && path.canonicalize().is_ok_and(|real| !set_aside(&real, &home))
    }

    /// Where `app` is installed among these places, if it is (and it runs on
    /// this system).
    #[must_use]
    pub fn find(&self, app: &BrowserApp) -> Option<PathBuf> {
        app.target()?;
        let names = if cfg!(target_os = "macos") {
            app.mac_bundles
        } else {
            app.programs
        };
        self.dirs
            .iter()
            .find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| self.installed_at(p)))
    }

    /// The browsers installed among these places, in the table's order.
    #[must_use]
    pub fn installed(&self) -> Vec<(&'static BrowserApp, PathBuf)> {
        BROWSER_APPS
            .iter()
            .filter_map(|app| self.find(app).map(|p| (app, p)))
            .collect()
    }
}

/// Opens the browser `browser` at its extensions page when it can be told to
/// (`browser_page.rs`), else only the browser: the page then asks the person to
/// paste the address.
#[tauri::command]
pub async fn open_browser_extensions(app: AppHandle, browser: String) -> CommandResult<Opened> {
    off_main::run(app, move |_, _| {
        let places = Places::of_this_computer(&Layout::user_home()?);
        let failed = || CommandError::failed(format!("could not open {browser}"));
        let spec = browser_app(&browser).ok_or_else(failed)?;
        let installed = places.find(spec).ok_or_else(failed)?;
        crate::browser_page::open(spec, &installed, failed)
    })
    .await
}

/// One installed browser's own icon, as a `data:` URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserIconView {
    pub id: &'static str,
    pub icon_data_url: String,
}

/// The icon of `app` installed at `installed`: on macOS its small logo or its
/// bundle's icon, on Linux its `.desktop` entry's from the icon theme (cached).
fn icon_of(app: &BrowserApp, installed: &Path) -> Option<String> {
    if cfg!(target_os = "macos") {
        // A Chromium browser's small logo before its app icon, whose tile
        // (Brave's is white) is drawn for the Dock, not for a 16 px row.
        crate::external_app_icons::product_logo_data_url(installed)
            .or_else(|| crate::external_app_icons::bundle_icon_data_url(installed))
    } else {
        crate::external_app_icons::desktop_entry_icon_data_url(app.desktop_entries)
    }
}

/// The icons of the browsers installed here; one without an icon is left out
/// (the page shows a plain one).
#[tauri::command]
pub async fn browser_icons(app: AppHandle) -> CommandResult<Vec<BrowserIconView>> {
    off_main::run(app, move |_, _| {
        let places = Places::of_this_computer(&Layout::user_home()?);
        Ok(places
            .installed()
            .into_iter()
            .filter_map(|(spec, installed)| {
                icon_of(spec, &installed).map(|icon_data_url| BrowserIconView {
                    id: spec.id,
                    icon_data_url,
                })
            })
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn put(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if cfg!(target_os = "macos") {
            fs::create_dir_all(path).unwrap();
        } else {
            fs::write(path, "").unwrap();
        }
    }

    #[test]
    fn a_browser_is_found_only_where_it_is_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let (system, own) = (tmp.path().join("system"), tmp.path().join("own"));
        let places = Places::new(vec![system.clone(), own.clone()], tmp.path());
        assert!(places.installed().is_empty());
        let (chrome, firefox, edge) = if cfg!(target_os = "macos") {
            (
                own.join("Google Chrome.app"),
                system.join("Firefox Developer Edition.app"),
                system.join("Microsoft Edge.app"),
            )
        } else {
            (
                own.join("google-chrome"),
                system.join("firefox-developer-edition"),
                system.join("microsoft-edge"),
            )
        };
        for path in [&chrome, &firefox, &edge] {
            put(path);
        }
        let found: Vec<_> = places.installed().into_iter().map(|(a, p)| (a.id, p)).collect();
        assert_eq!(
            found,
            [("chrome", chrome), ("edge", edge), ("firefox-dev", firefox)]
        );
    }

    #[test]
    fn a_browser_not_of_this_system_is_never_found() {
        let tmp = tempfile::tempdir().unwrap();
        let places = Places::new(vec![tmp.path().to_path_buf()], tmp.path());
        put(&tmp.path().join("Arc.app"));
        put(&tmp.path().join("arc"));
        let arc = BROWSER_APPS.iter().find(|a| a.id == "arc").unwrap();
        assert_eq!(places.find(arc).is_some(), cfg!(target_os = "macos"));
    }

    #[test]
    fn a_copy_in_the_trash_on_a_volume_or_in_another_home_is_not_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let (apps, trash) = (tmp.path().join("apps"), tmp.path().join(".Trash"));
        let name = if cfg!(target_os = "macos") {
            "Firefox.app"
        } else {
            "firefox"
        };
        put(&trash.join(name));
        fs::create_dir_all(&apps).unwrap();
        std::os::unix::fs::symlink(trash.join(name), apps.join(name)).unwrap();
        let places = Places::new(vec![apps.clone(), trash], tmp.path());
        assert!(
            places.installed().is_empty(),
            "a link into the Trash, or the Trash itself"
        );

        let home = Path::new("/Users/me");
        assert!(set_aside(Path::new("/Users/me/.Trash/Brave Browser.app"), home));
        assert!(set_aside(
            Path::new("/home/me/.local/share/Trash/files/firefox"),
            home
        ));
        assert!(!set_aside(Path::new("/Applications/Firefox.app"), home));
        assert!(!set_aside(Path::new("/Users/me/Applications/Firefox.app"), home));
        assert!(!set_aside(Path::new("/Applications/Setapp/Firefox.app"), home));
        let mac = cfg!(target_os = "macos");
        assert_eq!(set_aside(Path::new("/Volumes/Firefox/Firefox.app"), home), mac);
        assert_eq!(
            set_aside(Path::new("/Users/other/Applications/Firefox.app"), home),
            mac
        );
        assert!(!set_aside(
            Path::new("/home/linuxbrew/.linuxbrew/bin/firefox"),
            Path::new("/home/me")
        ));

        fs::remove_file(apps.join(name)).unwrap();
        put(&apps.join(name));
        assert_eq!(places.installed().len(), 1, "a real install is found");
    }
}
