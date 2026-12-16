//! Entry hop commands & views for Settings → Network (global default) and
//! Profile → Network (per-profile override), ADR 0029.
//! Secrets never leave the core: saved proxy passwords are kept when the password
//! field is left empty for the same user, and WireGuard configs come from a `.conf` file.

use anclav_app::{
    ProfileEntryChoice, default_entry_config, profile_entry_config, save_default_entry,
    set_profile_entry as apply_profile_entry,
};
use anclav_domain::{
    Credentials, DEFAULT_TOR_PORT, EntryConfig, EntryError, EntryOverride, EntryRoute, Proxy, ProxyKind,
    ProxyNames, ServerId, WireGuard,
};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::core::Core;
use crate::dialogs;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::parse_endpoint;
use crate::views;

impl Core {
    /// Checks exit reachability through the profile's effective fail-closed entry hop (ADR 0029).
    pub fn check_reach(
        &self,
        id: &anclav_domain::ProfileId,
    ) -> Result<anclav_domain::ExitReach, anclav_app::AppError> {
        self.prepare_secrets();
        let default_entry = self.settings.load().unwrap_or_default().default_entry;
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

/// Route input sent from the UI; an empty password keeps the saved one for the same user.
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

pub fn override_view(ov: &EntryOverride, default_entry: &EntryRoute) -> EntryOverrideView {
    let (mode, custom) = match ov {
        EntryOverride::Inherit => ("inherit", None),
        EntryOverride::Off => ("off", None),
        EntryOverride::Custom(r) => ("custom", Some(route_view(r))),
    };
    let effective = match ov {
        EntryOverride::Inherit => route_view(default_entry),
        EntryOverride::Off => route_view(&EntryRoute::Off),
        EntryOverride::Custom(r) => route_view(r),
    };
    EntryOverrideView {
        mode,
        custom,
        effective,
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
        EntryError::SshEntryOnRemoteProfile => {
            CommandError::new(Code::EntryIncompatible).with("why", "sshRemote")
        }
    }
}

fn non_empty(s: Option<&String>) -> Option<&str> {
    s.map(|v| v.trim()).filter(|v| !v.is_empty())
}

fn saved_entry_password<'a>(current: &'a EntryConfig, user: &str) -> Option<&'a str> {
    match current {
        EntryConfig::Http(p) | EntryConfig::Socks5(p) => {
            p.auth().filter(|c| c.user == user).map(|c| c.password.as_str())
        }
        _ => None,
    }
}

fn config_from(input: &EntryRouteInput, current: &EntryConfig) -> Result<EntryConfig, CommandError> {
    let build_proxy = || -> Result<Proxy, CommandError> {
        let text = non_empty(input.endpoint.as_ref()).ok_or_else(|| CommandError::new(Code::ProxyAddress))?;
        let (host, port) = parse_endpoint(text)?;
        let auth = match non_empty(input.user.as_ref()) {
            None => None,
            Some(user) => {
                let password = match non_empty(input.password.as_ref()) {
                    Some(p) => p.to_owned(),
                    None => saved_entry_password(current, user)
                        .ok_or_else(|| CommandError::new(Code::ProxyPassword))?
                        .to_owned(),
                };
                Some(Credentials {
                    user: user.to_owned(),
                    password,
                })
            }
        };
        Ok(Proxy::new(&host, port, auth)?.with_names(ProxyNames::Proxy))
    };
    match input.kind.as_str() {
        "off" => Ok(EntryConfig::Off),
        "http" => Ok(EntryConfig::Http(build_proxy()?)),
        "socks5" => Ok(EntryConfig::Socks5(build_proxy()?)),
        "tor" => {
            let port = input.port.unwrap_or(DEFAULT_TOR_PORT);
            if port == 0 {
                return Err(CommandError::new(Code::ProxyPort));
            }
            Ok(EntryConfig::Tor { port })
        }
        "sshServer" => {
            let raw = non_empty(input.server_id.as_ref())
                .ok_or_else(|| CommandError::internal("missing entry SSH server id"))?;
            let id = ServerId::try_from(raw)
                .map_err(|_| CommandError::internal(format!("bad server id: {raw}")))?;
            Ok(EntryConfig::SshServer(id))
        }
        "wireguard" => Err(CommandError::internal(
            "a WireGuard entry comes from its .conf file",
        )),
        other => Err(CommandError::internal(format!("unknown entry kind {other}"))),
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
        let next_cfg = config_from(&entry, &current_cfg)?;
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
        let text = std::fs::read_to_string(&path)?;
        let wg = WireGuard::from_conf(&text)?;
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
        Ok(override_view(&profile.entry, &default_entry))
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
                ProfileEntryChoice::Custom(config_from(custom, &current)?)
            }
            other => return Err(CommandError::internal(format!("unknown entry mode {other}"))),
        };
        let saved = apply_profile_entry(&shared.core.profiles, &*shared.core.vault, &pid, choice)?;
        crate::profiles::changed(app, shared, &saved.id);
        let default_entry = shared.core.settings()?.default_entry;
        Ok(override_view(&saved.entry, &default_entry))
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
        let text = std::fs::read_to_string(&path)?;
        let wg = WireGuard::from_conf(&text)?;
        shared.core.prepare_secrets();
        let pid = views::profile_id(&id)?;
        let saved = apply_profile_entry(
            &shared.core.profiles,
            &*shared.core.vault,
            &pid,
            ProfileEntryChoice::Custom(EntryConfig::WireGuard(Box::new(wg))),
        )?;
        crate::profiles::changed(app, shared, &saved.id);
        let default_entry = shared.core.settings()?.default_entry;
        Ok(Some(override_view(&saved.entry, &default_entry)))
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
        };
        let dbg = format!("{input:?}");
        assert!(!dbg.contains("super-secret-pw"), "{dbg}");
        assert!(dbg.contains("***"), "{dbg}");
    }
}
