//! Desktop IPC commands for the 1-click Browser Session Transfer helper:
//! inspects, installs, and removes Native Messaging host manifests via
//! `anclav_store_fs::native_host`, and reveals the bundled extension folder.

use std::fs;
use std::path::{Path, PathBuf};

use anclav_store_fs::Layout;
use anclav_store_fs::native_host::{
    BrowserHostStatus, BrowserKind, DEFAULT_CHROME_ID, DEFAULT_FIREFOX_ID, NativeHostError, WRAPPER_FILE,
    install_in, status_in, uninstall_in,
};
use serde::Serialize;
use tauri::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

const EXTENSION_SUBPATH: &str = "extensions/session-transfer";
const EXTENSION_MANIFEST: &str = "manifest.json";
const BUNDLED_RESOURCES: &str = "Resources";
const REPO_MARKER: &str = "Cargo.toml";
const MAX_EXE_ANCESTORS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserHostStatusView {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: &'static str,
    pub installed: bool,
    pub valid_wrapper: bool,
    pub allowed_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeHostStatusView {
    pub cli_ready: bool,
    pub wrapper_installed: bool,
    pub extension_available: bool,
    pub extension_display_path: Option<String>,
    pub browsers: Vec<BrowserHostStatusView>,
    pub default_extension_id: &'static str,
    pub default_firefox_id: &'static str,
}

fn is_valid_extension_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join(EXTENSION_MANIFEST).is_file()
}

