//! Where a project folder may be: never the person's whole account, the data
//! directory, the system, their keys, or (for an agent) their personal files.

use std::path::{Path, PathBuf};

use super::{Forbidden, ProjectError};

/// Where a project folder may not be: what would hand the machine the person's
/// whole account, the data directory, or their keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderGuard {
    pub home: PathBuf,
    pub data_dir: PathBuf,
    /// The person's own folders as their system names them, read by the store
    /// (Linux's `user-dirs.dirs`: `~/Документы`, `~/Téléchargements` …); an
    /// agent adds none of them, nor anything inside or above one.
    pub personal: Vec<PathBuf>,
}

/// OS system directories that must never be synced into a VM.
const FORBIDDEN_SYSTEM_DIRS: &[&str] = &[
    "/etc",
    "/private/etc",
    "/System",
    "/Library",
    "/usr",
    "/bin",
    "/sbin",
    "/dev",
    "/proc",
    "/sys",
    "/boot",
    "/root",
    "/var/root",
    "/private/var/root",
    "/var/db",
    "/private/var/db",
];

/// Top-level personal folders inside `$HOME` that MCP `project_add` refuses to
/// sync into a guest VM so automated clients cannot expose private personal files:
/// macOS's, and Linux's English defaults (a localized system's come in
/// [`FolderGuard::personal`]).
const MCP_FORBIDDEN_PERSONAL_DIRS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Movies",
    "Music",
    "Videos",
    "Public",
    "Templates",
];

/// Top-level folders a sync client keeps the person's files in, as named or
/// followed by a space (`Dropbox (Work)`, `OneDrive - Company`).
const MCP_FORBIDDEN_SYNC_ROOTS: &[&str] = &[
    "Dropbox",
    "OneDrive",
    "Nextcloud",
    "ownCloud",
    "Google Drive",
    "GoogleDrive",
    "iCloud Drive",
    "iCloudDrive",
    "pCloudDrive",
    "pCloud Drive",
    "Yandex.Disk",
    "MEGA",
    "MEGAsync",
    "Box",
    "Box Sync",
    "SynologyDrive",
    "Synology Drive",
    "Seafile",
    "Tresorit",
    "Proton Drive",
    "Insync",
    "Sync",
];

/// Top-level folders inside `$HOME` where apps keep their own data outside a
/// dot-folder: Ubuntu's snaps hold the person's real browser and mail profiles
/// (`~/snap/firefox/common/.mozilla`, `~/snap/thunderbird/common/.thunderbird`).
const MCP_FORBIDDEN_APP_DATA_DIRS: &[&str] = &["snap"];

/// Component-wise case-insensitive equality (matching APFS case-insensitive volumes).
fn component_eq_ci(a: std::path::Component<'_>, b: std::path::Component<'_>) -> bool {
    a.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

/// Whether `path` starts with `prefix`, comparing components case-insensitively.
fn path_starts_with_ci(path: &Path, prefix: &Path) -> bool {
    let mut p_it = path.components();
    for pre in prefix.components() {
        let Some(p) = p_it.next() else {
            return false;
        };
        if !component_eq_ci(p, pre) {
            return false;
        }
    }
    true
}

/// Strips `prefix` from `path` component-wise, case-insensitively.
fn strip_prefix_ci(path: &Path, prefix: &Path) -> Option<Vec<String>> {
    let mut p_it = path.components();
    for pre in prefix.components() {
        let p = p_it.next()?;
        if !component_eq_ci(p, pre) {
            return None;
        }
    }
    Some(
        p_it.map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect(),
    )
}

impl FolderGuard {
    /// Refuses the home folder and anything above it, the data directory, anything
    /// above or inside it, OS system directories (`/etc`, `/System`, `/usr`, …),
    /// and anything inside the home's hidden folders (`~/.ssh`, `~/.gnupg`, `~/.aws` …)
    /// and `~/Library`. Comparisons are case-insensitive for APFS. `folder` is canonical.
    pub fn check(&self, folder: &Path) -> Result<(), ProjectError> {
        let shown = || folder.display().to_string();
        if path_starts_with_ci(&self.home, folder) {
            return Err(ProjectError::Forbidden(shown(), Forbidden::Home));
        }
        if path_starts_with_ci(&self.data_dir, folder) || path_starts_with_ci(folder, &self.data_dir) {
            return Err(ProjectError::Forbidden(shown(), Forbidden::OwnData));
        }
        if FORBIDDEN_SYSTEM_DIRS.iter().any(|sys| {
            let sys = Path::new(sys);
            path_starts_with_ci(folder, sys) || path_starts_with_ci(sys, folder)
        }) {
            return Err(ProjectError::Forbidden(shown(), Forbidden::KeysOrSystem));
        }
        let first = strip_prefix_ci(folder, &self.home).and_then(|rel| rel.into_iter().next());
        if first.is_some_and(|n| n.starts_with('.') || n.eq_ignore_ascii_case("library")) {
            return Err(ProjectError::Forbidden(shown(), Forbidden::KeysOrSystem));
        }
        Ok(())
    }

    /// Stricter check for automated MCP `project_add`: requires `folder` to be
    /// strictly inside `self.home`, passes [`Self::check`], and blocks personal
    /// user folders (`Documents`, `Downloads` … and [`Self::personal`], inside or
    /// above), sync clients' folders (`Dropbox`, `Nextcloud` …),
    /// apps' data outside dot-folders (`~/snap`), and a hidden folder at any depth
    /// (`~/Code/x/.aws`, `~/snap/firefox/common/.mozilla`): an agent never picks
    /// where the person's keys and sign-ins live.
    pub fn check_mcp(&self, folder: &Path) -> Result<(), ProjectError> {
        let shown = || folder.display().to_string();
        self.check(folder)?;
        let Some(rel) = strip_prefix_ci(folder, &self.home) else {
            return Err(ProjectError::Forbidden(shown(), Forbidden::OutsideHome));
        };
        let Some(first) = rel.first() else {
            return Err(ProjectError::Forbidden(shown(), Forbidden::Home));
        };
        let named = |list: &[&str]| list.iter().any(|dir| first.eq_ignore_ascii_case(dir));
        let synced = MCP_FORBIDDEN_SYNC_ROOTS.iter().any(|root| {
            first.eq_ignore_ascii_case(root)
                || first
                    .get(..=root.len())
                    .is_some_and(|head| head.ends_with(' ') && head[..root.len()].eq_ignore_ascii_case(root))
        });
        let personal = self
            .personal
            .iter()
            .filter(|p| !path_starts_with_ci(&self.home, p))
            .any(|p| path_starts_with_ci(folder, p) || path_starts_with_ci(p, folder));
        if named(MCP_FORBIDDEN_PERSONAL_DIRS) || synced || personal {
            return Err(ProjectError::Forbidden(shown(), Forbidden::PersonalFolder));
        }
        if named(MCP_FORBIDDEN_APP_DATA_DIRS) || rel.iter().any(|part| part.starts_with('.')) {
            return Err(ProjectError::Forbidden(shown(), Forbidden::KeysOrSystem));
        }
        Ok(())
    }
}
