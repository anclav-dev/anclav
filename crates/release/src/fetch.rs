//! Asking the address for its newest release: the pointer, the manifest and
//! its signature, checked against the built-in key and pin. Every request goes
//! straight from this computer (or through the proxy the caller names), never
//! through a profile's exit: the image is the same for everyone and says
//! nothing of a profile.

use std::path::Path;
use std::time::Duration;

use ureq::Agent;

use crate::error::ReleaseError;
use crate::manifest::{RELEASE_FILE, Release, SIGNATURE_FILE, sha256_hex};
use crate::proxy::{host_tls_config, resolve_host_proxy};
use crate::trust::Trust;

/// ureq's own limit, named: what a CDN's hops to the file take.
const MAX_REDIRECTS: u32 = 10;
#[cfg(target_arch = "x86_64")]
pub(crate) const LATEST_FILE: &str = "latest-x86_64";
#[cfg(not(target_arch = "x86_64"))]
pub(crate) const LATEST_FILE: &str = "latest";
/// A server that does not even connect in this long is down for now.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// No byte for this long: the connection is gone (a slow link still moves).
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The small files' limits: a pointer, a manifest, a signature.
const LATEST_MAX: u64 = 256;
const MANIFEST_MAX: u64 = 64 * 1024;
const SIGNATURE_MAX: u64 = 1024;

/// The releases at one address.
#[derive(Debug)]
pub struct Releases {
    pub(crate) agent: Agent,
    pub(crate) base: String,
    trust: Trust,
    /// Free bytes on the volume holding a path; `None`: not known. A field so
    /// that tests can fill a volume.
    pub(crate) free_space: fn(&Path) -> Option<u64>,
}