/// Locates `extensions/session-transfer` relative to `exe`: first inside a
/// macOS app bundle (`Contents/Resources/extensions/session-transfer`), then
/// in a dev checkout ancestor containing `Cargo.toml`. Never accepts arbitrary
/// user paths.
pub(crate) fn extension_dir_from(exe: &Path) -> Option<PathBuf> {
    if let Some(bundled) = exe
        .parent()
        .and_then(Path::parent)
        .map(|contents| contents.join(BUNDLED_RESOURCES).join(EXTENSION_SUBPATH))
        && is_valid_extension_dir(&bundled)
    {
        return Some(bundled.canonicalize().unwrap_or(bundled));
    }
    for ancestor in exe.ancestors().skip(1).take(MAX_EXE_ANCESTORS) {
        if ancestor.join(REPO_MARKER).is_file() {
            let candidate = ancestor.join(EXTENSION_SUBPATH);
            if is_valid_extension_dir(&candidate) {
                return Some(candidate.canonicalize().unwrap_or(candidate));
            }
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

fn browser_status_view(status: BrowserHostStatus) -> BrowserHostStatusView {
    BrowserHostStatusView {
        id: status.id,
        label: status.label,
        kind: match status.kind {
            BrowserKind::Chrome => "chrome",
            BrowserKind::Firefox => "firefox",
        },
        installed: status.installed,
        valid_wrapper: status.valid_wrapper,
        allowed_id: status.allowed_id,
    }
}

fn status_view(
    user_home: &Path,
    data_dir: &Path,
    cli: &Path,
    ext_dir: Option<&Path>,
) -> NativeHostStatusView {
    let browsers = status_in(user_home, data_dir)
        .into_iter()
        .map(browser_status_view)
        .collect();
    let wrapper_installed =
        fs::symlink_metadata(data_dir.join(WRAPPER_FILE)).is_ok_and(|meta| meta.file_type().is_file());
    let extension_display_path = ext_dir.map(|p| display_path(p, user_home));
    NativeHostStatusView {
        cli_ready: cli.exists(),
        wrapper_installed,
        extension_available: extension_display_path.is_some(),
        extension_display_path,
        browsers,
        default_extension_id: DEFAULT_CHROME_ID,
        default_firefox_id: DEFAULT_FIREFOX_ID,
    }
}

fn map_native_host_error(err: NativeHostError) -> CommandError {
    match err {
        NativeHostError::InvalidChromeId => CommandError::new(Code::NativeHostValue).with("why", "chromeId"),
        NativeHostError::InvalidFirefoxId => {
            CommandError::new(Code::NativeHostValue).with("why", "firefoxId")
        }
        NativeHostError::InvalidPath(detail) => CommandError::failed(detail),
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
        Ok(status_view(
            &user_home,
            shared.core.layout.home(),
            &shared.core.cli,
            extension_dir().as_deref(),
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
        if !shared.core.cli.exists() {
            return Err(CommandError::new(Code::CliMissing).with("path", shared.core.cli.display()));
        }
        let user_home = Layout::user_home()?;
        let data_dir = shared.core.layout.home();
        let chrome = resolve_chrome_id(chrome_id);
        let firefox = trim_opt(firefox_id);
        install_in(
            &user_home,
            data_dir,
            &shared.core.cli,
            Some(chrome.as_str()),
            firefox.as_deref(),
        )
        .map_err(map_native_host_error)?;
        Ok(status_view(
            &user_home,
            data_dir,
            &shared.core.cli,
            extension_dir().as_deref(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn uninstall_native_host(app: AppHandle) -> CommandResult<NativeHostStatusView> {
    off_main::run(app, move |_, shared| {
        let user_home = Layout::user_home()?;
        let data_dir = shared.core.layout.home();
        uninstall_in(&user_home, data_dir).map_err(map_native_host_error)?;
        Ok(status_view(
            &user_home,
            data_dir,
            &shared.core.cli,
            extension_dir().as_deref(),
        ))
    })
    .await
}

#[tauri::command]
pub async fn reveal_extension_folder(app: AppHandle) -> CommandResult<()> {
    off_main::run(app, move |_, _| {
        let Some(dir) = extension_dir() else {
            return Err(CommandError::new(Code::Missing).with("path", EXTENSION_SUBPATH));
        };
        if !crate::project_views::reveal_command(&dir).status()?.success() {
            return Err(CommandError::new(Code::FinderFailed)
                .with("detail", format!("Finder could not show {}", dir.display())));
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn maps_native_host_errors_to_typed_codes() {
        let chrome = map_native_host_error(NativeHostError::InvalidChromeId);
        assert_eq!(
            (chrome.kind, chrome.code),
            (ErrorKind::Invalid, Code::NativeHostValue)
        );
        assert_eq!(chrome.params.get("why").map(String::as_str), Some("chromeId"));

        let firefox = map_native_host_error(NativeHostError::InvalidFirefoxId);
        assert_eq!(
            (firefox.kind, firefox.code),
            (ErrorKind::Invalid, Code::NativeHostValue)
        );
        assert_eq!(firefox.params.get("why").map(String::as_str), Some("firefoxId"));

        let invalid_path = map_native_host_error(NativeHostError::InvalidPath("bad".into()));
        assert_eq!(
            (invalid_path.kind, invalid_path.code),
            (ErrorKind::Failed, Code::Failed)
        );
        assert_eq!(invalid_path.params.get("detail").map(String::as_str), Some("bad"));

        let io = map_native_host_error(NativeHostError::Io(std::io::Error::other("disk full")));
        assert_eq!((io.kind, io.code), (ErrorKind::Failed, Code::Failed));
        assert!(io.params.get("detail").is_some_and(|d| d.contains("disk full")));
    }

    #[test]
    fn status_view_tracks_wrapper_browsers_and_shortens_home_path() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let data = tmp.path().join("data");
        let cli = tmp.path().join("anclav");
        let ext = home.join(EXTENSION_SUBPATH);
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&ext).unwrap();
        fs::write(&cli, "#!/bin/sh\n").unwrap();

        let before = status_view(&home, &data, &cli, Some(&ext));
        assert!(before.cli_ready);
        assert!(!before.wrapper_installed);
        assert!(before.extension_available);
        assert_eq!(
            before.extension_display_path.as_deref(),
            Some("~/extensions/session-transfer")
        );
        assert_eq!(before.default_extension_id, DEFAULT_CHROME_ID);
        assert_eq!(before.default_firefox_id, DEFAULT_FIREFOX_ID);
        assert_eq!(before.browsers.len(), 4);
        assert!(before.browsers.iter().all(|b| !b.installed && !b.valid_wrapper));

        let chrome_id = "abcdefghijklmnopabcdefghijklmnop";
        install_in(&home, &data, &cli, Some(chrome_id), None).unwrap();

        let installed = status_view(&home, &data, &cli, None);
        assert!(installed.wrapper_installed);
        assert!(!installed.extension_available);
        assert!(installed.extension_display_path.is_none());
        let chrome = installed.browsers.iter().find(|b| b.id == "chrome").unwrap();
        assert_eq!(chrome.kind, "chrome");
        assert!(chrome.installed && chrome.valid_wrapper);
        assert_eq!(chrome.allowed_id.as_deref(), Some(chrome_id));
        let firefox = installed.browsers.iter().find(|b| b.id == "firefox").unwrap();
        assert_eq!(firefox.kind, "firefox");
        assert!(firefox.installed && firefox.valid_wrapper);
        assert_eq!(firefox.allowed_id.as_deref(), Some(DEFAULT_FIREFOX_ID));

        uninstall_in(&home, &data).unwrap();
        let after = status_view(&home, &data, &tmp.path().join("missing-cli"), Some(&ext));
        assert!(!after.cli_ready);
        assert!(!after.wrapper_installed);
        assert!(after.browsers.iter().all(|b| !b.installed));

        // Component-safe prefix shortening: /Users/al does not strip /Users/alice/ext.
        assert_eq!(
            display_path(Path::new("/Users/alice/ext"), Path::new("/Users/al")),
            "/Users/alice/ext"
        );
        assert_eq!(
            display_path(Path::new("/Users/al/ext"), Path::new("/Users/al")),
            "~/ext"
        );
    }

    #[test]
    fn extension_dir_finds_bundled_and_repo_checkouts_only() {
        let tmp = tempfile::tempdir().unwrap();

        // Non-repo ancestor without Cargo.toml is ignored.
        let downloads = tmp.path().join("Downloads");
        let app_exe = downloads.join("anclav.app/Contents/MacOS/anclav-desktop");
        fs::create_dir_all(app_exe.parent().unwrap()).unwrap();
        fs::write(&app_exe, "bin").unwrap();
        let stray_ext = downloads.join(EXTENSION_SUBPATH);
        fs::create_dir_all(&stray_ext).unwrap();
        fs::write(stray_ext.join(EXTENSION_MANIFEST), "{}").unwrap();
        assert!(extension_dir_from(&app_exe).is_none());

        // Bundled Contents/Resources/extensions/session-transfer is found when manifest.json exists.
        let bundled = downloads
            .join("anclav.app/Contents/Resources")
            .join(EXTENSION_SUBPATH);
        fs::create_dir_all(&bundled).unwrap();
        assert!(extension_dir_from(&app_exe).is_none());
        fs::write(bundled.join(EXTENSION_MANIFEST), "{}").unwrap();
        assert_eq!(
            extension_dir_from(&app_exe),
            Some(bundled.canonicalize().unwrap())
        );

        // Dev checkout ancestor with Cargo.toml and manifest.json is found.
        let repo = tmp.path().join("repo");
        let dev_exe = repo.join("target/debug/anclav-desktop");
        fs::create_dir_all(dev_exe.parent().unwrap()).unwrap();
        fs::write(&dev_exe, "bin").unwrap();
        fs::write(repo.join(REPO_MARKER), "[workspace]\n").unwrap();
        let repo_ext = repo.join(EXTENSION_SUBPATH);
        fs::create_dir_all(&repo_ext).unwrap();
        fs::write(repo_ext.join(EXTENSION_MANIFEST), "{}").unwrap();
        assert_eq!(
            extension_dir_from(&dev_exe),
            Some(repo_ext.canonicalize().unwrap())
        );
    }

    #[test]
    fn trim_opt_drops_blank_values_and_resolve_chrome_id_defaults_to_pinned_id() {
        assert_eq!(trim_opt(None), None);
        assert_eq!(trim_opt(Some("   ".into())), None);
        assert_eq!(trim_opt(Some(" abc ".into())), Some("abc".into()));
        assert_eq!(resolve_chrome_id(None), DEFAULT_CHROME_ID);
        assert_eq!(resolve_chrome_id(Some("   ".into())), DEFAULT_CHROME_ID);
        assert_eq!(
            resolve_chrome_id(Some(" abcdefghijklmnopabcdefghijklmnop ".into())),
            "abcdefghijklmnopabcdefghijklmnop"
        );
    }
}
