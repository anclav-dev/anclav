//! Wire shapes and conversions for the shared proxy library commands
//! (`proxies.rs`). Passwords are never serialized back to the page.

use std::fmt;
use std::net::IpAddr;

use anclav_app::AppError;
use anclav_domain::{
    Credentials, Profile, Proxy, ProxyCheck, ProxyId, ProxyKind, ProxyLibraryError, ProxyNames, PublicExit,
    SavedProxy,
};
use anclav_net::ProxyProtocolProbe;
use serde::{Deserialize, Serialize};

use crate::error::{Code, CommandError};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyCheckView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    pub rtt_ms: u32,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub checked_at: u64,
}

impl From<&ProxyCheck> for ProxyCheckView {
    fn from(c: &ProxyCheck) -> Self {
        Self {
            ip: c.ip.map(|ip| ip.to_string()),
            country: c.country.clone(),
            rtt_ms: c.rtt_ms,
            ok: c.ok,
            why: c.why.clone(),
            checked_at: c.checked_at,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyCheckInput {
    #[serde(default)]
    pub ip: Option<String>,
    #[serde(default)]
    pub country: Option<String>,
    pub rtt_ms: u32,
    pub ok: bool,
    #[serde(default)]
    pub why: Option<String>,
    pub checked_at: u64,
}

impl ProxyCheckInput {
    pub fn into_domain(self) -> ProxyCheck {
        ProxyCheck {
            ip: self.ip.and_then(|s| s.parse::<IpAddr>().ok()),
            country: self.country,
            rtt_ms: self.rtt_ms,
            ok: self.ok,
            why: self.why,
            checked_at: self.checked_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedProxyView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: &'static str,
    pub endpoint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub has_password: bool,
    pub names: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_check: Option<ProxyCheckView>,
    pub profile_count: usize,
    pub profiles: Vec<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProxyCommandInput {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    pub kind: String,
    pub endpoint: String,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub names: Option<String>,
}

impl fmt::Debug for SaveProxyCommandInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaveProxyCommandInput")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("endpoint", &self.endpoint)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .field("names", &self.names)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkEntryView {
    pub key: String,
    pub line_number: usize,
    pub kind: &'static str,
    pub endpoint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub has_password: bool,
    pub already_saved: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkInvalidView {
    pub line_number: usize,
    pub error: CommandError,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkParseView {
    pub entries: Vec<BulkEntryView>,
    pub duplicates: usize,
    pub existing_duplicates: usize,
    pub invalid: Vec<BulkInvalidView>,
    pub truncated: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkImportResultView {
    pub updated: Vec<SavedProxyView>,
    pub added: Vec<SavedProxyView>,
    pub skipped_duplicates: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyCheckEvent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<u32>,
    pub id: String,
    pub check: ProxyCheckView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeProxyProtocolView {
    pub result: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub from_scheme: bool,
}

impl From<ProxyProtocolProbe> for ProbeProxyProtocolView {
    fn from(probe: ProxyProtocolProbe) -> Self {
        match probe {
            ProxyProtocolProbe::Socks5 => Self {
                result: "socks5",
                why: None,
                from_scheme: false,
            },
            ProxyProtocolProbe::Http => Self {
                result: "http",
                why: None,
                from_scheme: false,
            },
            ProxyProtocolProbe::Unreachable { why } => Self {
                result: "unreachable",
                why: Some(why.code().to_owned()),
                from_scheme: false,
            },
            ProxyProtocolProbe::EntryDown { why } => Self {
                result: "entryDown",
                why: Some(why.code().to_owned()),
                from_scheme: false,
            },
        }
    }
}

pub(crate) fn command_error(e: &AppError) -> CommandError {
    match e {
        AppError::Proxy(ProxyLibraryError::Id) | AppError::ProxyNotFound(_) => {
            CommandError::new(Code::ProxyNotFound)
        }
        AppError::Proxy(ProxyLibraryError::Name { max }) => {
            CommandError::new(Code::ProxyName).with("max", max)
        }
        AppError::InvalidProxy(source) | AppError::ProxyExit { source, .. } => source.into(),
        AppError::ProxyDuplicate => CommandError::new(Code::ProxyDuplicate),
        AppError::ProxyInUse { profiles, .. } => {
            CommandError::new(Code::ProxyInUse).with("profiles", profiles.join(", "))
        }
        _ => CommandError::failed(e),
    }
}

pub(crate) fn kind_str(kind: ProxyKind) -> &'static str {
    match kind {
        ProxyKind::Http => "http",
        ProxyKind::Socks5 => "socks5",
    }
}

pub(crate) fn parse_kind(kind: &str) -> Result<ProxyKind, CommandError> {
    match kind {
        "http" => Ok(ProxyKind::Http),
        "socks5" => Ok(ProxyKind::Socks5),
        other => Err(CommandError::internal(format!("unknown proxy kind {other}"))),
    }
}

pub(crate) fn parse_proxy_id(id: &str) -> Result<ProxyId, CommandError> {
    ProxyId::try_from(id).map_err(|_| CommandError::new(Code::ProxyNotFound))
}

/// The caller supplies the previous proxy only for the same protocol.
pub(crate) fn typed_proxy(
    endpoint: Option<&str>,
    user: Option<&str>,
    password: Option<&str>,
    previous: Option<&Proxy>,
) -> Result<Proxy, CommandError> {
    let (host, port) = parse_endpoint(endpoint.unwrap_or_default())?;
    let auth = match user.filter(|s| !s.is_empty()) {
        None => None,
        Some(user) => {
            let password = password
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    previous
                        .filter(|p| p.port() == port && p.host().eq_ignore_ascii_case(&host))
                        .and_then(Proxy::auth)
                        .filter(|c| c.user == user)
                        .map(|c| c.password.as_str())
                })
                .ok_or_else(|| CommandError::new(Code::ProxyPassword))?;
            Some(Credentials {
                user: user.to_owned(),
                password: password.to_owned(),
            })
        }
    };
    Ok(Proxy::new(&host, port, auth)?)
}

pub(crate) fn parse_endpoint(text: &str) -> Result<(String, u16), CommandError> {
    let bad = || CommandError::new(Code::ProxyAddress);
    let (host, port) = text.trim().rsplit_once(':').ok_or_else(bad)?;
    let host = if let Some(inner) = host.strip_prefix('[') {
        let inner = inner.strip_suffix(']').ok_or_else(bad)?;
        if inner.contains(['[', ']']) {
            return Err(bad());
        }
        inner
    } else if host.contains(['[', ']']) {
        return Err(bad());
    } else {
        host
    };
    let port: u16 = match port.parse::<u64>() {
        Ok(n) => u16::try_from(n)
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| CommandError::new(Code::ProxyPort))?,
        Err(_) => return Err(bad()),
    };
    Ok((host.to_owned(), port))
}

pub(crate) fn entry_key(kind: ProxyKind, host: &str, port: u16, user: Option<&str>) -> String {
    let u = user.unwrap_or("");
    format!("{}|{host}|{port}|{u}", kind_str(kind))
}

pub(crate) fn saved_view(p: &SavedProxy, profiles: &[Profile]) -> SavedProxyView {
    let refs: Vec<String> = profiles
        .iter()
        .filter(|prof| matches!(&prof.exit, PublicExit::Saved { id } if id == &p.id))
        .map(|prof| prof.name.clone())
        .collect();
    SavedProxyView {
        id: p.id.to_string(),
        name: p.name.clone(),
        kind: kind_str(p.kind),
        endpoint: p.endpoint(),
        user: p.proxy.user.clone(),
        has_password: p.proxy.user.is_some(),
        names: match p.proxy.names {
            ProxyNames::Proxy => "proxy",
            ProxyNames::Host => "host",
        },
        last_check: p.last_check.as_ref().map(ProxyCheckView::from),
        profile_count: refs.len(),
        profiles: refs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_endpoint_strips_single_ipv6_brackets_only() {
        assert_eq!(parse_endpoint("[::1]:1080").unwrap(), ("::1".into(), 1080));
        assert_eq!(parse_endpoint("1.2.3.4:8080").unwrap(), ("1.2.3.4".into(), 8080));
        assert!(parse_endpoint("[[1.2.3.4]]:1080").is_err());
        assert!(parse_endpoint("[1.2.3.4:1080").is_err());
        assert!(parse_endpoint("1.2.3.4]:1080").is_err());
    }

    #[test]
    fn save_proxy_command_input_debug_redacts_password() {
        let input = SaveProxyCommandInput {
            id: None,
            name: None,
            kind: "socks5".into(),
            endpoint: "1.2.3.4:1080".into(),
            user: Some("alice".into()),
            password: Some("s3cretpw".into()),
            names: None,
        };
        let shown = format!("{input:?}");
        assert!(!shown.contains("s3cretpw"), "{shown}");
        assert!(shown.contains("***"), "{shown}");
    }

    #[test]
    fn probe_proxy_protocol_view_serializes_expected_camel_case_wire_shape() {
        let socks = ProbeProxyProtocolView::from(ProxyProtocolProbe::Socks5);
        assert_eq!(
            serde_json::to_value(&socks).unwrap(),
            serde_json::json!({ "result": "socks5", "fromScheme": false })
        );
        let entry_down = ProbeProxyProtocolView::from(ProxyProtocolProbe::EntryDown {
            why: anclav_net::Why::EntryUnreachable,
        });
        assert_eq!(
            serde_json::to_value(&entry_down).unwrap(),
            serde_json::json!({ "result": "entryDown", "why": "entryUnreachable", "fromScheme": false })
        );
    }
}
