//! What Anclav keeps on this computer outside the secret stores, for
//! `anclav uninstall`: the data directory's own entries, by exact name and,
//! for a folder, by what it holds (anything else there is the person's and
//! stays), and the desktop app's
//! places in `~/Library`, only for the platform's data directory (a test copy
//! shares those with the person's app).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::backup::NEVER_INDEX;
use crate::images::{CURRENT as IMAGES_CURRENT, MANIFEST as IMAGE_MANIFEST};
use crate::layout::{IMAGE_DOWNLOADS, Layout, RUN_NAME_HEX};
use crate::native_host::{CONTACTS_FILE, EXTENSION_COPY_DIR, FIREFOX_ID_FILE};
use crate::profiles::PROFILE_FILE;

/// The data directory's files Anclav writes, by name.
const DATA_FILES: [&str; 37] = [
    "data-format.json",
    "data-format.lock",
    "settings.json",
    "settings.json.damaged",
    "settings.lock",
    "secrets.lock",
    "vault-scope",
    "vault-scope.origin",
    "server-owner",
    "retired-ids",
    "vault.enc",
    "vault.enc.next",
    "vault.enc.next.damaged",
    "vault.lock",
    "servers.json",
    "servers.lock",
    "server-autostart.json",
    "server-autostart.lock",
    "proxies.json",
    "proxies.lock",
    "folders.json",
    "folders.lock",
    "templates.json",
    "templates.lock",
    "host-build-trust.json",
    "host-build-trust.lock",
    "permissions.json",
    "permissions.lock",
    "app.log",
    "app.log.1",
    "ssh_config",
    "native-host",
    "cli",
    FIREFOX_ID_FILE,
    CONTACTS_FILE,
    ".backup-exclusions",
    FINDER_NOTES,
];

/// The data directory's folders Anclav makes, each ours only when all in it
/// is what Anclav puts there (a folder of the person's of the same name, in
/// a data directory shared with other things, is not).
const DATA_FOLDERS: [(&str, Holds); 13] = [
    ("images", Holds::Images),
    ("cache", Holds::Cache),
    ("profiles", Holds::Profiles),
    ("run", Holds::RunDirs),
    ("locks", Holds::Files(&[".lock"])),
    ("fonts", Holds::Files(&[".iso", ".json"])),
    (
        "browser-override",
        Holds::Files(&[".iso", ".json", ".part", ".tmp", ".making"]),
    ),
    ("servers", Holds::Servers),
    ("done", Holds::Files(&[crate::once::DONE])),
    ("terminal", Holds::Files(&[".command", ".greeting"])),
    ("vault", Holds::Files(&[".json", ".key"])),
    ("pending-transfers", Holds::Files(&[".enc", ".json", ".tmp"])),
    (EXTENSION_COPY_DIR, Holds::Extension),
];

/// What one of Anclav's folders holds.
#[derive(Clone, Copy)]
enum Holds {
    /// Image folders (each with its manifest), one being imported, `.download`, `current`.
    Images,
    /// Host-side caches (`cache/harnesses/...`).
    Cache,
    /// Profile folders, each with its `profile.json`.
    Profiles,
    /// Run directories, named by 12 hex digits, and the mark keeping them out
    /// of Spotlight's index.
    RunDirs,
    /// Files with these endings.
    Files(&'static [&'static str]),
    /// The servers' pinned host keys (`<id>.known_hosts`) and their Tor state
    /// folders (`<id>.tor`).
    Servers,
    /// The browser extension as the person loads it: its files and folders.
    Extension,
}

/// What the browser extension is made of, at its top.
const EXTENSION_FOLDERS: [&str; 4] = ["_locales", "icons", "firefox", "fonts"];
const EXTENSION_FILES: [&str; 5] = [".js", ".json", ".css", ".html", ".md"];

/// An image being imported: `.<id>.importing`.
const IMPORTING: &str = ".importing";

impl Holds {
    fn is_ours(self, entry: &fs::DirEntry) -> bool {
        let Ok(name) = entry.file_name().into_string() else {
            return false;
        };
        let path = entry.path();
        if name == FINDER_NOTES {
            return true;
        }
        match self {
            Self::Images => {
                name == IMAGES_CURRENT
                    || path.join(IMAGE_MANIFEST).is_file()
                    || (name == IMAGE_DOWNLOADS && !path.is_symlink() && path.is_dir())
                    || (name.starts_with('.')
                        && (name.ends_with(IMPORTING)
                            || name.contains(".importing-")
                            || name.contains(".backup-"))
                        && path.is_dir())
            }
            Self::Cache => name == "harnesses" && !path.is_symlink() && path.is_dir(),
            Self::Profiles => path.join(PROFILE_FILE).is_file(),
            Self::RunDirs => {
                (name == NEVER_INDEX && path.is_file())
                    || name.len() == RUN_NAME_HEX
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        && path.is_dir()
            }
            Self::Files(ends) => ends.iter().any(|e| name.ends_with(e)) && path.is_file(),
            Self::Servers => {
                (name.ends_with(".known_hosts") && path.is_file())
                    || (path.extension().is_some_and(|e| e == "tor") && !path.is_symlink() && path.is_dir())
            }
            Self::Extension => {
                (EXTENSION_FOLDERS.contains(&name.as_str()) && !path.is_symlink() && path.is_dir())
                    || (EXTENSION_FILES.iter().any(|e| name.ends_with(e)) && path.is_file())
            }
        }
    }

