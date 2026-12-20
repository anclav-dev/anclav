//! Read-only host directory browser and validated folder chooser for adding
//! projects inside the app without blocking on a native Finder sheet.

use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use anclav_domain::FolderGuard;
use anclav_store_fs::Layout;
use serde::Serialize;
use crate::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::projects::{self, FolderChoice};

/// Maximum subdirectories returned per listing to keep rendering instant.
const MAX_ENTRIES: usize = 500;
/// Maximum total `read_dir` entries inspected (files + subdirectories) so a
/// folder with hundreds of thousands of entries cannot stall listing.
const MAX_SCAN: usize = 4_096;
/// Maximum quick-access root pills (`~` plus existing well-known folders).
const MAX_QUICK_ROOTS: usize = 5;
/// First existing folder under `~` opened when no starting path is given.
const DEFAULT_START_DIRS: &[&str] = &["Code", "Projects", "Developer"];
/// Well-known folders under `~` offered as quick-jump pills when present.
const QUICK_ROOT_NAMES: &[&str] = &["Code", "Projects", "Developer", "Documents", "Desktop"];
/// Top-level system roots (matched case-insensitively on the first path
/// component) that must never be synced into a guest machine.
const SENSITIVE_SYSTEM_ROOTS: &[&str] = &[
    "system", "library", "private", "etc", "var", "usr", "bin", "sbin", "dev", "proc", "sys", "boot", "root",
];
/// Windows `DrvFs` top-level system roots under `/mnt/<drive>/` that must never
/// be synced into a guest machine.
const SENSITIVE_DRVFS_ROOTS: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "system volume information",
    "$recycle.bin",
    "recovery",
];

/// A quick-jump root shown as a compact pill above the directory list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickRoot {
    pub label: String,
    pub path: String,
}

/// One subdirectory inside the currently browsed host folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDirEntry {
    pub name: String,
    pub path: String,
    pub is_git_repo: bool,
}

/// Snapshot of a single host directory for the in-app picker (directories only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDirListing {
    pub current: String,
    pub display_current: String,
    pub parent: Option<String>,
    pub home: String,
    pub is_git_repo: bool,
    pub quick_roots: Vec<QuickRoot>,
    pub entries: Vec<HostDirEntry>,
    pub truncated: bool,
}

fn host_picker_home() -> CommandResult<PathBuf> {
    match crate::core::win_home_dir() {
        Some(home) => Ok(home),
        None => Ok(Layout::user_home()?),
    }
}

/// Lists subdirectories of `path` (or the best starting folder under `~` when
/// omitted) without ever listing regular files or reading file contents.
#[tauri::command]
pub async fn list_host_dirs(
    app: AppHandle,
    path: Option<String>,
    show_hidden: Option<bool>,
) -> CommandResult<HostDirListing> {
    let hidden = show_hidden.unwrap_or(false);
    off_main::run(app, move |_, _| {
        let home = host_picker_home()?;
        list_dirs_at(path.as_deref(), hidden, &home)
    })
    .await
}

/// Validates a host directory selected in the in-app picker and mints a
/// one-time token in `Shared.chosen` so `add_project` accepts only validated
/// paths.
#[tauri::command]
pub async fn choose_host_dir(app: AppHandle, id: String, path: String) -> CommandResult<FolderChoice> {
    off_main::run(app, move |_, shared| {
        let home = host_picker_home()?;
        let real = validate_chosen_dir(&path, &shared.core.layout, &home)?;
        projects::remember_project_folder(shared, &id, real)
    })
    .await
}

fn is_sensitive_drvfs_dir(canonical: &Path) -> bool {
    let mut comps = canonical.components();
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return false;
    }
    let Some(Component::Normal(mnt)) = comps.next() else {
        return false;
    };
    if !mnt.to_str().is_some_and(|s| s.eq_ignore_ascii_case("mnt")) {
        return false;
    }
    let Some(Component::Normal(drive)) = comps.next() else {
        return true;
    };
    let Some(drive) = drive.to_str() else {
        return false;
    };
    if drive.len() != 1 || !drive.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    let Some(Component::Normal(top)) = comps.next() else {
        return true;
    };
    top.to_str().is_some_and(|name| {
        SENSITIVE_DRVFS_ROOTS
            .iter()
            .any(|root| name.eq_ignore_ascii_case(root))
    })
}

fn path_starts_with_ci(path: &Path, prefix: &Path) -> bool {
    let mut p_it = path.components();
    for pre in prefix.components() {
        let Some(p) = p_it.next() else {
            return false;
        };
        if !p
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&pre.as_os_str().to_string_lossy())
        {
            return false;
        }
    }
    true
}

/// Refuses system roots (case-insensitively on the first path component),
/// Windows `DrvFs` system roots under `/mnt/<drive>/`, and `<win_home>/AppData`.
pub(crate) fn check_sensitive_system_dir(canonical: &Path) -> CommandResult<()> {
    let first = canonical.components().find_map(|c| match c {
        Component::Normal(part) => part.to_str(),
        _ => None,
    });
    let in_win_appdata = crate::core::win_home_dir()
        .is_some_and(|win_home| path_starts_with_ci(canonical, &canonical_or(&win_home).join("AppData")));
    if first.is_some_and(|name| {
        SENSITIVE_SYSTEM_ROOTS
            .iter()
            .any(|root| name.eq_ignore_ascii_case(root))
    }) || is_sensitive_drvfs_dir(canonical)
        || in_win_appdata
    {
        return Err(CommandError::new(Code::ProjectKeys).with("folder", canonical.display()));
    }
    Ok(())
}