impl Releases {
    /// `base` is the address (`https://…`; plain `http://` to loopback is
    /// compiled in for tests only); `proxy`, when given, overrides the host's
    /// configured proxy (`ANCLAV_HOST_PROXY`, standard proxy env vars, and on
    /// macOS the system proxy).
    pub fn new(base: &str, proxy: Option<&str>, trust: Trust) -> Result<Self, ReleaseError> {
        #[cfg(not(any(test, feature = "test-server")))]
        let (base, https_only, max_redirects) = (parse_base(base)?, true, MAX_REDIRECTS);
        #[cfg(any(test, feature = "test-server"))]
        let (base, https_only, max_redirects) = {
            let (base, secure) = parse_base(base)?;
            (base, secure, if secure { MAX_REDIRECTS } else { 0 })
        };
        let proxy = resolve_host_proxy(proxy, https_only)
            .map_err(|e| ReleaseError::Malformed(format!("proxy: {e}")))?;
        let agent = Agent::config_builder()
            .tls_config(host_tls_config())
            .proxy(proxy)
            // Nothing leaves over plain HTTP, a redirect included; loopback in
            // tests follows none.
            .https_only(https_only)
            .max_redirects(max_redirects)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_per_read(Some(READ_TIMEOUT))
            .build()
            .new_agent();
        Ok(Self {
            agent,
            base,
            trust,
            free_space: volume_free_bytes,
        })
    }

    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }

    /// The newest release this app can run: the one `latest` names, or, when
    /// that one is for another version of the app, the release this build was
    /// made with.
    pub fn offer(&self, guest_protocol: u32) -> Result<Release, ReleaseError> {
        let latest = match self.small(LATEST_FILE, LATEST_MAX) {
            Ok(bytes) => bytes,
            // GitHub Releases serves assets under `<base>/<tag>/<file>`, so a
            // `latest` release carries the pointer at `<base>/latest/latest`.
            Err(ReleaseError::NotPublished(_)) => {
                self.small(&format!("{LATEST_FILE}/{LATEST_FILE}"), LATEST_MAX)?
            }
            Err(e) => return Err(e),
        };
        let id = String::from_utf8(latest)
            .map_err(|_| ReleaseError::Malformed("latest".into()))?
            .trim()
            .to_owned();
        if !anclav_domain::is_image_id(&id) {
            return Err(ReleaseError::Malformed(format!("latest names {id:?}")));
        }
        let newest = self.release(&id)?;
        if newest.guest_protocol == guest_protocol {
            return Ok(newest);
        }
        if let Some(pin) = self.trust.pin.as_ref().filter(|p| p.image != id) {
            match self.release(&pin.image) {
                Ok(pinned) if pinned.guest_protocol == guest_protocol => return Ok(pinned),
                Ok(_) | Err(ReleaseError::NotPublished(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Err(ReleaseError::OtherVersion {
            published: newest.guest_protocol,
            wanted: guest_protocol,
        })
    }

    /// The release of `image`, its signature checked (and its hash, when it is
    /// the pinned one).
    pub fn release(&self, image: &str) -> Result<Release, ReleaseError> {
        if !anclav_domain::is_image_id(image) {
            return Err(ReleaseError::Malformed(format!("image {image:?}")));
        }
        let bytes = self.small(&format!("{image}/{RELEASE_FILE}"), MANIFEST_MAX)?;
        let sig = self.small(&format!("{image}/{SIGNATURE_FILE}"), SIGNATURE_MAX)?;
        let sig = String::from_utf8(sig).map_err(|_| ReleaseError::BadSignature)?;
        let release = self.trust.key.verify(&bytes, &sig)?;
        if let Some(pin) = self.trust.pin.as_ref().filter(|p| p.image == image)
            && sha256_hex(&bytes) != pin.sha256
        {
            return Err(ReleaseError::NotPinned);
        }
        if release.image != image {
            return Err(ReleaseError::Malformed(format!(
                "{image} names {}",
                release.image
            )));
        }
        release.check_arch(std::env::consts::ARCH)?;
        Ok(release)
    }

    /// A small file, whole; a missing one means nothing is published there.
    fn small(&self, path: &str, limit: u64) -> Result<Vec<u8>, ReleaseError> {
        let response = self.agent.get(self.url(path)).call();
        let mut response = match response {
            Err(ureq::Error::StatusCode(404)) => return Err(ReleaseError::NotPublished(self.base.clone())),
            r => not_redirected(r?)?,
        };
        Ok(response.body_mut().with_config().limit(limit).read_to_vec()?)
    }
}

/// An answer that is not a redirect nobody followed (see `new`: an address on
/// this computer follows none, so what it redirects to is never asked).
pub(crate) fn not_redirected(
    response: ureq::http::Response<ureq::Body>,
) -> Result<ureq::http::Response<ureq::Body>, ReleaseError> {
    if response.status().is_redirection() {
        return Err(ReleaseError::Network(
            "the address redirects, which is not followed".into(),
        ));
    }
    Ok(response)
}

/// Parses `base` as a URI without query or userinfo and with a non-empty host.
fn parse_uri(base: &str) -> Result<(String, ureq::http::Uri), ReleaseError> {
    let base = base.trim().trim_end_matches('/');
    let malformed = || ReleaseError::Malformed(format!("address {base:?}"));
    let uri: ureq::http::Uri = base.parse().map_err(|_| malformed())?;
    if uri.query().is_some() {
        return Err(malformed());
    }
    let authority = uri.authority().ok_or_else(malformed)?;
    if authority.as_str().contains('@') {
        return Err(malformed());
    }
    let host = uri.host().filter(|h| !h.is_empty()).ok_or_else(malformed)?;
    // Reject trailing junk (e.g. `[::1]example.com`) or non-canonical ports.
    let expected = match authority.port_u16() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    if authority.as_str() != expected {
        return Err(malformed());
    }
    Ok((base.to_owned(), uri))
}

#[cfg(not(any(test, feature = "test-server")))]
fn parse_base(base: &str) -> Result<String, ReleaseError> {
    let (base, uri) = parse_uri(base)?;
    if uri.scheme_str() != Some("https") {
        return Err(ReleaseError::Malformed(format!("address {base:?}")));
    }
    Ok(base)
}

#[cfg(any(test, feature = "test-server"))]
fn parse_base(base: &str) -> Result<(String, bool), ReleaseError> {
    let (base, uri) = parse_uri(base)?;
    let host = uri.host().unwrap_or_default();
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") if is_loopback_host(host) => false,
        _ => return Err(ReleaseError::Malformed(format!("address {base:?}"))),
    };
    Ok((base, secure))
}

/// `localhost` or a loopback IP address (`http::Uri::host()` keeps brackets on IPv6).
#[cfg(any(test, feature = "test-server"))]
fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let ip = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    ip.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback())
}

/// The free bytes of the volume holding `dir` (what a user may write).
fn volume_free_bytes(dir: &Path) -> Option<u64> {
    let fs = rustix::fs::statvfs(dir).ok()?;
    Some(fs.f_frsize.saturating_mul(fs.f_bavail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::tests::{artifact, release};
    use crate::manifest::{Packing, SigningKey};
    use crate::test_server::TestServer;

    #[test]
    fn latest_falls_back_to_nested_github_releases_pointer() {
        let image = "debian-13-20261210t071538z";
        let (key, _) = SigningKey::generate().unwrap();
        let r = release(vec![artifact("vmlinuz", b"kernel", Packing::None)]);
        let bytes = r.to_bytes().unwrap();
        let sig = key.sign(&bytes);
        let ptr = format!("{image}\n");
        let nested = format!("{LATEST_FILE}/{LATEST_FILE}");
        let server = TestServer::start(&[
            (nested.as_str(), ptr.as_bytes()),
            (&format!("{image}/{RELEASE_FILE}"), &bytes),
            (&format!("{image}/{SIGNATURE_FILE}"), sig.as_bytes()),
        ]);
        let trust = Trust {
            key: key.public_key(),
            pin: None,
        };
        let rel = Releases::new(&server.base, None, trust).unwrap();
        assert_eq!(rel.offer(7).unwrap(), r);
    }
}
