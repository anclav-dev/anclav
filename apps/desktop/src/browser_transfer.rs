//! Desktop IPC commands for the 1-click Browser Session Transfer helper:
//! inspects, installs, and removes Native Messaging host manifests via
//! `anclav_store_fs::native_host`, and keeps and reveals the extension's copy
//! in the data directory (its Firefox manifests carry this computer's own
//! add-on id; it is updated in place, so a browser never loses it). Each
//! browser's state says whether it is installed here and which version of the
//! extension last talked from it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_store_fs::Layout;
use anclav_store_fs::native_host::{
    BROWSER_APPS, BrowserApp, BrowserHostStatus, BrowserKind, DEFAULT_CHROME_ID, EXTENSION_COPY_DIR,
    ExtensionContact, NativeHostError, WRAPPER_FILE, extension_contacts, extension_copy_version,
    firefox_addon_id, install_for, status_in, sync_extension_copy, uninstall_in,
};
use serde::Serialize;
use crate::AppHandle;

use crate::browser_apps::Places;
use crate::browser_running::{Found, silent_while_open};
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

const EXTENSION_SUBPATH: &str = "extensions/session-transfer";
const EXTENSION_MANIFEST: &str = "manifest.json";
const BUNDLED_RESOURCES: &str = "Resources";
const LINUX_SHARE_DIR: &str = "share/anclav";
#[cfg(any(debug_assertions, test))]
const REPO_MARKER: &str = "Cargo.toml";
#[cfg(any(debug_assertions, test))]
const MAX_EXE_ANCESTORS: usize = 6;
/// The Firefox manifest inside the copy, the file Firefox's page asks for.
const FIREFOX_MANIFEST: &str = "firefox/manifest.json";
/// After this long without a word from a browser's extension it is no longer
/// taken to be there: it talks at least hourly while its browser runs, and at
/// the browser's start.
const QUIET_AFTER_SECS: u64 = 24 * 60 * 60;

/// What a browser's extension last said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenView {
    /// The version it named.
    pub version: String,
    /// It talked within [`QUIET_AFTER_SECS`]; not: it was removed, or the
    /// browser was not opened since.
    pub lately: bool,
    /// The browser runs and has a while without a word from it (at its start,
    /// hourly since): it was removed, and the row offers to add it again.
    pub silent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHostStatusView {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    pub installed: bool,
    pub valid_wrapper: bool,
    pub allowed_id: Option<String>,
    /// The browser is installed on this computer.
    pub present: bool,
    /// What the extension last said from this browser (`None`: never).
    pub seen: Option<SeenView>,
    /// Its extensions page (`chrome://extensions`, `about:debugging#…`).
    pub extensions_page: &'static str,
}

/// One extension id a browser lets reach anclav.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowedIdView {
    pub id: String,
    pub kind: &'static str,
    /// anclav's own copy of the extension carries it: it stays let in.
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeHostStatusView {
    pub cli_ready: bool,
    pub wrapper_installed: bool,
    pub extension_available: bool,
    pub extension_display_path: Option<String>,
    /// The copy's folder in full (for Chromium browsers' folder picker).
    pub extension_path: Option<String>,
    /// The copy's Firefox manifest in full (for Firefox's file picker).
    pub firefox_manifest_path: Option<String>,
    /// The version the copy carries now (`None`: no copy made yet).
    pub extension_version: Option<String>,
    pub browsers: Vec<BrowserHostStatusView>,
    pub default_extension_id: &'static str,
    /// This computer's own Firefox add-on id (empty when it cannot be read).
    pub default_firefox_id: String,
    /// Every extension id this data directory's manifests let in, Chrome's first.
    pub allowed_ids: Vec<AllowedIdView>,
}

fn is_valid_extension_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join(EXTENSION_MANIFEST).is_file()
}

/// Locates `extensions/session-transfer` relative to `exe`: packaged layouts
/// (macOS `Contents/Resources`, `AppImage` `../share/anclav`, `.deb`
/// `../../share/anclav`), then a trusted dev checkout ancestor with `Cargo.toml`
/// (debug/test builds only). Never accepts arbitrary user paths.
pub(crate) fn extension_dir_from(exe: &Path) -> Option<PathBuf> {
    let grand = exe.parent().and_then(Path::parent);
    let great = grand.and_then(Path::parent);
    let bundled = [
        grand.map(|d| d.join(BUNDLED_RESOURCES).join(EXTENSION_SUBPATH)),
        grand.map(|d| d.join(LINUX_SHARE_DIR).join(EXTENSION_SUBPATH)),
        great.map(|d| d.join(LINUX_SHARE_DIR).join(EXTENSION_SUBPATH)),
    ];
    if let Some(found) = bundled.into_iter().flatten().find(|d| is_valid_extension_dir(d)) {
        return Some(found.canonicalize().unwrap_or(found));
    }
    #[cfg(any(debug_assertions, test))]
    for ancestor in exe.ancestors().skip(1).take(MAX_EXE_ANCESTORS) {
        let marker = ancestor.join(REPO_MARKER);
        let candidate = ancestor.join(EXTENSION_SUBPATH);
        if marker.is_file()
            && anclav_store_fs::only_ours(&marker)
            && is_valid_extension_dir(&candidate)
            && let Ok(canonical) = candidate.canonicalize()
            && anclav_store_fs::only_ours_from_root(&canonical)
        {
            return Some(canonical);
        }
    }
    None
}

