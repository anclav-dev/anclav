//! Settings: the guest image (shown, imported), the
//! connection logs (how long they stay, clearing them), ssh entries for agent
//! apps, and what this build is. Stored in the data directory (`settings.json`).

use std::time::Duration;

use anclav_app::{ConnectionLog, MachineRuntime};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::Shared;

use crate::agent_ssh;
use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;

const BYTES_PER_MIB: f64 = 1024.0 * 1024.0;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
/// What the network's log rotation keeps per file (`anclav_net` `ROTATE_AT`).
const LOG_FILE_MIB: u32 = 5;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    pub id: String,
    pub kernel: String,
    pub built: String,
    pub size_mib: u64,
    /// Built for another version of Anclav: machines do not start from it.
    pub outdated: bool,
    /// Camoufox tag recorded in the image manifest, or the build's pinned tag.
    pub browser_version: String,
    /// Whether the current guest image includes `browser.img`.
    pub has_browser: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshView {
    pub write_config: bool,
    pub config_path: String,
    pub include_line: String,
    pub app_translocated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyView {
    pub keep_days: u32,
    pub used_mib: f64,
    pub file_mib: u32,
    pub strip_upload_metadata: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutView {
    pub version: &'static str,
    pub build: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsView {
    pub image: Option<ImageView>,
    /// Active Camoufox version: installed local override if present, else the
    /// guest image's recorded tag, else the build's pinned tag.
    pub current_browser_version: String,
    pub old_images: crate::old_images::OldImagesView,
    pub harness_cache: crate::harness_cache::HarnessCacheView,
    pub idle: crate::idle_settings::IdleView,
    /// Harnesses the catalog has newer are updated after a machine starts.
    pub update_harnesses: bool,
    /// The app's icon in the menu bar.
    pub menu_bar_icon: bool,
    pub ssh: SshView,
    pub mcp_enabled: bool,
    pub mcp_cli_path: String,
    pub privacy: PrivacyView,
    pub about: AboutView,
}

fn image_view(core: &Core, override_tag: Option<&str>) -> CommandResult<Option<ImageView>> {
    let protocol = core.runtime.guest_protocol();
    Ok(core.images.current_info()?.map(|i| {
        let base_tag = anclav_app::base_camoufox_tag(i.manifest.browser_version.as_deref());
        let active_override = override_tag.filter(|ov| anclav_app::override_beats_image(ov, base_tag));
        ImageView {
            outdated: !i.fits(protocol),
            kernel: format!("Linux {}", i.manifest.kernel_release),
            built: i.manifest.built_at,
            size_mib: i.rootfs_bytes >> 20,
            id: i.id,
            browser_version: active_override.unwrap_or(base_tag).to_owned(),
            has_browser: i.has_browser_layer,
        }
    }))
}

pub fn view(core: &Core) -> CommandResult<AppSettingsView> {
    let s = core.settings()?;
    let config = anclav_ssh::IncludeLine::user_config();
    let home = std::env::var("HOME").unwrap_or_default();
    let shown = config.to_string_lossy().replacen(&home, "~", 1);
    #[allow(clippy::cast_precision_loss, reason = "megabytes for a label")]
    let used_mib = core.logs.size_bytes()? as f64 / BYTES_PER_MIB;
    let override_tag = anclav_store_fs::installed_browser_override(&core.layout)?.map(|o| o.tag);
    let image = image_view(core, override_tag.as_deref())?;
    let current_browser_version = match &image {
        Some(i) => i.browser_version.clone(),
        None => override_tag
            .filter(|ov| anclav_app::override_beats_image(ov, anclav_app::PINNED_CAMOUFOX_TAG))
            .unwrap_or_else(|| anclav_app::PINNED_CAMOUFOX_TAG.to_owned()),
    };
    let ssh_include = agent_ssh::include(core)?;
    Ok(AppSettingsView {
        image,
        current_browser_version,
        old_images: crate::old_images::old_images(core)?,
        harness_cache: crate::harness_cache::harness_cache_view(core)?,
        idle: crate::idle_settings::idle_view(&s.idle),
        update_harnesses: s.update_harnesses,
        menu_bar_icon: s.menu_bar_icon,
        ssh: SshView {
            write_config: s.ssh_config && ssh_include.installed().unwrap_or(false),
            config_path: shown,
            include_line: ssh_include.line().to_owned(),
            app_translocated: core.app_translocated,
        },
        mcp_enabled: s.mcp_enabled,
        mcp_cli_path: core.cli.to_string_lossy().into_owned(),
        privacy: PrivacyView {
            keep_days: s.connection_log_days,
            used_mib,
            file_mib: LOG_FILE_MIB,
            strip_upload_metadata: s.strip_upload_metadata,
        },
        about: AboutView {
            version: env!("CARGO_PKG_VERSION"),
            build: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
        },
    })
}

#[tauri::command]
pub async fn app_settings(app: AppHandle) -> CommandResult<AppSettingsView> {
    off_main::run(app, |_, shared| view(&shared.core)).await
}

/// Removes logs older than the setting and prunes expired disposable VMs;
/// run at start, hourly, and when the log retention setting changes.
pub fn prune_logs(core: &Core) {
    if let Ok(s) = core.settings() {
        let age = Duration::from_secs(u64::from(s.connection_log_days) * SECONDS_PER_DAY);
        if let Err(e) = core.logs.prune(age) {
            eprintln!("anclav: old connection logs not removed: {e}");
        }
    }
    match core.profile_service().prune_expired_ephemeral_now(
        &core.runtime,
        &core.disks,
        &core.keys,
        core.local_crypt.as_ref(),
    ) {
        Ok(report) if !report.pruned.is_empty() => agent_ssh::refresh(core),
        Ok(_) => {}
        Err(e) => eprintln!("anclav: expired disposable VMs not pruned: {e}"),
    }
}

/// [`prune_logs`] at the app's start, off the main thread so the main window
/// opens without waiting on log directory scans.
pub fn prune_logs_soon(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("prune logs".into())
        .spawn(move || prune_logs(&app.state::<Shared>().core));
}

#[tauri::command]
pub async fn set_log_days(app: AppHandle, days: u32) -> CommandResult<AppSettingsView> {
    if days == 0 {
        return Err(CommandError::new(Code::LogDays));
    }
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.connection_log_days = days)?;
        prune_logs(core);
        view(core)
    })
    .await
}

