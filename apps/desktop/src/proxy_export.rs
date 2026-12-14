//! Secure clipboard export for saved proxies from the Proxy Library.
//!
//! Credentials are read from the encrypted Secret Store (`vault.enc`), formatted
//! in the user's chosen representation, and placed straight onto the OS clipboard
//! (ephemeral + concealed on macOS when a password is present). Raw passwords
//! never cross the IPC boundary into the `WebView`.

use std::fmt::Write as _;

use anclav_domain::{Exit, Proxy, ProxyKind};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::clipboard::{self, SECRET_CLIPBOARD_TTL};
use crate::error::{CommandError, CommandResult};
use crate::off_main;
use crate::proxy_views::parse_proxy_id;
use crate::views;

/// Output formats supported by the Proxy Library Export modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyExportFormat {
    /// `socks5://user:pass@host:port` / `http://user:pass@host:port`
    Url,
    /// `host:port:user:pass` (or `host:port` without credentials)
    HostPortUserPass,
    /// `user:pass@host:port` (or `host:port` without credentials)
    UserPassAtHostPort,
    /// `host:port@user:pass` (or `host:port` without credentials)
    HostPortAtUserPass,
    /// `curl --proxy 'socks5h://user:pass@host:port' https://api.ipify.org`
    Curl,
    /// Pretty-printed JSON object with type, host, port, and optional credentials
    Json,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyExportResult {
    /// Whether the clipboard write carries credentials and will auto-clear.
    pub ephemeral: bool,
}

#[derive(Serialize)]
struct JsonProxyExport<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(rename = "type")]
    kind: &'a str,
    host: &'a str,
    port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    password: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProxyPasswordTarget {
    SavedProxy {
        #[serde(rename = "proxyId")]
        proxy_id: String,
    },
    Profile {
        #[serde(rename = "profileId")]
        profile_id: String,
    },
}

/// Copies a saved proxy's password directly from the encrypted Secret Store onto
/// the OS clipboard (ephemeral + concealed on macOS) without exposing it to the `WebView`.
#[tauri::command]
pub async fn copy_proxy_password(app: AppHandle, target: ProxyPasswordTarget) -> CommandResult<()> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let exit = match target {
            ProxyPasswordTarget::SavedProxy { proxy_id } => {
                let pid = parse_proxy_id(&proxy_id)?;
                shared.core.proxy_library().resolve(&pid)?
            }
            ProxyPasswordTarget::Profile { profile_id } => {
                let pid = views::profile_id(&profile_id)?;
                let profile = shared.core.profile_service().get(&pid)?;
                shared
                    .core
                    .profile_service()
                    .exit_with(&profile, &shared.core.proxies)?
            }
        };
        let password = match exit {
            Exit::Http(p) | Exit::Socks5(p) => p.auth().map(|a| a.password.clone()),
            _ => None,
        }
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CommandError::internal("no saved password for this proxy"))?;
        clipboard::write_ephemeral(app, Zeroizing::new(password), SECRET_CLIPBOARD_TTL)
    })
    .await
}

/// Copies a saved proxy to the clipboard in the chosen format without returning
/// its password to the `WebView`.
#[tauri::command]
pub async fn copy_proxy_export(
    app: AppHandle,
    id: String,
    format: ProxyExportFormat,
) -> CommandResult<ProxyExportResult> {
    off_main::run(app, move |app, shared| {
        shared.core.prepare_secrets();
        let pid = parse_proxy_id(&id)?;
        let lib = shared.core.proxy_library();
        let saved = lib.get(&pid)?;
        let exit = lib.resolve(&pid)?;
        let (kind, proxy) = match exit {
            Exit::Http(p) => (ProxyKind::Http, p),
            Exit::Socks5(p) => (ProxyKind::Socks5, p),
            _ => return Err(CommandError::internal("saved proxy resolved to non-proxy exit")),
        };
        let has_secret = proxy.auth().is_some_and(|a| !a.password.is_empty());
        let formatted = format_proxy(saved.name.as_deref(), kind, &proxy, format)?;
        if has_secret {
            clipboard::write_ephemeral(app, formatted, SECRET_CLIPBOARD_TTL)?;
        } else {
            clipboard::write(&formatted)?;
        }
        Ok(ProxyExportResult {
            ephemeral: has_secret,
        })
    })
    .await
}