/// Locates the verified `extensions/session-transfer` directory for this build.
pub(crate) fn extension_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    extension_dir_from(&exe)
}

fn display_path(path: &Path, home: &Path) -> String {
    let canon_home = home.canonicalize().ok();
    for base in [Some(home), canon_home.as_deref()].into_iter().flatten() {
        if !base.as_os_str().is_empty()
            && let Ok(rest) = path.strip_prefix(base)
        {
            return if rest.as_os_str().is_empty() {
                "~".to_owned()
            } else {
                format!("~/{}", rest.display())
            };
        }
    }
    path.display().to_string()
}

fn kind_name(kind: BrowserKind) -> &'static str {
    match kind {
        BrowserKind::Chrome => "chrome",
        BrowserKind::Firefox => "firefox",
    }
}

/// The ids the manifests in `targets` let in, each once, Chrome's first; `own`
/// for the default Chrome id and this computer's Firefox id.
fn allowed_id_views(targets: &[BrowserHostStatus], own_firefox: &str) -> Vec<AllowedIdView> {
    let mut views: Vec<AllowedIdView> = Vec::new();
    for kind in [BrowserKind::Chrome, BrowserKind::Firefox] {
        for id in targets
            .iter()
            .filter(|t| t.kind == kind)
            .flat_map(|t| &t.allowed_ids)
        {
            let kind = kind_name(kind);
            if views.iter().any(|v| v.kind == kind && &v.id == id) {
                continue;
            }
            let own_id = if kind == "chrome" {
                DEFAULT_CHROME_ID
            } else {
                own_firefox
            };
            let own = id == own_id;
            views.push(AllowedIdView {
                id: id.clone(),
                kind,
                own,
            });
        }
    }
    views
}

/// One browser's view: its own name and page, its target's registration.
fn browser_status_view(
    app: &'static BrowserApp,
    target: &BrowserHostStatus,
    found: Found,
    (seen, now_unix): (Option<ExtensionContact>, u64),
) -> BrowserHostStatusView {
    let seen = seen.map(|c| SeenView {
        lately: now_unix.saturating_sub(c.seen_unix) < QUIET_AFTER_SECS,
        silent: silent_while_open(c.seen_unix, found.started_unix, now_unix),
        version: c.version,
    });
    BrowserHostStatusView {
        id: app.id,
        label: app.label,
        kind: kind_name(target.kind),
        installed: target.installed,
        valid_wrapper: target.valid_wrapper,
        allowed_id: target.allowed_id.clone(),
        present: found.installed,
        seen,
        extensions_page: app.page,
    }
}

/// Every browser that runs on this system, `found` telling which are
/// installed and running, at `now_unix`.
fn status_view(
    (user_home, data_dir): (&Path, &Path),
    cli: &Path,
    ext_dir: Option<&Path>,
    found: &dyn Fn(&BrowserApp) -> Found,
    now_unix: u64,
) -> NativeHostStatusView {
    let mut seen = extension_contacts(data_dir);
    let targets = status_in(user_home, data_dir);
    let browsers = BROWSER_APPS
        .iter()
        .filter_map(|app| {
            let target = app.target().and_then(|t| targets.iter().find(|s| s.id == t.id))?;
            Some(browser_status_view(
                app,
                target,
                found(app),
                (seen.remove(app.id), now_unix),
            ))
        })
        .collect();
    let wrapper_installed =
        fs::symlink_metadata(data_dir.join(WRAPPER_FILE)).is_ok_and(|meta| meta.file_type().is_file());
    // The person loads the copy in the data directory: its Firefox manifests
    // carry this computer's id, the only one the native host lets in.
    let copy = data_dir.join(EXTENSION_COPY_DIR);
    let full = |p: &Path| p.to_str().map(str::to_owned);
    let default_firefox_id = firefox_addon_id(data_dir).unwrap_or_default();
    NativeHostStatusView {
        allowed_ids: allowed_id_views(&targets, &default_firefox_id),
        cli_ready: cli.exists(),
        wrapper_installed,
        extension_available: ext_dir.is_some(),
        extension_display_path: ext_dir.map(|_| display_path(&copy, user_home)),
        extension_path: ext_dir.and_then(|_| full(&copy)),
        firefox_manifest_path: ext_dir.and_then(|_| full(&copy.join(FIREFOX_MANIFEST))),
        extension_version: extension_copy_version(data_dir),
        browsers,
        default_extension_id: DEFAULT_CHROME_ID,
        default_firefox_id,
    }
}

