//! Fetches Firefox extensions (`.xpi`) from Mozilla Add-ons (`addons.mozilla.org`)
//! over HTTPS (rustls + Mozilla `WebPki` roots) and verifies their SHA-256 digest
//! against the AMO v5 API response.

use std::time::Duration;

use anclav_app::{AdapterError, AddonFetcher, FetchedAddon};
use anclav_domain::{ADDON_BYTES_MAX, AddonError, is_sha256_hex, parse_amo_slug, sha256_hex};
use ureq::Agent;

use crate::proxy::{ProxyConfigError, host_tls_config, resolve_host_proxy};

const AMO_API_BASE: &str = "https://addons.mozilla.org/api/v5/addons/addon";
const AMO_DOWNLOAD_PREFIX: &str = "https://addons.mozilla.org/";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const GLOBAL_TIMEOUT: Duration = Duration::from_secs(120);
const META_MAX: u64 = 1024 * 1024;
const MAX_REDIRECTS: u32 = 5;

/// HTTPS fetcher for Mozilla Add-ons (`addons.mozilla.org`).
#[derive(Debug, Clone, Default)]
pub struct AmoFetcher;

impl AmoFetcher {
    pub fn new() -> Self {
        Self
    }

    fn build_agent() -> Result<Agent, ProxyConfigError> {
        let proxy = resolve_host_proxy(None, true)?;
        Ok(Agent::config_builder()
            .tls_config(host_tls_config())
            .proxy(proxy)
            .https_only(true)
            .max_redirects(MAX_REDIRECTS)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .timeout_global(Some(GLOBAL_TIMEOUT))
            .build()
            .new_agent())
    }
}

impl AddonFetcher for AmoFetcher {
    fn fetch_amo(&self, slug: &str) -> Result<FetchedAddon, AdapterError> {
        let slug = parse_amo_slug(slug)?;
        let agent = Self::build_agent()?;
        let api_url = format!("{AMO_API_BASE}/{slug}/");
        let mut resp = agent
            .get(&api_url)
            .call()
            .map_err(|e| format!("Mozilla Add-ons lookup failed: {e}"))?;
        let meta_bytes = resp
            .body_mut()
            .with_config()
            .limit(META_MAX)
            .read_to_vec()
            .map_err(|e| format!("read Mozilla Add-ons response: {e}"))?;
        let (download_url, expected_sha256) = parse_amo_metadata(&meta_bytes)?;
        let mut xpi_resp = agent
            .get(&download_url)
            .call()
            .map_err(|e| format!("download extension package: {e}"))?;
        let bytes = xpi_resp
            .body_mut()
            .with_config()
            .limit(ADDON_BYTES_MAX as u64 + 1)
            .read_to_vec()
            .map_err(|e| format!("read extension package: {e}"))?;
        if bytes.len() > ADDON_BYTES_MAX {
            return Err(Box::new(AddonError::TooLarge));
        }
        let actual = sha256_hex(&bytes);
        if actual != expected_sha256 {
            return Err(Box::new(AddonError::HashMismatch));
        }
        Ok(FetchedAddon {
            bytes,
            sha256: actual,
        })
    }
}

/// Parses `current_version.file.{url, hash}` from AMO v5 JSON metadata.
fn parse_amo_metadata(
    json_bytes: &[u8],
) -> Result<(String, String), Box<dyn std::error::Error + Send + Sync>> {
    let val: serde_json::Value =
        serde_json::from_slice(json_bytes).map_err(|_| Box::new(AddonError::BadSource))?;
    let file = val
        .get("current_version")
        .and_then(|v| v.get("file"))
        .ok_or_else(|| Box::new(AddonError::BadSource))?;
    let url = file
        .get("url")
        .and_then(serde_json::Value::as_str)
        .filter(|u| u.starts_with(AMO_DOWNLOAD_PREFIX))
        .ok_or_else(|| Box::new(AddonError::BadSource))?;
    let hash = file
        .get("hash")
        .and_then(serde_json::Value::as_str)
        .and_then(|h| h.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .filter(|h| is_sha256_hex(h))
        .ok_or_else(|| Box::new(AddonError::HashMismatch))?;
    Ok((url.to_owned(), hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_amo_v5_metadata_and_rejects_http_or_bad_hash() {
        let hash = "a".repeat(64);
        let ok = format!(
            r#"{{"current_version":{{"file":{{"url":"https://addons.mozilla.org/firefox/downloads/file/1/ext.xpi","hash":"sha256:{hash}"}}}}}}"#
        );
        let (url, got) = parse_amo_metadata(ok.as_bytes()).unwrap();
        assert!(url.starts_with(AMO_DOWNLOAD_PREFIX));
        assert_eq!(got, hash);

        let http_only = ok.replace("https://", "http://");
        assert!(parse_amo_metadata(http_only.as_bytes()).is_err());

        let wrong_host = ok.replace("addons.mozilla.org", "evil.example");
        assert!(parse_amo_metadata(wrong_host.as_bytes()).is_err());

        let md5 = ok.replace("sha256:", "md5:");
        assert!(parse_amo_metadata(md5.as_bytes()).is_err());
    }
}
