//! The profile's harnesses and providers' keys (ADR 0011): what is installed in the
//! machine, installing, updating and removing, keys or sign-in per harness, and
//! the keys themselves. The same use cases as `anclav harness` and `anclav
//! provider`; a key comes in a command's argument from the page's field and goes
//! straight to the Keychain.

use anclav_app::HarnessView;
use anclav_domain::{
    ApiKey, Credential, EventKind, Harness, PermissionMode, ProfileId, Provider, UpdateCheck,
};
use serde::Serialize;
use crate::AppHandle;

use crate::Shared;
use crate::endpoints::EndpointRow;
use crate::error::{CommandError, CommandResult};
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "flat JSON DTO sent to the desktop UI"
)]
pub struct HarnessRow {
    pub id: &'static str,
    pub title: &'static str,
    /// The version Anclav installs.
    pub version: &'static str,
    pub installed: Option<String>,
    pub outdated: bool,
    /// What the app's catalog says of the installed version (`available`,
    /// `latest`, `unknown`); none when it is not installed.
    pub update: Option<&'static str>,
    /// Whether this harness's current catalog version is cached on the host.
    pub cached: bool,
    /// The providers whose keys it reads (none: it only signs in), and whether
    /// it signs in instead.
    pub providers: Vec<&'static str>,
    pub signs_in: bool,
    /// What signs in to its account in the terminal, optional SSH-safe headless
    /// command, and whether the machine can tell that it did.
    pub login: &'static str,
    pub headless_login: Option<&'static str>,
    pub tells_sign_in: bool,
    /// Default permission mode inside the isolated VM (`ask`, `auto`, `full-access`).
    pub permission_mode: &'static str,
    /// Why the last automatic update of it failed, until it installs.
    pub update_failed: Option<CommandError>,
    /// Whether it can have several accounts in this profile (ADR 0037).
    pub accounts_apart: bool,
    /// Its accounts by the person's names, and the one in use; none while it
    /// has only the one in the tool's own place.
    pub accounts: Option<crate::accounts::AccountSetRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderRow {
    pub id: &'static str,
    pub title: &'static str,
    pub has_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessesView {
    pub harnesses: Vec<HarnessRow>,
    pub providers: Vec<ProviderRow>,
    /// The person's own endpoints (ADR 0016), the one Claude Code uses, and the
    /// names of their own secret variables.
    pub endpoints: Vec<EndpointRow>,
    pub claude_code: Option<String>,
    pub variables: Vec<String>,
}

fn row(v: &HarnessView, update_failed: Option<CommandError>) -> HarnessRow {
    HarnessRow {
        id: v.harness.id(),
        title: v.harness.title(),
        version: v.version,
        installed: v.installed.clone(),
        outdated: v.outdated(),
        update: v
            .installed
            .as_deref()
            .map(|i| update_word(v.harness.update_check(i))),
        cached: v.cached,
        providers: v.providers.iter().map(|p| p.id()).collect(),
        signs_in: v.credential == Credential::SignIn,
        login: v.harness.sign_in().login,
        headless_login: v.harness.sign_in().headless_login,
        tells_sign_in: v.harness.sign_in().token.is_some(),
        permission_mode: v.permission_mode.id(),
        update_failed,
        accounts_apart: v.accounts_apart,
        accounts: v.accounts.as_ref().map(crate::accounts::set_row),
    }
}

fn update_word(check: UpdateCheck) -> &'static str {
    match check {
        UpdateCheck::Available => "available",
        UpdateCheck::Latest => "latest",
        UpdateCheck::Unknown => "unknown",
    }
}

pub(crate) fn view(shared: &Shared, id: &ProfileId) -> CommandResult<HarnessesView> {
    let failed = |v: &HarnessView| shared.harness_updates.get(id.as_str(), v.harness);
    let harnesses = shared
        .core
        .harnesses()
        .list(id)?
        .iter()
        .map(|v| row(v, failed(v)))
        .collect();
    let providers = shared
        .core
        .providers()
        .list(id)?
        .into_iter()
        .map(|(p, has_key)| ProviderRow {
            id: p.id(),
            title: p.title(),
            has_key,
        })
        .collect();
    let (endpoints, claude_code) = crate::endpoints::rows(shared.core.endpoints().list(id)?);
    let variables = shared
        .core
        .providers()
        .variables(id)?
        .into_iter()
        .map(String::from)
        .collect();
    Ok(HarnessesView {
        harnesses,
        providers,
        endpoints,
        claude_code,
        variables,
    })
}

fn harness(id: &str) -> CommandResult<Harness> {
    Harness::from_id(id).ok_or_else(|| CommandError::internal(format!("unknown harness {id}")))
}

fn provider(id: &str) -> CommandResult<Provider> {
    id.parse()
        .map_err(|e: anclav_domain::ProviderError| CommandError::from(e))
}

#[tauri::command]
pub async fn harnesses(app: AppHandle, id: String) -> CommandResult<HarnessesView> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        view(shared, &profile.id)
    })
    .await
}