/// [`status_view`] with the browsers installed on this computer.
fn status_here(user_home: &Path, data_dir: &Path, cli: &Path) -> NativeHostStatusView {
    let places = Places::of_this_computer(user_home);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    status_view(
        (user_home, data_dir),
        cli,
        extension_dir().as_deref(),
        &|app| {
            places
                .find(app)
                .map_or_else(Found::default, |path| Found::at(&path))
        },
        now,
    )
}

/// Brings the copy in `data_dir` up to date with the shipped extension at
/// `source` (made when missing).
pub(crate) fn sync_copy_from(source: &Path, data_dir: &Path) -> Result<PathBuf, NativeHostError> {
    let id = firefox_addon_id(data_dir)?;
    Ok(sync_extension_copy(source, data_dir, &id)?.dir)
}

fn map_native_host_error(err: NativeHostError) -> CommandError {
    match err {
        NativeHostError::InvalidChromeId => CommandError::new(Code::NativeHostValue).with("why", "chromeId"),
        NativeHostError::InvalidFirefoxId => {
            CommandError::new(Code::NativeHostValue).with("why", "firefoxId")
        }
        NativeHostError::InvalidPath(detail) => CommandError::failed(detail),
        // The person typed no id: the file is named, so it can be removed.
        damaged @ NativeHostError::DamagedIdFile(_) => CommandError::failed(damaged),
        NativeHostError::Io(io) => CommandError::failed(io),
    }
}

fn trim_opt(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn resolve_chrome_id(chrome_id: Option<String>) -> String {
    trim_opt(chrome_id).unwrap_or_else(|| DEFAULT_CHROME_ID.to_owned())
}

#[tauri::command]
pub async fn native_host_status(app: AppHandle) -> CommandResult<NativeHostStatusView> {
    off_main::run(app, move |_, shared| {
        let user_home = Layout::user_home()?;
        Ok(status_here(
            &user_home,
            shared.core.layout.home(),
            &shared.core.cli,
        ))
    })
    .await
}

#[tauri::command]
pub async fn install_native_host(
    app: AppHandle,
    chrome_id: Option<String>,
    firefox_id: Option<String>,
) -> CommandResult<NativeHostStatusView> {
    off_main::run(app, move |_, shared| {
        shared.core.ensure_lasting_cli()?;
        if !shared.core.cli.exists() {
            return Err(CommandError::new(Code::CliMissing).with("path", shared.core.cli.display()));
        }
        let user_home = Layout::user_home()?;
        let data_dir = shared.core.layout.home();
        let chrome = resolve_chrome_id(chrome_id);
        let firefox = match trim_opt(firefox_id) {
            Some(id) => id,
            None => firefox_addon_id(data_dir).map_err(map_native_host_error)?,
        };
        // The browsers installed here get their folder even before they made one.
        let installed: Vec<&str> = Places::of_this_computer(&user_home)
            .installed()
            .into_iter()
            .filter_map(|(app, _)| app.target().map(|t| t.id))
            .collect();
        install_for(
            &user_home,
            data_dir,
            &shared.core.cli,
            (Some(chrome.as_str()), Some(firefox.as_str())),
            &installed,
        )
        .map_err(map_native_host_error)?;
        if let Some(source) = extension_dir() {
            sync_extension_copy(&source, data_dir, &firefox).map_err(map_native_host_error)?;
        }
        Ok(status_here(&user_home, data_dir, &shared.core.cli))
    })
    .await
}

#[tauri::command]
pub async fn uninstall_native_host(app: AppHandle) -> CommandResult<NativeHostStatusView> {
    off_main::run(app, move |_, shared| {
        let user_home = Layout::user_home()?;
        let data_dir = shared.core.layout.home();
        uninstall_in(&user_home, data_dir).map_err(map_native_host_error)?;
        Ok(status_here(&user_home, data_dir, &shared.core.cli))
    })
    .await
}

#[tauri::command]
pub async fn reveal_extension_folder(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let Some(source) = extension_dir() else {
            return Err(CommandError::new(Code::Missing).with("path", EXTENSION_SUBPATH));
        };
        let dir = sync_copy_from(&source, shared.core.layout.home()).map_err(map_native_host_error)?;
        crate::project_views::reveal(&dir)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "browser_transfer_tests.rs"]
mod tests;
