//! Shared proxy library commands: list, save/edit, delete (with safe detach),
//! bind to a profile, bulk parse/check/import, and streamed reachability checks.

use std::collections::{HashMap, HashSet};

use crate::AppHandle;
use anclav_app::{AppError, BulkImportItem, SaveProxyInput};
use anclav_domain::{
    Credentials, Exit, Proxy, ProxyId, ProxyKey, ProxyKind, ProxyLine, ProxyNames, PublicExit,
};
use anclav_reach::ThroughExit;
use rand::rng;
use tauri::Emitter;

use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::profiles::{changed, detail};
use crate::proxy_views::{
    BulkEntryView, BulkImportResultView, BulkInvalidView, BulkParseView, ProbeProxyProtocolView,
    ProxyCheckEvent, ProxyCheckInput, ProxyCheckView, SaveProxyCommandInput, SavedProxyView, entry_key,
    kind_str, parse_endpoint, parse_kind, parse_proxy_id, saved_view,
};
use crate::views::{self, ProfileDetail};

/// Tauri event streamed as each proxy finishes its check.
const PROXY_CHECK_EVENT: &str = "proxy-check";

#[tauri::command]
pub async fn list_proxies(app: AppHandle) -> CommandResult<Vec<SavedProxyView>> {
    off_main::run(app, |_, shared| {
        let proxies = shared.core.proxy_library().list()?;
        let profiles = shared.core.profile_service().list()?;
        Ok(proxies.iter().map(|p| saved_view(p, &profiles)).collect())
    })
    .await
}

#[tauri::command]
pub async fn save_proxy(app: AppHandle, input: SaveProxyCommandInput) -> CommandResult<SavedProxyView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let kind = parse_kind(&input.kind)?;
        let (host, port) = parse_endpoint(&input.endpoint)?;
        let names = match input.names.as_deref() {
            Some("host") => ProxyNames::Host,
            _ => ProxyNames::Proxy,
        };
        let req = SaveProxyInput {
            name: input.name,
            kind,
            host,
            port,
            user: input.user,
            password: input.password,
            names,
            last_check: None,
        };
        let lib = shared.core.proxy_library();
        let saved = match input.id {
            Some(id) => lib.update(&parse_proxy_id(&id)?, req)?,
            None => lib.save_or_find(req, &mut rng())?.0,
        };
        let profiles = shared.core.profile_service().list()?;
        notify_updated_proxies(app, shared, &profiles, std::slice::from_ref(&saved.id));
        Ok(saved_view(&saved, &profiles))
    })
    .await
}

#[tauri::command]
pub async fn delete_proxy(app: AppHandle, id: String, detach: bool) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let id = parse_proxy_id(&id)?;
        let lib = shared.core.proxy_library();
        let affected: Vec<String> = lib
            .referencing_profiles(&id)?
            .into_iter()
            .map(|p| p.id.to_string())
            .collect();
        lib.delete(&id, detach)?;
        if !affected.is_empty() {
            shared.machines.publish(app, &shared.core, &Scope::Only(affected));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn bind_saved_proxy(
    app: AppHandle,
    profile_id: String,
    proxy_id: String,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let profile_id = views::profile_id(&profile_id)?;
        let proxy_id = parse_proxy_id(&proxy_id)?;
        let svc = shared.core.profile_service();
        let prev = svc.get(&profile_id)?;
        let saved = crate::ssh_exit::snapshot_ssh_exit(&shared.core, &prev);
        let profile = svc.set_saved_exit(&profile_id, &proxy_id, &shared.core.proxies)?;
        let _ = shared.core.servers().retire_exit_key(&saved, &Exit::None);
        changed(app, shared, &profile.id);
        crate::events::exit_changed(app, &shared.core, &profile);
        crate::reach::refresh(app, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Checks saved proxies through the entry hop (ADR 0029): `profile_id`'s effective
/// one when the check is for a profile's exit, else that of a profile using the
/// proxy, else the global default.
#[tauri::command]
pub async fn check_proxies(
    app: AppHandle,
    ids: Vec<String>,
    profile_id: Option<String>,
) -> CommandResult<Vec<SavedProxyView>> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let parsed: Vec<ProxyId> = ids.iter().map(|s| parse_proxy_id(s)).collect::<Result<_, _>>()?;
        let mut route = shared.core.check_route()?;
        route.profile = profile_id.as_deref().map(views::profile_id).transpose()?;
        let updated =
            shared
                .core
                .proxy_library()
                .check_saved(&parsed, &route, &ThroughExit, &mut |id, check| {
                    let _ = app.emit_to(
                        crate::window::MAIN,
                        PROXY_CHECK_EVENT,
                        ProxyCheckEvent {
                            run_id: None,
                            id: id.to_string(),
                            check: ProxyCheckView::from(&check),
                        },
                    );
                })?;
        let profiles = shared.core.profile_service().list()?;
        Ok(updated.iter().map(|p| saved_view(p, &profiles)).collect())
    })
    .await
}

