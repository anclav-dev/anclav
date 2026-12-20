//! The profile page's «Browser» tab (ADR 0013): the browser's settings as they
//! are and what they resolve to on the machine, one change at a time, and its
//! data: cookies from and to a file the person picks, data cleared. The same use
//! cases as `anclav browser-set` and `anclav browser cookies`. Cookies cross
//! here in memory only; an export is written readable by the person alone.

use std::path::PathBuf;

use anclav_app::{BrowserStatus, FontsService, MachineRuntime, RuntimeStatus};
use anclav_domain::{
    BrowserChange, BrowserFinding, BrowserPersona, ClearKind, CookieFormat, EventKind, FontGroups,
    FontStatus, FontSystem, MEDIA_MAX, MachineEvent, ProfileId, PublicExit, screens_of, webgl_pairs,
};
use serde::Serialize;
use serde_json::Value;
use crate::AppHandle;

use crate::Shared;
use crate::dialogs;
use crate::error::CommandResult;
use crate::off_main;
use crate::profiles::{changed, detail};
use crate::views::ProfileDetail;

/// The tab's state: the settings, what «Auto» and the choices come to on the
/// machine, what is unusual or refused, and the choices offered.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSettingsView {
    pub settings: BrowserPersona,
    pub resolved: Resolved,
    pub findings: Vec<BrowserFinding>,
    /// The browser runs with settings from before a change: it applies at its
    /// next start.
    pub stale: bool,
    pub machine_running: bool,
    pub browser_running: bool,
    pub choices: Choices,
    /// Windows or macOS: what the person's fonts of it hold, taken or not.
    pub fonts: Option<FontStatus>,
}

/// The values a row shows beside «Auto».
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub languages: Value,
    pub timezone: Value,
    pub cores: Value,
    pub fonts: usize,
    pub mics: Value,
    pub cams: Value,
    pub speakers: Value,
    /// The renderer the browser names; none: its own (software, on Linux).
    pub webgl: Value,
    pub voices: usize,
    /// Public IPv4/IPv6 passed to WebRTC when on Auto and exit is known.
    pub webrtc_ip: Value,
    /// Auto-derived geolocation coordinates (when Auto + `auto_geo` + exit country).
    pub geo_lat: Value,
    pub geo_lon: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebGlPairChoice {
    pub vendor: &'static str,
    pub renderer: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// The screens of the system the browser claims.
    pub screens: Vec<(u16, u16)>,
    pub font_groups: Vec<&'static str>,
    /// Valid recorded WebGL pairs for the chosen OS.
    pub webgl_pairs: Vec<WebGlPairChoice>,
    pub machine_cores: u8,
    pub media_max: u8,
}

pub(crate) fn view(shared: &Shared, id: &ProfileId) -> CommandResult<BrowserSettingsView> {
    let core = &shared.core;
    let svc = core.browser();
    let (profile, settings) = svc.persona(id, &mut rand::rng())?;
    if !profile.location.is_local() {
        core.prepare_secrets();
    }
    let status = core.runtime.status(&profile.id)?;
    let machine_running = matches!(status, RuntimeStatus::Running { .. });
    let browser_running = matches!(
        status,
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Running { .. }),
            ..
        }
    );
    let exit = if machine_running && !matches!(profile.exit, PublicExit::None) {
        core.runtime.exit_address(&profile.id, false).ok().flatten()
    } else {
        None
    };
    let r = settings.resolve(&profile.device, &profile.resources, exit.as_ref());
    let key = |k: &str| r.config.get(k).cloned().unwrap_or(Value::Null);
    let os = settings.os();
    // Host font disks stay on this computer (ADR 0019): never offered for remote profiles.
    let fonts = profile
        .location
        .is_local()
        .then(|| os.fonts())
        .flatten()
        .map(|system| FontsService::new(&core.disks).status(system))
        .transpose()?;
    Ok(BrowserSettingsView {
        fonts,
        resolved: Resolved {
            languages: key("navigator.languages"),
            timezone: key("timezone"),
            cores: key("navigator.hardwareConcurrency"),
            fonts: r
                .config
                .get("fonts")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            // Without PulseAudio's monitor sources: the devices as a person counts them.
            mics: Value::from(settings.media().custom().map_or(1, |m| m.counts().0)),
            cams: key("mediaDevices:webcams"),
            speakers: key("mediaDevices:speakers"),
            webgl: key("webGl:renderer"),
            voices: r
                .config
                .get("voices")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            webrtc_ip: r
                .config
                .get("webrtc:ipv4")
                .or_else(|| r.config.get("webrtc:ipv6"))
                .cloned()
                .unwrap_or(Value::Null),
            geo_lat: key("geolocation:latitude"),
            geo_lon: key("geolocation:longitude"),
        },
        findings: r.findings,
        settings,
        stale: svc.changed_since_start(&profile.id)?,
        machine_running,
        browser_running,
        choices: Choices {
            screens: screens_of(os).into_iter().map(|(w, h, _)| (w, h)).collect(),
            font_groups: FontGroups::of(os).collect(),
            webgl_pairs: webgl_pairs(os)
                .map(|(vendor, renderer)| WebGlPairChoice { vendor, renderer })
                .collect(),
            machine_cores: profile.resources.cores,
            media_max: MEDIA_MAX,
        },
    })
}

