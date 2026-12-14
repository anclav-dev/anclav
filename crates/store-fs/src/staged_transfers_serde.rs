//! Serde wire types for on-disk staged session transfers (`pending-transfers/<id>.enc`).

use anclav_app::{DeviceHints, StagedDomainSummary, StagedTransfer, TransferCookie};
use anclav_domain::SameSite;
use serde::{Deserialize, Serialize};

use crate::staged_transfers_crypto::{StagedTransferKey, decrypt_transfer};

pub(super) enum DecodeError {
    Aead,
    Json,
}

pub(super) fn decode_encrypted(
    key: &StagedTransferKey,
    id: &str,
    bytes: &[u8],
) -> Result<StagedTransfer, DecodeError> {
    let plaintext = decrypt_transfer(key, id, bytes).map_err(|()| DecodeError::Aead)?;
    let stored: StoredTransfer = serde_json::from_slice(&plaintext).map_err(|_| DecodeError::Json)?;
    Ok(stored.into())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StoredDomain {
    domain: String,
    cookie_count: usize,
    #[serde(default)]
    http_only_count: usize,
    #[serde(default)]
    secure_count: usize,
    #[serde(default)]
    auth_cookie_count: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    clippy::struct_excessive_bools,
    reason = "cookie flags mirror the WebExtensions cookies.Cookie schema"
)]
pub(super) struct StoredCookie {
    domain: String,
    host_only: bool,
    path: String,
    name: String,
    value: String,
    #[serde(default)]
    expiry: Option<i64>,
    #[serde(default)]
    session: bool,
    #[serde(default)]
    secure: bool,
    #[serde(default)]
    http_only: bool,
    #[serde(default)]
    same_site: StoredSameSite,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum StoredSameSite {
    #[default]
    Unset,
    None,
    Lax,
    Strict,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StoredHints {
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    timezone: Option<String>,
    #[serde(default)]
    screen: Option<(u16, u16)>,
    #[serde(default)]
    cores: Option<u8>,
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    user_agent: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StoredTransfer {
    id: String,
    created_at_unix: u64,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    domains: Vec<StoredDomain>,
    #[serde(default)]
    cookies: Vec<StoredCookie>,
    #[serde(default)]
    hints: StoredHints,
    #[serde(default)]
    preferred_profile_id: Option<String>,
}

impl From<&StagedTransfer> for StoredTransfer {
    fn from(s: &StagedTransfer) -> Self {
        Self {
            id: s.id.clone(),
            created_at_unix: s.created_at_unix,
            source_url: s.source_url.clone(),
            domains: s
                .domains
                .iter()
                .map(|d| StoredDomain {
                    domain: d.domain.clone(),
                    cookie_count: d.cookie_count,
                    http_only_count: d.http_only_count,
                    secure_count: d.secure_count,
                    auth_cookie_count: d.auth_cookie_count,
                })
                .collect(),
            cookies: s
                .cookies
                .iter()
                .map(|c| StoredCookie {
                    domain: c.domain.clone(),
                    host_only: c.host_only,
                    path: c.path.clone(),
                    name: c.name.clone(),
                    value: c.value.clone(),
                    expiry: c.expiry,
                    session: c.session,
                    secure: c.secure,
                    http_only: c.http_only,
                    same_site: match c.same_site {
                        SameSite::Unset => StoredSameSite::Unset,
                        SameSite::None => StoredSameSite::None,
                        SameSite::Lax => StoredSameSite::Lax,
                        SameSite::Strict => StoredSameSite::Strict,
                    },
                })
                .collect(),
            hints: StoredHints {
                language: s.hints.language.clone(),
                timezone: s.hints.timezone.clone(),
                screen: s.hints.screen,
                cores: s.hints.cores,
                os: s.hints.os.clone(),
                user_agent: s.hints.user_agent.clone(),
            },
            preferred_profile_id: s.preferred_profile_id.clone(),
        }
    }
}

impl From<StoredTransfer> for StagedTransfer {
    fn from(s: StoredTransfer) -> Self {
        Self {
            id: s.id,
            created_at_unix: s.created_at_unix,
            source_url: s.source_url,
            domains: s
                .domains
                .into_iter()
                .map(|d| StagedDomainSummary {
                    domain: d.domain,
                    cookie_count: d.cookie_count,
                    http_only_count: d.http_only_count,
                    secure_count: d.secure_count,
                    auth_cookie_count: d.auth_cookie_count,
                })
                .collect(),
            cookies: s
                .cookies
                .into_iter()
                .map(|c| TransferCookie {
                    domain: c.domain,
                    host_only: c.host_only,
                    path: c.path,
                    name: c.name,
                    value: c.value,
                    expiry: c.expiry,
                    session: c.session,
                    secure: c.secure,
                    http_only: c.http_only,
                    same_site: match c.same_site {
                        StoredSameSite::Unset => SameSite::Unset,
                        StoredSameSite::None => SameSite::None,
                        StoredSameSite::Lax => SameSite::Lax,
                        StoredSameSite::Strict => SameSite::Strict,
                    },
                })
                .collect(),
            hints: DeviceHints {
                language: s.hints.language,
                timezone: s.hints.timezone,
                screen: s.hints.screen,
                cores: s.hints.cores,
                os: s.hints.os,
                user_agent: s.hints.user_agent,
            },
            preferred_profile_id: s.preferred_profile_id,
        }
    }
}
