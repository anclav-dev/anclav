//! 1-click local VPN / proxy discovery command (`detect_local_proxies`, ADR 0039).
//! Scans curated loopback ports on `127.0.0.1` with zero credentials transmitted
//! and matches hits against the shared proxy library to avoid duplicates.

use anclav_domain::{ProxyKind, SavedProxy};
use anclav_reach::DetectedLocalProxy;
use serde::Serialize;

use crate::AppHandle;
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::kind_str;

/// Wire shape for a local loopback proxy detected on `127.0.0.1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedLocalProxyView {
    pub kind: &'static str,
    pub endpoint: String,
    pub port: u16,
    pub app_hint: &'static str,
    pub requires_auth: bool,
    pub rtt_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_proxy_id: Option<String>,
}

fn match_saved_proxy_id(
    saved: &[SavedProxy],
    kind: ProxyKind,
    port: u16,
    requires_auth: bool,
) -> Option<String> {
    let matching = || {
        saved
            .iter()
            .filter(|p| p.kind == kind && p.proxy.host == "127.0.0.1" && p.proxy.port == port)
    };
    matching()
        .find(|p| p.proxy.user.is_some() == requires_auth)
        .or_else(|| matching().next())
        .map(|p| p.id.to_string())
}

fn to_views(detected: Vec<DetectedLocalProxy>, saved: &[SavedProxy]) -> Vec<DetectedLocalProxyView> {
    detected
        .into_iter()
        .map(|item| DetectedLocalProxyView {
            kind: kind_str(item.kind),
            endpoint: format!("127.0.0.1:{}", item.port),
            port: item.port,
            app_hint: item.app_hint,
            requires_auth: item.requires_auth,
            rtt_ms: item.rtt_ms,
            saved_proxy_id: match_saved_proxy_id(saved, item.kind, item.port, item.requires_auth),
        })
        .collect()
}

/// Discovers running local VPN / proxy listeners on `127.0.0.1` without sending credentials.
#[tauri::command]
pub async fn detect_local_proxies(app: AppHandle) -> CommandResult<Vec<DetectedLocalProxyView>> {
    off_main::run(app, |_, shared| {
        let detected = anclav_reach::detect_local_proxies().map_err(CommandError::failed)?;
        let saved = shared.core.proxy_library().list()?;
        Ok(to_views(detected, &saved))
    })
    .await
}

#[cfg(test)]
mod tests {
    use anclav_domain::{ProxyId, ProxyNames, PublicProxy};

    use super::*;

    fn sample_saved(id: &str, kind: ProxyKind, host: &str, port: u16, user: Option<&str>) -> SavedProxy {
        SavedProxy {
            id: ProxyId::try_from(id).unwrap(),
            name: Some("Clash".into()),
            kind,
            proxy: PublicProxy {
                host: host.into(),
                port,
                user: user.map(str::to_owned),
                names: ProxyNames::Proxy,
            },
            last_check: None,
        }
    }

    #[test]
    fn to_views_matches_saved_proxy_by_kind_loopback_and_port() {
        let saved = vec![
            sample_saved("0123456789ab", ProxyKind::Socks5, "127.0.0.1", 7890, None),
            sample_saved("fedcba987654", ProxyKind::Http, "198.51.100.1", 8080, None),
            sample_saved("abcdef012345", ProxyKind::Socks5, "127.0.0.1", 10808, Some("alice")),
        ];
        let detected = vec![
            DetectedLocalProxy {
                port: 7890,
                kind: ProxyKind::Socks5,
                app_hint: "Clash / Mihomo",
                requires_auth: false,
                rtt_ms: 2,
            },
            DetectedLocalProxy {
                port: 8080,
                kind: ProxyKind::Http,
                app_hint: "Local HTTP proxy",
                requires_auth: false,
                rtt_ms: 3,
            },
            DetectedLocalProxy {
                port: 10808,
                kind: ProxyKind::Socks5,
                app_hint: "v2rayN / Nekoray",
                requires_auth: true,
                rtt_ms: 1,
            },
        ];

        let views = to_views(detected, &saved);
        assert_eq!(views[0].saved_proxy_id.as_deref(), Some("0123456789ab"));
        assert_eq!(views[0].endpoint, "127.0.0.1:7890");
        assert_eq!(views[1].saved_proxy_id, None);
        assert_eq!(views[2].saved_proxy_id.as_deref(), Some("abcdef012345"));

        let json = serde_json::to_value(&views[0]).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "kind": "socks5",
                "endpoint": "127.0.0.1:7890",
                "port": 7890,
                "appHint": "Clash / Mihomo",
                "requiresAuth": false,
                "rttMs": 2,
                "savedProxyId": "0123456789ab",
            })
        );
        let json_unsaved = serde_json::to_value(&views[1]).unwrap();
        assert!(json_unsaved.get("savedProxyId").is_none());
    }
}
