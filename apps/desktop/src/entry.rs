//! Entry hop commands & views for Settings → Network (global default) and
//! Profile → Network (per-profile override), ADR 0029.
//! Secrets never leave the core: saved proxy passwords are kept when the password
//! field is left empty for the same proxy and user, and WireGuard configs come from a `.conf` file.

use crate::AppHandle;
use anclav_app::{
    ProfileEntryChoice, default_entry_config, effective_entry_route, profile_entry_config,
    save_default_entry, set_profile_entry as apply_profile_entry,
};
use anclav_domain::{EntryConfig, EntryError, EntryOverride, EntryRoute, Profile, ProxyKind};
use serde::{Deserialize, Serialize};

use crate::core::Core;
use crate::dialogs;
use crate::entry_config::config_from;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::views;

impl Core {
    /// What a check of a proxy goes through (ADR 0029): the default entry hop, or
    /// the hop of a profile using the proxy, with where its SSH tunnel's socket is.
    pub fn check_route(&self) -> Result<anclav_app::CheckRoute, CommandError> {
        let layout = self.layout.clone();
        Ok(anclav_app::CheckRoute {
            ssh_socket: Some(std::sync::Arc::new(move |id: &anclav_domain::ProfileId| {
                layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET)
            })),
            ..anclav_app::CheckRoute::by_default(self.settings()?.default_entry)
        })
    }

    /// Checks exit reachability through the profile's effective fail-closed entry hop (ADR 0029).
    pub fn check_reach(
        &self,
        id: &anclav_domain::ProfileId,
    ) -> Result<anclav_domain::ExitReach, anclav_app::AppError> {
        self.prepare_secrets();
        let default_entry = self
            .settings
            .load()
            .map_err(|e| anclav_app::AppError::at("read the settings", e))?
            .default_entry;
        let ssh_sock = self.layout.run(id).join(anclav_vmm_protocol::ENTRY_SSH_SOCKET);
        self.reach().check_with_entry(id, &default_entry, Some(&ssh_sock))
    }
}

/// Public view of an entry hop route (never contains passwords or private keys).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRouteView {
    /// `off`, `http`, `socks5`, `tor`, `wireguard` or `sshServer`.
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub has_password: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
}

/// Per-profile entry override plus what it resolves to right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryOverrideView {
    /// `inherit`, `off` or `custom`.
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<EntryRouteView>,
    pub effective: EntryRouteView,
}

/// Route input sent from the UI; an empty password keeps the saved one for the same proxy and user.
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRouteInput {
    pub kind: String,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub server_id: Option<String>,
    /// `saved`: a proxy of the person's list.
    #[serde(default)]
    pub proxy_id: Option<String>,
}

impl std::fmt::Debug for EntryRouteInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntryRouteInput")
            .field("kind", &self.kind)
            .field("endpoint", &self.endpoint)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("port", &self.port)
            .field("server_id", &self.server_id)
            .field("proxy_id", &self.proxy_id)
            .finish()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryOverrideInput {
    pub mode: String,
    #[serde(default)]
    pub custom: Option<EntryRouteInput>,
}

pub fn route_view(route: &EntryRoute) -> EntryRouteView {
    match route {
        EntryRoute::Off => EntryRouteView {
            kind: "off",
            ..EntryRouteView::default()
        },
        EntryRoute::Proxy { scheme, proxy } => EntryRouteView {
            kind: match scheme {
                ProxyKind::Http => "http",
                ProxyKind::Socks5 => "socks5",
            },
            endpoint: Some(if proxy.host.contains(':') {
                format!("[{}]:{}", proxy.host, proxy.port)
            } else {
                format!("{}:{}", proxy.host, proxy.port)
            }),
            user: proxy.user.clone(),
            has_password: proxy.user.is_some(),
            ..EntryRouteView::default()
        },
        EntryRoute::Tor { port } => EntryRouteView {
            kind: "tor",
            port: Some(*port),
            ..EntryRouteView::default()
        },
        EntryRoute::WireGuard(w) => EntryRouteView {
            kind: "wireguard",
            endpoint: Some(w.endpoint.to_string()),
            address: Some(format!("{}/{}", w.address.addr, w.address.prefix)),
            ..EntryRouteView::default()
        },
        EntryRoute::SshServer { server_id } => EntryRouteView {
            kind: "sshServer",
            server_id: Some(server_id.to_string()),
            ..EntryRouteView::default()
        },
    }
}

pub fn override_view(profile: &Profile, default_entry: &EntryRoute) -> EntryOverrideView {
    let (mode, custom) = match &profile.entry {
        EntryOverride::Inherit => ("inherit", None),
        EntryOverride::Off => ("off", None),
        EntryOverride::Custom(r) => ("custom", Some(route_view(r))),
    };
    EntryOverrideView {
        mode,
        custom,
        effective: route_view(&effective_entry_route(profile, default_entry)),
    }
}

