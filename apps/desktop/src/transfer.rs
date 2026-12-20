//! Desktop IPC commands and live staged-transfer watcher for Session Transfer v2.
//! Reads staged cookie payloads server-side only; never exposes raw cookie values to the UI.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use anclav_app::{
    BrowserTransferService, NewProfileOptions, SessionTransferRequest, filter_cookies_for_domains,
    inferred_country, snap_timezone,
};
use anclav_domain::{Location, primary_locale_for_country};
use anclav_store_fs::{FsStagedTransferStore, StagedTransferStoreError};
use rand::rng;
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::machines;
use crate::off_main;
use crate::profile_rows::PublishBatch;
use crate::profiles::changed;
use crate::proxy_views::parse_proxy_id;
use crate::transfer_views::{
    CreateFromTransferResultView, PendingTransferSummaryView, PendingTransferView, TransferResultView,
    detail_view, primary_domain_of, profile_snapshot, suggest_profile_name, summary_view,
};
use crate::views;

/// Emitted to the main window when a new staged transfer arrives from the browser extension.
pub const TRANSFER_STAGED_EVENT: &str = "transfer:staged";
/// Emitted to the main window whenever the pending staged-transfer list changes.
pub const TRANSFER_LIST_CHANGED_EVENT: &str = "transfer:list-changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStagedEvent {
    pub id: String,
}

#[derive(Debug, Default)]
struct SyncState {
    initialized: bool,
    known: HashSet<String>,
}

impl SyncState {
    /// Updates known staged transfer IDs and returns `(list_changed, newest_new_id)`.
    fn reconcile(&mut self, summaries: &[PendingTransferSummaryView]) -> (bool, Option<String>) {
        let current_ids: HashSet<String> = summaries.iter().map(|s| s.id.clone()).collect();
        let was_init = self.initialized;
        let newly_arrived = if was_init {
            summaries
                .iter()
                .find(|s| !self.known.contains(&s.id))
                .map(|s| s.id.clone())
        } else {
            None
        };
        let list_changed = !was_init || self.known != current_ids;
        self.initialized = true;
        self.known = current_ids;
        (list_changed, newly_arrived)
    }
}

/// Tracks staged transfers already announced to the UI so kqueue notifies once per arrival.
#[derive(Debug, Default)]
pub struct PendingTransfers {
    state: Mutex<SyncState>,
}

impl PendingTransfers {
    /// Serializes disk scan + diff so concurrent `follow` and IPC worker calls never
    /// re-emit `transfer:staged` for an already-imported or discarded transfer.
    pub fn sync_from_disk(&self, app: &AppHandle, core: &Core, focus_new: bool) {
        let store = store_for(core);
        let (summaries, list_changed, newest_id) = {
            let mut guard = self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let Ok(list) = store.list() else {
                return;
            };
            let summaries: Vec<PendingTransferSummaryView> = list.iter().map(summary_view).collect();
            let (list_changed, newest_id) = guard.reconcile(&summaries);
            (summaries, list_changed, newest_id)
        };

        if list_changed {
            let _ = app.emit_to(crate::window::MAIN, TRANSFER_LIST_CHANGED_EVENT, &summaries);
        }

        if let Some(id) = newest_id {
            if focus_new {
                focus_main_window(app);
            }
            let _ = app.emit_to(
                crate::window::MAIN,
                TRANSFER_STAGED_EVENT,
                TransferStagedEvent { id },
            );
        }
    }
}

fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(crate::window::MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn map_store_error(err: StagedTransferStoreError) -> CommandError {
    match err {
        StagedTransferStoreError::InvalidId => CommandError::new(Code::Missing),
        StagedTransferStoreError::FileTooLarge => {
            CommandError::new(Code::Transfer).with("why", "payloadTooLarge")
        }
        StagedTransferStoreError::Symlink(p) => {
            CommandError::failed(format!("refused symlink: {}", p.display()))
        }
        StagedTransferStoreError::Corrupt => CommandError::failed("corrupt staged transfer"),
        StagedTransferStoreError::KeyUnavailable => {
            CommandError::failed("staged transfer encryption key unavailable")
        }
        StagedTransferStoreError::Io(e) => CommandError::failed(e),
    }
}

fn store_for(core: &Core) -> FsStagedTransferStore {
    FsStagedTransferStore::new(core.layout.pending_transfers(), Arc::clone(&core.vault))
}

#[tauri::command]
pub async fn list_pending_transfers(app: AppHandle) -> CommandResult<Vec<PendingTransferSummaryView>> {
    off_main::run(app, |_, shared| {
        let list = store_for(&shared.core).list().map_err(map_store_error)?;
        Ok(list.iter().map(summary_view).collect())
    })
    .await
}

#[tauri::command]
pub async fn get_pending_transfer(app: AppHandle, id: String) -> CommandResult<PendingTransferView> {
    off_main::run(app, move |_, shared| {
        let staged = store_for(&shared.core)
            .get(&id)
            .map_err(map_store_error)?
            .ok_or_else(|| CommandError::new(Code::Missing))?;
        let profiles = shared.core.profile_service().list()?;
        let mut batch = PublishBatch::load(&shared.core);
        let snapshots = profiles
            .iter()
            .map(|p| profile_snapshot(&shared.core, p, &mut batch))
            .collect();
        Ok(detail_view(&staged, snapshots))
    })
    .await
}

#[tauri::command]
pub async fn discard_pending_transfer(app: AppHandle, id: String) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        store_for(&shared.core).delete(&id).map_err(map_store_error)?;
        shared.pending_transfers.sync_from_disk(app, &shared.core, false);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn apply_pending_transfer(
    app: AppHandle,
    id: String,
    profile_id: String,
    selected_domains: Vec<String>,
    align_fingerprint: bool,
) -> CommandResult<TransferResultView> {
    off_main::run(app, move |app, shared| {
        let pid = views::profile_id(&profile_id)?;
        let store = store_for(&shared.core);
        let staged = store
            .get(&id)
            .map_err(map_store_error)?
            .ok_or_else(|| CommandError::new(Code::Missing))?;
        let cookies = filter_cookies_for_domains(&staged.cookies, &selected_domains);
        if cookies.is_empty() {
            return Err(CommandError::new(Code::Transfer).with("why", "invalidCookie"));
        }
        let profile = shared.core.profile(&profile_id)?;
        let svc = BrowserTransferService::new(shared.core.browser_for(&profile));
        let request = SessionTransferRequest {
            profile_id: pid.clone(),
            url: staged.source_url.clone(),
            cookies,
            hints: Some(staged.hints.clone()),
            align_fingerprint,
        };
        let mut result = svc.transfer(&request, &mut rng())?;
        if let Err(err) = store.delete(&id) {
            let _ = crate::app_log::append(
                &shared.core.layout.app_log(),
                "staged-transfer-delete",
                &err.to_string(),
            );
            result.warnings.push(
                "Could not remove the local staged transfer file automatically; discard it if it remains."
                    .to_owned(),
            );
        }
        shared.pending_transfers.sync_from_disk(app, &shared.core, false);
        changed(app, shared, &pid);
        Ok(TransferResultView::from(result))
    })
    .await
}

#[tauri::command]
pub async fn create_profile_from_transfer(
    app: AppHandle,
    id: String,
    name: Option<String>,
    proxy_id: Option<String>,
    selected_domains: Vec<String>,
) -> CommandResult<CreateFromTransferResultView> {
    off_main::run(app, move |app, shared| {
        let store = store_for(&shared.core);
        let staged = store
            .get(&id)
            .map_err(map_store_error)?
            .ok_or_else(|| CommandError::new(Code::Missing))?;
        let filtered = filter_cookies_for_domains(&staged.cookies, &selected_domains);
        if filtered.is_empty() {
            return Err(CommandError::new(Code::Transfer).with("why", "invalidCookie"));
        }
        let parsed_proxy = proxy_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(parse_proxy_id)
            .transpose()?;

        let svc = shared.core.profile_service();
        let existing = svc.list()?;
        let primary = primary_domain_of(&staged);
        let chosen_name = suggest_profile_name(name.as_deref(), primary.as_deref(), &existing);

        let mut device = svc.draw(&mut rng());
        if let Some(tz) = staged.hints.timezone.as_deref().and_then(snap_timezone) {
            device.timezone = tz;
        }
        if let Some(cc) = inferred_country(&staged.hints)
            && let Some(locale) = primary_locale_for_country(&cc)
        {
            device.locale = locale;
        }
        let resources = svc.new_resources();
        let profile = svc.create_in_folder_with_options(
            &chosen_name,
            device,
            resources,
            Location::Local,
            None,
            NewProfileOptions {
                persona_enabled: true,
                agents_enabled: false,
                vault_enabled: false,
                ..NewProfileOptions::default()
            },
        )?;
        let pid = profile.id.clone();

        let setup_res = (|| -> CommandResult<()> {
            if let Some(ref proxy) = parsed_proxy {
                shared.core.prepare_secrets();
                let _ = svc.set_saved_exit(&pid, proxy, &shared.core.proxies)?;
            }
            let _ = shared.core.browser().set_installed(&pid, true, false)?;
            Ok(())
        })();
        if let Err(err) = setup_res {
            let _ = svc.delete(
                &pid,
                &shared.core.runtime,
                &shared.core.disks,
                &shared.core.keys,
                false,
            );
            return Err(err);
        }
        configure_persona_for_hints(&shared.core, &pid, &staged.hints);
        let _ = store.set_preferred_profile(&id, Some(pid.to_string()));

        changed(app, shared, &pid);
        shared.pending_transfers.sync_from_disk(app, &shared.core, false);
        let start_error = machines::start_background(app, shared, pid.to_string())
            .err()
            .map(|e| e.to_string());

        Ok(CreateFromTransferResultView {
            profile_id: pid.to_string(),
            profile_name: chosen_name,
            transfer_id: id,
            start_error,
        })
    })
    .await
}

fn configure_persona_for_hints(
    core: &Core,
    profile_id: &anclav_domain::ProfileId,
    hints: &anclav_app::DeviceHints,
) {
    use anclav_domain::{BrowserChange, BrowserOs, CORES_MAX, Setting};

    let browser = core.browser();
    let mut r = rng();
    let mut os = BrowserOs::Linux;
    if let Some(target) = anclav_app::snap_os(hints.os.as_deref(), hints.user_agent.as_deref())
        && target != os
        && browser
            .change(profile_id, BrowserChange::Os(Setting::Custom(target)), &mut r)
            .is_ok()
    {
        os = target;
    }
    if let Some(tz) = hints.timezone.as_deref().and_then(snap_timezone) {
        let _ = browser.change(profile_id, BrowserChange::Timezone(Setting::Custom(tz)), &mut r);
    }
    if let Some(langs) = hints.language.as_deref().and_then(anclav_app::snap_language) {
        let _ = browser.change(
            profile_id,
            BrowserChange::Languages(Setting::Custom(langs)),
            &mut r,
        );
    }
    if let Some(screen) = hints.screen.and_then(|s| anclav_app::snap_screen(os, s)) {
        let _ = browser.change(profile_id, BrowserChange::Screen(screen), &mut r);
    }
    if let Some(cores) = hints.cores.filter(|&c| c > 0)
        && let Ok(profile) = core.profile_service().get(profile_id)
    {
        let max = profile.resources.cores.min(CORES_MAX);
        if max > 0 {
            let _ = browser.change(
                profile_id,
                BrowserChange::Cores(Setting::Custom(cores.clamp(1, max))),
                &mut r,
            );
        }
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