#[tauri::command]
pub async fn parse_proxy_list(
    app: AppHandle,
    text: String,
    default_kind: String,
) -> CommandResult<BulkParseView> {
    off_main::run(app, move |_, shared| {
        let kind = parse_kind(&default_kind)?;
        let parsed = ProxyLine::parse_many(&text, kind);
        let existing: HashSet<ProxyKey> = shared
            .core
            .proxy_library()
            .list()?
            .into_iter()
            .map(|p| p.key())
            .collect();
        let mut existing_duplicates = 0usize;
        let entries = parsed
            .entries
            .into_iter()
            .map(|e| {
                let already_saved = existing.contains(&e.key());
                if already_saved {
                    existing_duplicates += 1;
                }
                let endpoint = e.parsed.endpoint();
                BulkEntryView {
                    key: entry_key(e.kind, &e.parsed.host, e.parsed.port, e.parsed.user.as_deref()),
                    line_number: e.line_number,
                    kind: kind_str(e.kind),
                    endpoint,
                    user: e.parsed.user,
                    has_password: e.parsed.password.is_some(),
                    already_saved,
                }
            })
            .collect();
        let invalid = parsed
            .invalid
            .into_iter()
            .map(|inv| BulkInvalidView {
                line_number: inv.line_number,
                error: CommandError::from(inv.error),
            })
            .collect();
        Ok(BulkParseView {
            entries,
            duplicates: parsed.duplicates,
            existing_duplicates,
            invalid,
            truncated: parsed.truncated,
        })
    })
    .await
}

#[tauri::command]
pub async fn check_proxy_list(
    app: AppHandle,
    text: String,
    default_kind: String,
    run_id: Option<u32>,
) -> CommandResult<Vec<ProxyCheckEvent>> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let kind = parse_kind(&default_kind)?;
        let library = shared.core.proxy_library();
        // A line that is a saved proxy goes through its users' hop (ADR 0029).
        let saved: HashMap<ProxyKey, ProxyId> =
            library.list()?.into_iter().map(|p| (p.key(), p.id)).collect();
        let parsed = ProxyLine::parse_many(&text, kind);
        let mut targets = Vec::with_capacity(parsed.entries.len());
        for entry in parsed.entries {
            let known = saved.get(&entry.key()).cloned();
            let key = entry_key(
                entry.kind,
                &entry.parsed.host,
                entry.parsed.port,
                entry.parsed.user.as_deref(),
            );
            let auth = match (entry.parsed.user, entry.parsed.password) {
                (Some(user), Some(password)) => Some(Credentials { user, password }),
                _ => None,
            };
            if let Ok(proxy) = Proxy::new(&entry.parsed.host, entry.parsed.port, auth) {
                let exit = match entry.kind {
                    ProxyKind::Http => Exit::Http(proxy),
                    ProxyKind::Socks5 => Exit::Socks5(proxy),
                };
                targets.push((key, known, exit));
            }
        }
        let results = library.check_list(
            targets,
            &shared.core.check_route()?,
            &ThroughExit,
            &mut |id, check| {
                let _ = app.emit_to(
                    crate::window::MAIN,
                    PROXY_CHECK_EVENT,
                    ProxyCheckEvent {
                        run_id,
                        id,
                        check: ProxyCheckView::from(&check),
                    },
                );
            },
        )?;
        Ok(results
            .into_iter()
            .map(|(id, check)| ProxyCheckEvent {
                run_id,
                id,
                check: ProxyCheckView::from(&check),
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn import_proxy_list(
    app: AppHandle,
    text: String,
    default_kind: String,
    only_keys: Option<Vec<String>>,
    checks: Option<HashMap<String, ProxyCheckInput>>,
    replace_passwords: Option<bool>,
) -> CommandResult<BulkImportResultView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let kind = parse_kind(&default_kind)?;
        let parsed = ProxyLine::parse_many(&text, kind);
        let filter: Option<HashSet<String>> = only_keys.map(|v| v.into_iter().collect());
        let mut checks = checks.unwrap_or_default();
        let mut items = Vec::new();
        for entry in parsed.entries {
            let key = entry_key(
                entry.kind,
                &entry.parsed.host,
                entry.parsed.port,
                entry.parsed.user.as_deref(),
            );
            if filter.as_ref().is_some_and(|set| !set.contains(&key)) {
                continue;
            }
            if entry.parsed.user.is_some() && entry.parsed.password.is_none() {
                continue;
            }
            items.push(BulkImportItem {
                name: None,
                kind: entry.kind,
                host: entry.parsed.host,
                port: entry.parsed.port,
                user: entry.parsed.user,
                password: entry.parsed.password,
                last_check: checks.remove(&key).map(ProxyCheckInput::into_domain),
            });
        }
        let report =
            shared
                .core
                .proxy_library()
                .import_list(items, replace_passwords.unwrap_or(false), &mut rng())?;
        let profiles = shared.core.profile_service().list()?;
        let updated_ids: Vec<ProxyId> = report.updated.iter().map(|p| p.id.clone()).collect();
        notify_updated_proxies(app, shared, &profiles, &updated_ids);
        Ok(BulkImportResultView {
            updated: report.updated.iter().map(|p| saved_view(p, &profiles)).collect(),
            added: report.added.iter().map(|p| saved_view(p, &profiles)).collect(),
            skipped_duplicates: report.skipped_duplicates,
        })
    })
    .await
}