pub(crate) fn entry_error(e: &EntryError) -> CommandError {
    match e {
        EntryError::Exit(e) => e.into(),
        EntryError::TorPort => CommandError::new(Code::ProxyPort),
        EntryError::SecretMissing(_) => CommandError::new(Code::SecretMissing),
        EntryError::IncompatibleWithWireGuardExit => {
            CommandError::new(Code::EntryIncompatible).with("why", "wireguardExit")
        }
        EntryError::WireGuardOverWireGuardUnsupported => {
            CommandError::new(Code::EntryIncompatible).with("why", "wireguardOverWireguard")
        }
        EntryError::IncompatibleWithTorExit => {
            CommandError::new(Code::EntryIncompatible).with("why", "torExit")
        }
        EntryError::IncompatibleWithSshExit => {
            CommandError::new(Code::EntryIncompatible).with("why", "sshExit")
        }
        EntryError::IncompatibleWithHostDns => {
            CommandError::new(Code::EntryIncompatible).with("why", "hostDns")
        }
        EntryError::SshEntryOnRemoteProfile => {
            CommandError::new(Code::EntryIncompatible).with("why", "sshRemote")
        }
    }
}

#[tauri::command]
pub async fn get_default_entry(app: AppHandle) -> CommandResult<EntryRouteView> {
    off_main::run(app, |_, shared| {
        let s = shared.core.settings()?;
        Ok(route_view(&s.default_entry))
    })
    .await
}

#[tauri::command]
pub async fn set_default_entry(app: AppHandle, entry: EntryRouteInput) -> CommandResult<EntryRouteView> {
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let current_route = shared.core.settings()?.default_entry;
        let current_cfg = default_entry_config(&current_route, &*shared.core.vault).unwrap_or_default();
        let next_cfg = config_from(&shared.core, &entry, &current_cfg)?;
        let route = save_default_entry(&next_cfg, &*shared.core.vault)?;
        shared
            .core
            .settings
            .update(|s| s.default_entry = route.clone())
            .map_err(CommandError::failed)?;
        Ok(route_view(&route))
    })
    .await
}

#[tauri::command]
pub async fn choose_default_entry_wireguard(app: AppHandle) -> CommandResult<Option<EntryRouteView>> {
    let Some(path) = dialogs::pick_file(&app, "WireGuard entry configuration", &["conf"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |_, shared| {
        let wg = crate::servers_wg::read_wireguard_conf_file(&path)?;
        shared.core.prepare_secrets();
        let route = save_default_entry(&EntryConfig::WireGuard(Box::new(wg)), &*shared.core.vault)?;
        shared
            .core
            .settings
            .update(|s| s.default_entry = route.clone())
            .map_err(CommandError::failed)?;
        Ok(Some(route_view(&route)))
    })
    .await
}

#[tauri::command]
pub async fn get_profile_entry(app: AppHandle, id: String) -> CommandResult<EntryOverrideView> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let default_entry = shared.core.settings()?.default_entry;
        Ok(override_view(&profile, &default_entry))
    })
    .await
}

#[tauri::command]
pub async fn set_profile_entry(
    app: AppHandle,
    id: String,
    entry: EntryOverrideInput,
) -> CommandResult<EntryOverrideView> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let profile = shared.core.profile(&id)?;
        let current = profile_entry_config(&profile, &*shared.core.vault)
            .ok()
            .flatten()
            .unwrap_or_default();
        let choice = match entry.mode.as_str() {
            "inherit" => ProfileEntryChoice::Inherit,
            "off" => ProfileEntryChoice::Off,
            "custom" => {
                let custom = entry
                    .custom
                    .as_ref()
                    .ok_or_else(|| CommandError::internal("missing custom entry"))?;
                ProfileEntryChoice::Custom(config_from(&shared.core, custom, &current)?)
            }
            other => return Err(CommandError::internal(format!("unknown entry mode {other}"))),
        };
        let saved = apply_profile_entry(
            &shared.core.profiles,
            &*shared.core.vault,
            &shared.core.proxies,
            &pid,
            choice,
        )?;
        crate::profiles::changed(app, shared, &saved.id);
        let default_entry = shared.core.settings()?.default_entry;
        Ok(override_view(&saved, &default_entry))
    })
    .await
}

#[tauri::command]
pub async fn choose_profile_entry_wireguard(
    app: AppHandle,
    id: String,
) -> CommandResult<Option<EntryOverrideView>> {
    let Some(path) = dialogs::pick_file(&app, "WireGuard entry configuration", &["conf"]).await else {
        return Ok(None);
    };
    off_main::run(app, move |app, shared| {
        let wg = crate::servers_wg::read_wireguard_conf_file(&path)?;
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let saved = apply_profile_entry(
            &shared.core.profiles,
            &*shared.core.vault,
            &shared.core.proxies,
            &pid,
            ProfileEntryChoice::Custom(EntryConfig::WireGuard(Box::new(wg))),
        )?;
        crate::profiles::changed(app, shared, &saved.id);
        let default_entry = shared.core.settings()?.default_entry;
        Ok(Some(override_view(&saved, &default_entry)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_route_input_debug_redacts_password() {
        let input = EntryRouteInput {
            kind: "socks5".into(),
            endpoint: Some("hop.example:1080".into()),
            user: Some("alice".into()),
            password: Some("super-secret-pw".into()),
            port: None,
            server_id: None,
            proxy_id: None,
        };
        let dbg = format!("{input:?}");
        assert!(!dbg.contains("super-secret-pw"), "{dbg}");
        assert!(dbg.contains("***"), "{dbg}");
    }
}