#[tauri::command]
pub async fn clear_logs(app: AppHandle) -> CommandResult<AppSettingsView> {
    off_main::run(app, |_, shared| {
        shared.core.logs.clear()?;
        view(&shared.core)
    })
    .await
}

#[tauri::command]
pub async fn set_strip_upload_metadata(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.strip_upload_metadata = on)?;
        view(core)
    })
    .await
}

#[tauri::command]
pub async fn set_ssh_config(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        agent_ssh::set(&shared.core, on)?;
        view(&shared.core)
    })
    .await
}

#[tauri::command]
pub async fn set_mcp_enabled(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.mcp_enabled = on)?;
        view(core)
    })
    .await
}

/// Removes a locally installed Camoufox override when the current guest image
/// already ships the same or a newer Camoufox version. Best-effort: never fails
/// an image import, logging any error to `app.log`.
pub(crate) fn prune_stale_browser_override(core: &Core) {
    let Ok(Some(installed)) = anclav_store_fs::installed_browser_override(&core.layout) else {
        return;
    };
    let recorded = core
        .images
        .current_info()
        .ok()
        .flatten()
        .and_then(|i| i.manifest.browser_version);
    let base_tag = anclav_app::base_camoufox_tag(recorded.as_deref());
    if !anclav_app::override_beats_image(&installed.tag, base_tag)
        && let Err(e) = anclav_store_fs::remove_browser_override(&core.layout)
    {
        let _ = crate::app_log::append(
            &core.layout.app_log(),
            "remove stale Camoufox override",
            &e.to_string(),
        );
    }
}