    /// Whether all in `dir` is Anclav's.
    fn all_ours(self, dir: &Path) -> bool {
        fs::read_dir(dir).is_ok_and(|entries| entries.flatten().all(|e| self.is_ours(&e)))
    }
}

/// Finder's notes on the folder itself, made when it was opened there.
const FINDER_NOTES: &str = ".DS_Store";

/// Written into every data directory as it is first opened: without one of
/// them a folder is not Anclav's, and nothing in it is touched.
const MARKS: [&str; 2] = ["vault-scope", ".backup-exclusions"];

/// The desktop app as the system knows it: its bundle id
/// (`apps/desktop/tauri.conf.json`) and the name a development build runs under.
const APP_NAMES: [&str; 2] = ["app.anclav.desktop", "anclav-desktop"];

/// Where the system and the app's web view keep an app's data, in the person's
/// home, by the app's name (`{}`).
const APP_PLACES: [&str; 6] = [
    "Library/WebKit/{}",
    "Library/Caches/{}",
    "Library/HTTPStorages/{}",
    "Library/HTTPStorages/{}.binarycookies",
    "Library/Preferences/{}.plist",
    "Library/Saved Application State/{}.savedState",
];

/// Why a data directory is not removed.
#[derive(Debug, thiserror::Error)]
pub enum NotOurs {
    #[error("{0} has none of the files anclav writes into its data directory: nothing in it is touched")]
    Unmarked(PathBuf),
    #[error("{0} holds the home folder: it cannot be a data directory to remove")]
    HoldsHome(PathBuf),
    #[error("{0} is not an absolute path: it would name a folder relative to wherever this runs")]
    Relative(PathBuf),
}

/// What exists now of Anclav's on this computer, outside the secret stores.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Footprint {
    /// The data directory's own entries.
    pub data: Vec<PathBuf>,
    /// Other entries found in the data directory: kept, with the folder.
    pub not_ours: Vec<PathBuf>,
    /// The desktop app's places in `~/Library`.
    pub app: Vec<PathBuf>,
}

impl Footprint {
    /// What `layout`'s data directory holds, and the app's places when it is
    /// the platform's own.
    pub fn of(layout: &Layout) -> Result<Self, FootprintError> {
        if !layout.home().is_absolute() {
            return Err(NotOurs::Relative(layout.home().to_owned()).into());
        }
        let home = Layout::user_home()?;
        let app = layout.is_platform_default().then_some(home.as_path());
        Self::with(layout, &home, app)
    }

    /// `layout`'s entries, refused when the folder is not Anclav's or holds
    /// `user_home`; the app's places under `app_home`.
    fn with(layout: &Layout, user_home: &Path, app_home: Option<&Path>) -> Result<Self, FootprintError> {
        let mut found = Self {
            app: app_home.map(app_places).unwrap_or_default(),
            ..Self::default()
        };
        let dir = layout.home();
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(found),
            Err(e) => return Err(e.into()),
        };
        let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
        if canonical(user_home).starts_with(canonical(dir)) {
            return Err(NotOurs::HoldsHome(dir.to_owned()).into());
        }
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_str().unwrap_or_default();
            let folder = DATA_FOLDERS.iter().find(|(n, _)| *n == name);
            let ours = match folder {
                Some((_, holds)) => {
                    let path = entry.path();
                    !path.is_symlink() && path.is_dir() && holds.all_ours(&path)
                }
                None => DATA_FILES.contains(&name) && entry.path().is_file(),
            };
            if ours {
                found.data.push(entry.path());
            } else {
                found.not_ours.push(entry.path());
            }
        }
        if !MARKS.iter().any(|m| dir.join(m).exists()) {
            // What an earlier uninstall left (the person's files) is nothing of
            // ours; entries named like ours in an unmarked folder are not ours
            // to judge.
            if found.data.iter().any(|p| !p.ends_with(FINDER_NOTES)) {
                return Err(NotOurs::Unmarked(dir.to_owned()).into());
            }
            found.data.clear();
            found.not_ours.clear();
        }
        found.data.sort();
        found.not_ours.sort();
        Ok(found)
    }
}

/// Why the footprint could not be read.
#[derive(Debug, thiserror::Error)]
pub enum FootprintError {
    #[error(transparent)]
    NotOurs(#[from] NotOurs),
    #[error("read the data directory: {0}")]
    Io(#[from] io::Error),
}

fn app_places(home: &Path) -> Vec<PathBuf> {
    APP_NAMES
        .iter()
        .flat_map(|name| APP_PLACES.iter().map(move |p| home.join(p.replace("{}", name))))
        .filter(|p| p.symlink_metadata().is_ok())
        .collect()
}

/// Removes `path`: a folder with all in it, a file, or a link (never what it
/// points to). Gone already is done.
pub fn remove_entry(path: &Path) -> io::Result<()> {
    let removed = match path.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match removed {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Removes the data directory itself once nothing is left in it; `false` when
/// something (the person's) is.
pub fn remove_if_empty(dir: &Path) -> io::Result<bool> {
    match fs::remove_dir(dir) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[path = "footprint_tests.rs"]
mod tests;