fn notify_updated_proxies(
    app: &AppHandle,
    shared: &crate::Shared,
    profiles: &[anclav_domain::Profile],
    proxy_ids: &[ProxyId],
) {
    if proxy_ids.is_empty() {
        return;
    }
    let affected_profiles: Vec<_> = profiles
        .iter()
        .filter(|p| matches!(&p.exit, PublicExit::Saved { id } if proxy_ids.contains(id)))
        .collect();
    if affected_profiles.is_empty() {
        return;
    }
    let affected: Vec<String> = affected_profiles.iter().map(|p| p.id.to_string()).collect();
    shared.machines.publish(app, &shared.core, &Scope::Only(affected));
    for profile in affected_profiles {
        crate::reach::refresh(app, &profile.id);
    }
}

/// Probes whether a pasted proxy line speaks SOCKS5 or HTTP CONNECT strictly
/// through the effective entry hop (fail-closed, zero credentials sent).
/// An explicit `http://` / `socks5://` scheme always wins with zero network traffic.
#[tauri::command]
pub async fn probe_proxy_protocol(
    app: AppHandle,
    line: String,
    profile_id: Option<String>,
) -> CommandResult<ProbeProxyProtocolView> {
    let parsed = ProxyLine::parse(&line)?;
    if let Some(kind) = parsed.kind {
        return Ok(ProbeProxyProtocolView {
            result: kind_str(kind),
            why: None,
            from_scheme: true,
        });
    }
    let host = parsed.host;
    let port = parsed.port;
    let has_auth = parsed.user.is_some();
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let mut route = shared.core.check_route()?;
        route.profile = profile_id.as_deref().map(views::profile_id).transpose()?;
        let boot_entry = match anclav_app::check_entry(&route, &shared.core.profiles, &*shared.core.vault) {
            Ok(entry) => entry,
            Err(AppError::Adapter {
                step: "resolve SSH entry hop",
                ..
            }) => {
                return Ok(ProbeProxyProtocolView {
                    result: "entryDown",
                    why: Some("entrySshDown".to_owned()),
                    from_scheme: false,
                });
            }
            Err(e) => return Err(e.into()),
        };
        let outcome = anclav_reach::probe_proxy_protocol(&boot_entry, &host, port, has_auth)
            .map_err(CommandError::failed)?;
        Ok(ProbeProxyProtocolView::from(outcome))
    })
    .await
}