fn format_host_port(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// RFC 3986 percent-encoding for URL userinfo components.
fn percent_encode_userinfo(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn format_url(scheme: &str, proxy: &Proxy) -> String {
    let endpoint = format_host_port(proxy.host(), proxy.port());
    match proxy.auth() {
        Some(auth) => {
            let user = percent_encode_userinfo(&auth.user);
            let pass = percent_encode_userinfo(&auth.password);
            format!("{scheme}://{user}:{pass}@{endpoint}")
        }
        None => format!("{scheme}://{endpoint}"),
    }
}

fn format_proxy(
    name: Option<&str>,
    kind: ProxyKind,
    proxy: &Proxy,
    format: ProxyExportFormat,
) -> CommandResult<Zeroizing<String>> {
    let endpoint = format_host_port(proxy.host(), proxy.port());
    let scheme = match kind {
        ProxyKind::Http => "http",
        ProxyKind::Socks5 => "socks5",
    };
    let text = match format {
        ProxyExportFormat::Url => format_url(scheme, proxy),
        ProxyExportFormat::HostPortUserPass => match proxy.auth() {
            Some(a) => format!("{endpoint}:{}:{}", a.user, a.password),
            None => endpoint,
        },
        ProxyExportFormat::UserPassAtHostPort => match proxy.auth() {
            Some(a) => format!("{}:{}@{endpoint}", a.user, a.password),
            None => endpoint,
        },
        ProxyExportFormat::HostPortAtUserPass => match proxy.auth() {
            Some(a) => format!("{endpoint}@{}:{}", a.user, a.password),
            None => endpoint,
        },
        ProxyExportFormat::Curl => {
            let curl_scheme = match kind {
                ProxyKind::Http => "http",
                ProxyKind::Socks5 => "socks5h",
            };
            let url = format_url(curl_scheme, proxy);
            format!("curl --proxy '{url}' https://api.ipify.org")
        }
        ProxyExportFormat::Json => {
            let payload = JsonProxyExport {
                name,
                kind: scheme,
                host: proxy.host(),
                port: proxy.port(),
                username: proxy.auth().map(|a| a.user.as_str()),
                password: proxy.auth().map(|a| a.password.as_str()),
            };
            serde_json::to_string_pretty(&payload)
                .map_err(|e| CommandError::internal(format!("serialize proxy json: {e}")))?
        }
    };
    Ok(Zeroizing::new(text))
}

#[cfg(test)]
mod tests {
    use anclav_domain::Credentials;

    use super::*;

    fn authed_proxy() -> Proxy {
        Proxy::new(
            "92.113.90.88",
            45351,
            Some(Credentials {
                user: "u:name".to_owned(),
                password: "p@ss/w%1".to_owned(),
            }),
        )
        .expect("valid proxy")
    }

    #[test]
    fn formats_all_six_variants_with_credentials_and_url_encoding() {
        let p = authed_proxy();
        assert_eq!(
            format_proxy(Some("SG"), ProxyKind::Socks5, &p, ProxyExportFormat::Url)
                .expect("url")
                .as_str(),
            "socks5://u%3Aname:p%40ss%2Fw%251@92.113.90.88:45351"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Socks5, &p, ProxyExportFormat::HostPortUserPass)
                .expect("hpup")
                .as_str(),
            "92.113.90.88:45351:u:name:p@ss/w%1"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Http, &p, ProxyExportFormat::UserPassAtHostPort)
                .expect("up@hp")
                .as_str(),
            "u:name:p@ss/w%1@92.113.90.88:45351"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Http, &p, ProxyExportFormat::HostPortAtUserPass)
                .expect("hp@up")
                .as_str(),
            "92.113.90.88:45351@u:name:p@ss/w%1"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Socks5, &p, ProxyExportFormat::Curl)
                .expect("curl")
                .as_str(),
            "curl --proxy 'socks5h://u%3Aname:p%40ss%2Fw%251@92.113.90.88:45351' https://api.ipify.org"
        );
        let json = format_proxy(Some("SG"), ProxyKind::Socks5, &p, ProxyExportFormat::Json).expect("json");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed["name"], "SG");
        assert_eq!(parsed["type"], "socks5");
        assert_eq!(parsed["host"], "92.113.90.88");
        assert_eq!(parsed["port"], 45351);
        assert_eq!(parsed["username"], "u:name");
        assert_eq!(parsed["password"], "p@ss/w%1");
    }

    #[test]
    fn formats_unauthenticated_and_ipv6_proxies_cleanly() {
        let p = Proxy::new("2001:db8::1", 1080, None).expect("ipv6 proxy");
        assert_eq!(
            format_proxy(None, ProxyKind::Http, &p, ProxyExportFormat::Url)
                .expect("url")
                .as_str(),
            "http://[2001:db8::1]:1080"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Http, &p, ProxyExportFormat::HostPortUserPass)
                .expect("hpup")
                .as_str(),
            "[2001:db8::1]:1080"
        );
        assert_eq!(
            format_proxy(None, ProxyKind::Http, &p, ProxyExportFormat::Curl)
                .expect("curl")
                .as_str(),
            "curl --proxy 'http://[2001:db8::1]:1080' https://api.ipify.org"
        );
    }
}