#[tauri::command]
pub async fn browser_settings(app: AppHandle, id: String) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |_, shared| view(shared, &shared.core.profile(&id)?.id)).await
}

/// Installs the browser or removes it (ADR 0018); a removal deletes its data in
/// the machine with `forget_data`. The machine gets or loses it at its next start.
#[tauri::command]
pub async fn set_browser_installed(
    app: AppHandle,
    id: String,
    on: bool,
    forget_data: bool,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core
            .browser_for(&profile)
            .set_installed(&profile.id, on, forget_data)?;
        let kind = if on {
            EventKind::BrowserInstalled
        } else {
            EventKind::BrowserRemoved
        };
        crate::events::record(app, core, &profile.id, MachineEvent::new(kind));
        changed(app, shared, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// One setting changed; refused (with why) when the machine cannot back it.
#[tauri::command]
pub async fn change_browser(
    app: AppHandle,
    id: String,
    change: BrowserChange,
) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core
            .browser_for(&profile)
            .change(&profile.id, change, &mut rand::rng())?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

/// Another device for the sites, every choice kept.
#[tauri::command]
pub async fn new_fingerprint(app: AppHandle, id: String) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core
            .browser_for(&profile)
            .new_fingerprint(&profile.id, &mut rand::rng())?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

/// Resets browser identity & place overrides to Auto and aligns device timezone
/// and locale with the exit country when `align_exit` is true.
#[tauri::command]
pub async fn match_browser_device(
    app: AppHandle,
    id: String,
    align_exit: bool,
) -> CommandResult<BrowserSettingsView> {
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let profile = core
            .browser_for(&profile)
            .match_device(&profile.id, align_exit, &mut rand::rng())?;
        changed(app, shared, &profile.id);
        view(shared, &profile.id)
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakenFontsView {
    /// No font of the system was there; nothing changed.
    pub none_found: bool,
    pub view: BrowserSettingsView,
}

/// Takes the fonts of the system the browser claims from the person's own:
/// this computer's for macOS, a folder they pick for Windows (`title` on its
/// panel). `None`: they closed the panel.
#[tauri::command]
pub async fn take_browser_fonts(
    app: AppHandle,
    id: String,
    system: FontSystem,
    title: String,
) -> CommandResult<Option<TakenFontsView>> {
    // Reject server profiles before opening any native OS folder picker.
    let check_id = id.clone();
    off_main::run(app.clone(), move |_, shared| {
        let profile = shared.core.profile(&check_id)?;
        if !profile.location.is_local() {
            return Err(anclav_app::AppError::OnServer(profile.id).into());
        }
        Ok(())
    })
    .await?;
    let from: Vec<PathBuf> = match system {
        FontSystem::MacOs => anclav_store_fs::MAC_FONT_FOLDERS.map(PathBuf::from).to_vec(),
        FontSystem::Windows => match dialogs::pick_folder(&app, &title).await {
            Some(folder) => vec![folder],
            None => return Ok(None),
        },
    };
    off_main::run(app, move |app, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        if !profile.location.is_local() {
            return Err(anclav_app::AppError::OnServer(profile.id).into());
        }
        let taken = FontsService::new(&core.disks).take(system, &from)?;
        // Machines that claim the system start with them next time.
        changed(app, shared, &profile.id);
        Ok(Some(TakenFontsView {
            none_found: taken.is_none(),
            view: view(shared, &profile.id)?,
        }))
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedView {
    pub cookies: u32,
    pub dropped: usize,
}

/// Asks for a cookie file and adds its cookies to the browser's. `None`: the
/// person closed the panel.
#[tauri::command]
pub async fn import_cookies(
    app: AppHandle,
    id: String,
    title: String,
) -> CommandResult<Option<ImportedView>> {
    let Some(path) = dialogs::pick_file(&app, &title, &["json", "txt"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let text = std::fs::read_to_string(&path)?;
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let done = core.browser_for(&profile).import_cookies(&profile.id, &text)?;
        Ok(Some(ImportedView {
            cookies: done.cookies,
            dropped: done.dropped,
        }))
    })
    .await
}

/// Asks where to save the browser's cookies and writes them there, readable by
/// the person alone; how many. `None`: the person closed the panel.
#[tauri::command]
pub async fn export_cookies(
    app: AppHandle,
    id: String,
    format: CookieFormat,
    title: String,
) -> CommandResult<Option<usize>> {
    let (name, ext) = match format {
        CookieFormat::Json => ("cookies.json", "json"),
        CookieFormat::Netscape => ("cookies.txt", "txt"),
    };
    let Some(path) = dialogs::save_file(&app, &title, name, &[ext]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        let out = core.browser_for(&profile).export_cookies(&profile.id, format)?;
        anclav_store_fs::write_private_text(&path, &out.text)?;
        Ok(Some(out.cookies))
    })
    .await
}

#[tauri::command]
pub async fn clear_browser_data(
    app: AppHandle,
    id: String,
    kinds: Vec<ClearKind>,
    close_browser_if_open: Option<bool>,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let core = &shared.core;
        let profile = core.profile(&id)?;
        core.browser_for(&profile).clear_data_with_close(
            &profile.id,
            &kinds,
            close_browser_if_open.unwrap_or(false),
        )?;
        Ok(())
    })
    .await
}