/// Asks for a built image's folder (image/builder's output) and imports it, as
/// `anclav image-import` does. `None`: the person closed the panel.
#[tauri::command]
pub async fn import_image(app: AppHandle) -> CommandResult<Option<AppSettingsView>> {
    let Some(dir) = dialogs::pick_folder(&app, "Guest image folder").await else {
        return Ok(None);
    };
    off_main::run(app, move |app, shared| {
        shared.core.images.import(&dir)?;
        crate::old_images::tidy(&shared.core);
        prune_stale_browser_override(&shared.core);
        // Running machines now boot from an older image than the current one:
        // the lists say so at once.
        shared.machines.publish(app, &shared.core, &Scope::All);
        view(&shared.core).map(Some)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};
    use anclav_store_fs::{ImageManifest, Layout, ProgramDirs, Vault};

    use super::*;

    fn import_image_with_browser(core: &Core, built_at: &str, browser_version: &str) {
        let dir = tempfile::tempdir().unwrap();
        for f in IMAGE_FILES {
            fs::write(dir.path().join(f), f).unwrap();
        }
        fs::write(dir.path().join(IMAGE_BROWSER_LAYER), "browser").unwrap();
        let manifest = ImageManifest {
            os: "Debian".into(),
            kernel_release: "6.12.48".into(),
            kernel_format: "raw".into(),
            root_partition: 1,
            base_fs_uuid: "u1".into(),
            base_part_uuid: "u2".into(),
            built_at: built_at.into(),
            packages: 10,
            guest_protocol: Some(core.runtime.guest_protocol()),
            browser_version: Some(browser_version.into()),
        };
        fs::write(
            dir.path().join(IMAGE_MANIFEST),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        core.images.import(dir.path()).unwrap();
    }

    fn install_override(layout: &Layout, tag: &str) {
        let staged = anclav_store_fs::browser_override_staging_zip(layout).unwrap();
        let bytes = b"PK\x03\x04camoufox-test-archive";
        fs::write(&staged, bytes).unwrap();
        anclav_store_fs::install_browser_override(layout, &staged, tag, &"a".repeat(64), bytes.len() as u64)
            .unwrap();
    }

    #[test]
    fn older_override_never_shadows_newer_image_and_prune_removes_stale_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let core = Core::new(layout.clone(), vault, PathBuf::new(), PathBuf::new());

        import_image_with_browser(&core, "2026-12-12T03:00:00Z", "v159.0-beta.45");
        install_override(&layout, "v159.0-beta.44");

        // Older override must never shadow the newer image in settings::view.
        let shown = view(&core).unwrap();
        assert_eq!(shown.current_browser_version, "v159.0-beta.45");
        assert_eq!(shown.image.unwrap().browser_version, "v159.0-beta.45");

        // Pruning removes the stale older override.
        prune_stale_browser_override(&core);
        assert_eq!(
            anclav_store_fs::installed_browser_override(&layout).unwrap(),
            None
        );

        // Equal override is also pruned.
        install_override(&layout, "v159.0-beta.45");
        prune_stale_browser_override(&core);
        assert_eq!(
            anclav_store_fs::installed_browser_override(&layout).unwrap(),
            None
        );

        // Strictly newer override IS active and is preserved by prune.
        install_override(&layout, "v159.0-beta.46");
        let shown = view(&core).unwrap();
        assert_eq!(shown.current_browser_version, "v159.0-beta.46");
        assert_eq!(shown.image.unwrap().browser_version, "v159.0-beta.46");
        prune_stale_browser_override(&core);
        assert_eq!(
            anclav_store_fs::installed_browser_override(&layout)
                .unwrap()
                .map(|o| o.tag),
            Some("v159.0-beta.46".into())
        );
    }

    #[test]
    fn mcp_settings_defaults_off_and_reports_cli_path() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let cli = PathBuf::from("/Applications/anclav.app/Contents/MacOS/anclav");
        let core = Core::new(layout, vault, PathBuf::new(), cli);

        let before = view(&core).unwrap();
        assert!(!before.mcp_enabled);
        assert_eq!(
            before.mcp_cli_path,
            "/Applications/anclav.app/Contents/MacOS/anclav"
        );

        core.settings.update(|s| s.mcp_enabled = true).unwrap();
        let after = view(&core).unwrap();
        assert!(after.mcp_enabled);
        assert!(!after.ssh.app_translocated);

        let dir2 = tempfile::tempdir().unwrap();
        let layout2 = Layout::new(dir2.path());
        let vault2 = Vault::for_tests(&layout2, ProgramDirs::only(Vec::new()));
        let translocated = PathBuf::from(
            "/private/var/folders/xx/yy/T/AppTranslocation/12345/d/anclav.app/Contents/MacOS/anclav",
        );
        let core2 = Core::new(layout2, vault2, PathBuf::new(), translocated);
        assert!(view(&core2).unwrap().ssh.app_translocated);
    }
}
