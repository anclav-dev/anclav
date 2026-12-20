//! In-memory WireGuard `.conf` text parsing and application commands.
//! Private keys are parsed inside `Zeroizing` host buffers and stored directly
//! in the secret store or in-memory `PendingServerWg` — never written to disk.

use anclav_app::{ProfileEntryChoice, save_default_entry, set_profile_entry as apply_profile_entry};
use anclav_domain::{EntryConfig, Exit, WireGuard, check_route};
use crate::AppHandle;
use zeroize::Zeroizing;

use crate::entry::{EntryOverrideView, EntryRouteView, override_view, route_view};
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profiles::{changed, detail};
use crate::servers::command_error as server_command_error;
use crate::servers_wg::PickedWireGuardView;
use crate::views::{self, ProfileDetail};

/// Maximum WireGuard `.conf` text size accepted over IPC (64 KiB).
const MAX_WG_CONF_BYTES: usize = 64 * 1024;

pub(crate) fn parse_wg_text(raw: String) -> CommandResult<WireGuard> {
    let text = Zeroizing::new(raw);
    if text.len() > MAX_WG_CONF_BYTES {
        return Err(CommandError::new(Code::WireGuard).with("problem", "configuration is too large"));
    }
    Ok(WireGuard::from_conf(&text)?)
}

/// Parses pasted WireGuard `.conf` text on the host, validates it as a route,
/// holds it under a short-lived opaque token, and returns only its public
/// endpoint and tunnel address.
#[tauri::command]
pub async fn parse_wireguard_text(app: AppHandle, text: String) -> CommandResult<PickedWireGuardView> {
    off_main::run(app, move |_, shared| {
        let wg = parse_wg_text(text)?;
        let public = Exit::WireGuard(Box::new(wg.clone())).public();
        check_route(&public).map_err(|e| server_command_error(&anclav_app::AppError::Server(e)))?;
        let endpoint = wg.endpoint.to_string();
        let address = format!("{}/{}", wg.address.addr, wg.address.prefix);
        let token = shared.pending_server_wg.store(wg);
        Ok(PickedWireGuardView {
            token,
            endpoint,
            address,
        })
    })
    .await
}

/// Parses pasted WireGuard `.conf` text in memory and sets it as the profile's exit.
#[tauri::command]
pub async fn set_wireguard_exit_text(
    app: AppHandle,
    id: String,
    text: String,
) -> CommandResult<ProfileDetail> {
    off_main::run(app, move |app, shared| {
        let wg = parse_wg_text(text)?;
        shared.core.prepare_secrets();
        let profile = shared.core.profile(&id)?;
        let saved = crate::ssh_exit::snapshot_ssh_exit(&shared.core, &profile);
        let profile = shared
            .core
            .profile_service()
            .set_exit(&profile.id, &Exit::WireGuard(Box::new(wg)))?;
        let _ = shared.core.servers().retire_exit_key(&saved, &Exit::None);
        changed(app, shared, &profile.id);
        crate::events::exit_changed(app, &shared.core, &profile);
        crate::reach::refresh(app, &profile.id);
        detail(shared, &profile)
    })
    .await
}

/// Parses pasted WireGuard `.conf` text in memory and sets it as the profile's custom entry hop.
#[tauri::command]
pub async fn set_profile_entry_wireguard_text(
    app: AppHandle,
    id: String,
    text: String,
) -> CommandResult<EntryOverrideView> {
    off_main::run(app, move |app, shared| {
        let wg = parse_wg_text(text)?;
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let saved = apply_profile_entry(
            &shared.core.profiles,
            &*shared.core.vault,
            &shared.core.proxies,
            &pid,
            ProfileEntryChoice::Custom(EntryConfig::WireGuard(Box::new(wg))),
        )?;
        changed(app, shared, &saved.id);
        let default_entry = shared.core.settings()?.default_entry;
        Ok(override_view(&saved, &default_entry))
    })
    .await
}

/// Parses pasted WireGuard `.conf` text in memory and sets it as the global default entry hop.
#[tauri::command]
pub async fn set_default_entry_wireguard_text(app: AppHandle, text: String) -> CommandResult<EntryRouteView> {
    off_main::run(app, move |_, shared| {
        let wg = parse_wg_text(text)?;
        shared.core.prepare_secrets();
        let route = save_default_entry(&EntryConfig::WireGuard(Box::new(wg)), &*shared.core.vault)?;
        shared
            .core
            .settings
            .update(|s| s.default_entry = route.clone())
            .map_err(CommandError::failed)?;
        Ok(route_view(&route))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CONF: &str = "\
[Interface]
PrivateKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
Address = 10.66.66.2/32
DNS = 1.1.1.1

[Peer]
PublicKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAE=
Endpoint = 198.51.100.10:51820
AllowedIPs = 0.0.0.0/0
";

    #[test]
    fn parses_valid_conf_in_memory() {
        let wg = parse_wg_text(SAMPLE_CONF.to_owned()).unwrap();
        assert_eq!(wg.endpoint.to_string(), "198.51.100.10:51820");
        assert_eq!(
            format!("{}/{}", wg.address.addr, wg.address.prefix),
            "10.66.66.2/32"
        );
    }

    #[test]
    fn rejects_oversized_conf_text() {
        let huge = "a".repeat(MAX_WG_CONF_BYTES + 1);
        let err = parse_wg_text(huge).unwrap_err();
        assert_eq!(err.code, Code::WireGuard);
    }

    #[test]
    fn rejects_missing_peer_section() {
        let err = parse_wg_text(
            "[Interface]\nPrivateKey = AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n".to_owned(),
        )
        .unwrap_err();
        assert_eq!(err.code, Code::WireGuard);
    }
}
