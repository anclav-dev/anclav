//! Settings: the guest image (shown, imported), the
//! connection logs (how long they stay, clearing them), ssh entries for agent
//! apps, and what this build is. Stored in the data directory (`settings.json`).

use std::time::Duration;

use anclav_app::{ConnectionLog, MachineRuntime};
use serde::Serialize;
use tauri::Manager;
use crate::AppHandle;

use crate::Shared;

use crate::agent_ssh;
use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;

const BYTES_PER_MIB: f64 = 1024.0 * 1024.0;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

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
    pub no_autostart: bool,
    pub config_path: String,
    pub include_line: String,
    /// Why the app's path is gone when it quits (`TemporaryPlace::why`), if it is.
    pub temporary_place: Option<&'static str>,
    /// Connections that named a path that no longer works were taken out at start.
    pub integrations_off: bool,
    /// Programs whose connection names such a path in a config anclav does not write.
    pub integrations_by_hand: Vec<&'static str>,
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
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent user settings flags serialized to the UI"
)]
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
    /// Whether the OS is configured to launch `anclav` on login.
    pub launch_at_login: bool,
    /// Automatically download newer local guest images when available.
    pub auto_update_images: bool,
    /// Automatically install newer server parts on ready remote servers.
    pub auto_update_server_parts: bool,
    /// How `anclav` alerts when an agent requests a computer tool.
    pub tool_ask_alert: anclav_store_fs::ToolAskAlert,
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
        launch_at_login: crate::autostart::is_enabled(),
        auto_update_images: s.auto_update_images,
        auto_update_server_parts: s.auto_update_server_parts,
        tool_ask_alert: s.tool_ask_alert,
        ssh: SshView {
            write_config: s.ssh_config && ssh_include.installed().unwrap_or(false),
            no_autostart: s.ssh_no_autostart,
            config_path: shown,
            include_line: ssh_include.line().to_owned(),
            temporary_place: core.temporary.map(crate::core::TemporaryPlace::why),
            integrations_off: core.integrations_off.load(std::sync::atomic::Ordering::Acquire),
            integrations_by_hand: core
                .integrations_by_hand
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        },
        mcp_enabled: s.mcp_enabled,
        mcp_cli_path: core.cli.to_string_lossy().into_owned(),
        privacy: PrivacyView {
            keep_days: s.connection_log_days,
            used_mib,
            file_mib: anclav_store_fs::normalize_log_file_mib(s.connection_log_file_mib),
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
    // Unreadable settings: the default retention, never logs kept on and on.
    let days = core.settings().map_or_else(
        |_| anclav_store_fs::Settings::default().connection_log_days,
        |s| s.connection_log_days,
    );
    let age = Duration::from_secs(u64::from(days) * SECONDS_PER_DAY);
    if let Err(e) = core.logs.prune(age) {
        eprintln!("anclav: old connection logs not removed: {e}");
    }
    crate::recovery::recover_interrupted(core);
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
pub async fn set_log_file_mib(app: AppHandle, file_mib: u32) -> CommandResult<AppSettingsView> {
    if !(anclav_store_fs::MIN_LOG_FILE_MIB..=anclav_store_fs::MAX_LOG_FILE_MIB).contains(&file_mib) {
        return Err(CommandError::failed(format!(
            "log size limit must be between {} and {} MiB per file",
            anclav_store_fs::MIN_LOG_FILE_MIB,
            anclav_store_fs::MAX_LOG_FILE_MIB
        )));
    }
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.connection_log_file_mib = file_mib)?;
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
pub async fn set_ssh_no_autostart(app: AppHandle, on: bool) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.ssh_no_autostart = on)?;
        view(core)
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

#[tauri::command]
pub async fn set_tool_ask_alert(
    app: AppHandle,
    alert: anclav_store_fs::ToolAskAlert,
) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        core.settings.update(|s| s.tool_ask_alert = alert)?;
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
        crate::telemetry::note_milestone(&shared.core, "image_ready");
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
#[path = "settings_tests.rs"]
mod tests;