/// Refuses sensitive system roots, case-insensitive `~/Library` and `~/AppData`,
/// hidden home folders (`~/.ssh`, `~/.SSH`, …), the home/root itself, and `ANCLAV_HOME`.
pub(crate) fn check_allowed_dir(canonical: &Path, guard: &FolderGuard) -> CommandResult<()> {
    check_sensitive_system_dir(canonical)?;
    guard.check(canonical)?;
    let home_first = canonical
        .strip_prefix(&guard.home)
        .ok()
        .and_then(|rel| rel.components().next())
        .and_then(|c| c.as_os_str().to_str());
    if home_first.is_some_and(|name| {
        name.eq_ignore_ascii_case("library") || name.eq_ignore_ascii_case("appdata")
    }) {
        return Err(CommandError::new(Code::ProjectKeys).with("folder", canonical.display()));
    }
    Ok(())
}

/// Expands `~` / `~/...` against `home` and rejects NUL bytes or relative paths.
fn expand_tilde(raw: &str, home: &Path) -> CommandResult<PathBuf> {
    if raw.contains('\0') {
        return Err(CommandError::new(Code::ProjectFolder));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CommandError::new(Code::ProjectFolder));
    }
    if trimmed == "~" {
        return Ok(home.to_path_buf());
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return Ok(home.join(rest));
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(CommandError::new(Code::ProjectFolder))
    }
}

fn canonical_or(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn canonicalize_existing(target: &Path) -> CommandResult<PathBuf> {
    target.canonicalize().map_err(|e| match e.kind() {
        ErrorKind::NotFound => CommandError::new(Code::Missing).with("path", target.display()),
        _ => CommandError::failed(e),
    })
}

fn default_start_dir(home: &Path) -> PathBuf {
    for name in DEFAULT_START_DIRS {
        let candidate = home.join(name);
        if candidate.is_dir() {
            return candidate;
        }
    }
    home.to_path_buf()
}

fn display_path(path: &Path, home: &Path) -> String {
    if path == home {
        return "~".to_owned();
    }
    if let Ok(rel) = path.strip_prefix(home) {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

fn quick_roots(home: &Path) -> Vec<QuickRoot> {
    let mut roots = Vec::with_capacity(MAX_QUICK_ROOTS);
    roots.push(QuickRoot {
        label: "~".to_owned(),
        path: home.display().to_string(),
    });
    for name in QUICK_ROOT_NAMES {
        if roots.len() >= MAX_QUICK_ROOTS {
            break;
        }
        let candidate = home.join(name);
        if candidate.is_dir() {
            roots.push(QuickRoot {
                label: format!("~/{name}"),
                path: canonical_or(&candidate).display().to_string(),
            });
        }
    }
    roots
}

fn list_dirs_at(raw: Option<&str>, show_hidden: bool, home: &Path) -> CommandResult<HostDirListing> {
    let home = canonical_or(home);
    let target = match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(given) => expand_tilde(given, &home)?,
        None => default_start_dir(&home),
    };
    let canonical = canonicalize_existing(&target)?;
    if !canonical.is_dir() {
        return Err(CommandError::new(Code::NotAFolder).with("path", canonical.display()));
    }

    let read = fs::read_dir(&canonical).map_err(|e| match e.kind() {
        ErrorKind::NotFound => CommandError::new(Code::Missing).with("path", canonical.display()),
        _ => CommandError::failed(e),
    })?;

    let mut entries = Vec::new();
    let mut saw_overflow = false;
    for (scanned, item) in read.enumerate() {
        if scanned >= MAX_SCAN {
            saw_overflow = true;
            break;
        }
        let Ok(entry) = item else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        let entry_path = entry.path();
        let is_dir = ft.is_dir() || (ft.is_symlink() && fs::metadata(&entry_path).is_ok_and(|m| m.is_dir()));
        if !is_dir {
            continue;
        }
        let is_git_repo = entry_path.join(".git").symlink_metadata().is_ok();
        entries.push(HostDirEntry {
            name,
            path: entry_path.display().to_string(),
            is_git_repo,
        });
    }

    entries.sort_by(|a, b| {
        (!a.is_git_repo, a.name.to_lowercase(), &a.name).cmp(&(
            !b.is_git_repo,
            b.name.to_lowercase(),
            &b.name,
        ))
    });
    let truncated = saw_overflow || entries.len() > MAX_ENTRIES;
    entries.truncate(MAX_ENTRIES);

    Ok(HostDirListing {
        display_current: display_path(&canonical, &home),
        parent: canonical.parent().map(|p| p.display().to_string()),
        current: canonical.display().to_string(),
        home: home.display().to_string(),
        is_git_repo: canonical.join(".git").symlink_metadata().is_ok(),
        quick_roots: quick_roots(&home),
        entries,
        truncated,
    })
}

fn validate_chosen_dir(raw: &str, layout: &Layout, home: &Path) -> CommandResult<PathBuf> {
    let expanded = expand_tilde(raw, home)?;
    let canonical = canonicalize_existing(&expanded)?;
    if !canonical.is_dir() {
        return Err(CommandError::new(Code::NotAFolder).with("path", canonical.display()));
    }
    let guard = layout.folder_guard().map_err(CommandError::failed)?;
    check_allowed_dir(&canonical, &guard)?;
    let canonical_home = canonical_or(home);
    if canonical_home != guard.home {
        let host_guard = FolderGuard {
            home: canonical_home,
            data_dir: guard.data_dir.clone(),
            personal: Vec::new(),
            extra_forbidden: guard.extra_forbidden.clone(),
        };
        check_allowed_dir(&canonical, &host_guard)?;
    }
    let real = layout.project_folder(&canonical)?;
    Ok(real)
}

#[cfg(test)]
#[path = "dir_picker_tests.rs"]
mod tests;