/// What the page asks of a harness: `install` (also an update), `remove`, `key`
/// or `sign-in`. An install downloads hundreds of megabytes through the exit. A
/// stopped machine is started first, as «Browser» does; an install that could
/// not download is refused before.
#[tauri::command]
pub async fn change_harness(
    app: AppHandle,
    id: String,
    harness: String,
    action: String,
) -> CommandResult<HarnessesView> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let (svc, h) = (shared.core.harnesses(), self::harness(&harness)?);
        if action == "install" {
            svc.can_install(&profile.id, h)?;
        }
        crate::machines::ensure_running(app, shared, &id)?;
        let core = &shared.core;
        match action.as_str() {
            "install" => {
                let had = profile.harnesses.contains_key(&h);
                let done = svc.install(&profile.id, h).inspect_err(|e| {
                    crate::events::harness_failed(app, core, &profile.id, h.title(), e);
                })?;
                let kind = if had {
                    EventKind::HarnessUpdated
                } else {
                    EventKind::HarnessInstalled
                };
                crate::events::harness(app, core, &profile.id, kind, h.title(), Some(done.version));
                crate::telemetry::note_milestone(core, "first_browser_or_agent");
                shared.harness_updates.clear(&id, h);
            }
            "remove" => {
                svc.remove(&profile.id, h)?;
                crate::events::harness(app, core, &profile.id, EventKind::HarnessRemoved, h.title(), None);
            }
            "key" => svc.set_credential(&profile.id, h, Credential::Key)?,
            "sign-in" => svc.set_credential(&profile.id, h, Credential::SignIn)?,
            other => return Err(CommandError::internal(format!("no such change: {other}"))),
        }
        if action == "install" {
            // A new tool needs hosts of its own.
            crate::reach::refresh(app, &profile.id);
        }
        let next = view(shared, &profile.id)?;
        crate::harness_updates::emit_harnesses_updated(app, &profile.id, &next);
        Ok(next)
    })
    .await
}

/// Sets a harness's default permission mode inside this profile's isolated VM.
/// Relinks an installed harness immediately (starting a stopped machine first).
#[tauri::command]
pub async fn set_harness_permission_mode(
    app: AppHandle,
    id: String,
    harness: String,
    mode: String,
) -> CommandResult<HarnessesView> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&id)?;
        let h = self::harness(&harness)?;
        let parsed: PermissionMode = mode
            .parse()
            .map_err(|e: anclav_domain::PermissionModeError| CommandError::internal(e.to_string()))?;
        if profile.harnesses.contains_key(&h) {
            crate::machines::ensure_running(app, shared, &id)?;
        }
        shared
            .core
            .harnesses()
            .set_permission_mode(&profile.id, h, parsed)?;
        view(shared, &profile.id)
    })
    .await
}

/// Keeps a provider's key (`key` given) or forgets it (`None`).
#[tauri::command]
pub async fn set_provider_key(
    app: AppHandle,
    id: String,
    provider: String,
    key: Option<String>,
) -> CommandResult<HarnessesView> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let p = self::provider(&provider)?;
        let svc = shared.core.providers();
        match key {
            Some(k) => {
                let key = ApiKey::try_from(k.trim().to_owned())?;
                svc.set(&profile.id, p, key)?;
            }
            None => {
                svc.remove(&profile.id, p)?;
            }
        }
        view(shared, &profile.id)
    })
    .await
}
