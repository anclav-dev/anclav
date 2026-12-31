//! Pure validation, host-key fingerprinting, and URL parsing for [`super::SshExit`].

use std::net::{IpAddr, Ipv6Addr};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD as BASE64_STD, STANDARD_NO_PAD as BASE64_NO_PAD};
use sha2::{Digest as _, Sha256};

use super::{DEFAULT_SSH_PORT, MAX_SSH_PASSPHRASE_BYTES, MAX_SSH_PRIVATE_KEY_BYTES, SshExitError};

/// Maximum DNS hostname length (RFC 1035).
const SSH_HOST_MAX: usize = 253;
/// Maximum DNS label length (RFC 1035).
const DNS_LABEL_MAX: usize = 63;
/// Maximum SSH username length.
const SSH_USER_MAX: usize = 64;
/// Maximum accepted byte length of a single OpenSSH public host key line.
const SSH_HOST_KEY_MAX: usize = 8192;

/// Known OpenSSH public host key algorithms accepted for pinning.
const ALLOWED_HOST_KEY_TYPES: &[&str] = &[
    "ssh-ed25519",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "ssh-rsa",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

pub(super) fn validate_all_fields(
    host: &str,
    port: u16,
    user: &str,
    host_key: &str,
    private_key: &str,
    passphrase: Option<&str>,
) -> Result<String, SshExitError> {
    validate_ssh_host(host)?;
    validate_ssh_port(port)?;
    validate_ssh_user(user)?;
    let (canonical_key, _) = validate_ssh_host_key(host_key)?;
    validate_ssh_private_key(private_key)?;
    if let Some(pass) = passphrase {
        validate_ssh_passphrase(pass)?;
    }
    Ok(canonical_key)
}

pub(super) fn format_known_hosts_line(host: &str, port: u16, host_key: &str) -> String {
    let key =
        validate_ssh_host_key(host_key).map_or_else(|_| host_key.to_owned(), |(canonical, _)| canonical);
    if port == DEFAULT_SSH_PORT {
        format!("{host} {key}")
    } else {
        format!("[{host}]:{port} {key}")
    }
}

pub(super) fn format_endpoint_label(user: &str, host: &str, port: u16) -> String {
    let host_part = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    if port == DEFAULT_SSH_PORT {
        format!("ssh://{user}@{host_part}")
    } else {
        format!("ssh://{user}@{host_part}:{port}")
    }
}

/// Canonicalizes a validated SSH host: DNS names are lowercased, IPv6 literals
/// are normalized to RFC 5952 form, and IPv4-mapped IPv6 literals
/// (`::ffff:a.b.c.d`) are collapsed to their canonical IPv4 form so routing and
/// login-user checks cannot be bypassed with alternate spellings.
pub(super) fn canonicalize_ssh_host(host: &str) -> String {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V6(v6)) => v6
            .to_ipv4_mapped()
            .map_or(IpAddr::V6(v6), IpAddr::V4)
            .to_string(),
        Ok(IpAddr::V4(v4)) => v4.to_string(),
        Err(_) => host.to_ascii_lowercase(),
    }
}

/// Validates an SSH hostname or IP address without brackets.
pub fn validate_ssh_host(host: &str) -> Result<(), SshExitError> {
    if host.is_empty() || host.len() > SSH_HOST_MAX || host.starts_with('-') || host.trim() != host {
        return Err(SshExitError::InvalidHost);
    }
    if !host.is_ascii()
        || host.bytes().any(|b| {
            b.is_ascii_control()
                || b.is_ascii_whitespace()
                || matches!(b, b'\'' | b'"' | b'%' | b'/' | b'\\' | b'@' | b';')
        })
    {
        return Err(SshExitError::InvalidHost);
    }
    if host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    let labels_ok = host.split('.').all(|label| {
        (1..=DNS_LABEL_MAX).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    if labels_ok {
        Ok(())
    } else {
        Err(SshExitError::InvalidHost)
    }
}

/// Validates an SSH TCP port (`1..=65535`).
pub const fn validate_ssh_port(port: u16) -> Result<(), SshExitError> {
    if port == 0 {
        Err(SshExitError::InvalidPort)
    } else {
        Ok(())
    }
}

/// Validates an SSH login username (`1..=64` ASCII `[A-Za-z0-9._-]`, no leading `-`).
pub fn validate_ssh_user(user: &str) -> Result<(), SshExitError> {
    let ok = (1..=SSH_USER_MAX).contains(&user.len())
        && !user.starts_with('-')
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(SshExitError::InvalidUser)
    }
}

/// Validates and normalizes an OpenSSH public host key line to `<key-type> <base64>`
/// (stripping any optional trailing comment) and returns `(canonical_key, fingerprint)`.
pub fn validate_ssh_host_key(key: &str) -> Result<(String, String), SshExitError> {
    if key.is_empty() || key.len() > SSH_HOST_KEY_MAX || key.chars().any(char::is_control) {
        return Err(SshExitError::InvalidHostKey);
    }
    let trimmed = key.trim();
    let mut parts = trimmed.split_ascii_whitespace();
    let Some(key_type) = parts.next() else {
        return Err(SshExitError::InvalidHostKey);
    };
    let Some(b64) = parts.next() else {
        return Err(SshExitError::InvalidHostKey);
    };
    if !ALLOWED_HOST_KEY_TYPES.contains(&key_type) {
        return Err(SshExitError::InvalidHostKey);
    }
    let Ok(blob) = BASE64_STD.decode(b64) else {
        return Err(SshExitError::InvalidHostKey);
    };
    if !has_matching_rfc4253_header(&blob, key_type) {
        return Err(SshExitError::InvalidHostKey);
    }
    let digest = Sha256::digest(&blob);
    let fingerprint = format!("SHA256:{}", BASE64_NO_PAD.encode(digest));
    Ok((format!("{key_type} {b64}"), fingerprint))
}

/// Checks that an OpenSSH public-key wire blob starts with the RFC 4253
/// big-endian u32 length-prefixed algorithm name matching `key_type`, followed
/// by non-empty key material.
fn has_matching_rfc4253_header(blob: &[u8], key_type: &str) -> bool {
    let Some((len_bytes, rest)) = blob.split_at_checked(4) else {
        return false;
    };
    let Ok(len_arr) = <[u8; 4]>::try_from(len_bytes) else {
        return false;
    };
    let Ok(algo_len) = usize::try_from(u32::from_be_bytes(len_arr)) else {
        return false;
    };
    let expected = key_type.as_bytes();
    algo_len == expected.len() && rest.len() > algo_len && &rest[..algo_len] == expected
}

/// Computes the OpenSSH `SHA256:<base64>` fingerprint of a valid public host key line.
pub fn ssh_host_key_fingerprint(key: &str) -> Result<String, SshExitError> {
    validate_ssh_host_key(key).map(|(_, fp)| fp)
}

/// Validates a PEM or OpenSSH private key string (non-empty, bounded, no NUL bytes).
pub fn validate_ssh_private_key(key: &str) -> Result<(), SshExitError> {
    let trimmed = key.trim();
    if trimmed.is_empty() || key.len() > MAX_SSH_PRIVATE_KEY_BYTES || key.as_bytes().contains(&0) {
        return Err(SshExitError::InvalidPrivateKey);
    }
    let markers_ok = trimmed
        .find("-----BEGIN ")
        .zip(trimmed.rfind("-----END "))
        .is_some_and(|(begin, end)| begin < end)
        && trimmed.contains("PRIVATE KEY-----");
    if markers_ok {
        Ok(())
    } else {
        Err(SshExitError::InvalidPrivateKey)
    }
}

/// Validates an SSH private-key passphrase (bounded, single-line without control characters).
pub fn validate_ssh_passphrase(pass: &str) -> Result<(), SshExitError> {
    if pass.len() > MAX_SSH_PASSPHRASE_BYTES || pass.chars().any(char::is_control) {
        return Err(SshExitError::InvalidPassphrase);
    }
    Ok(())
}

/// Parses an `ssh://user@host[:port]` URL (supporting bracketed IPv6 such as
/// `ssh://user@[::1]:2222`) into `(user, lowercase_host, port)`.
///
/// Rejects embedded passwords, paths, query strings, fragments, and invalid fields.
pub fn parse_ssh_exit_url(url: &str) -> Result<(String, String, u16), SshExitError> {
    let s = url.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return Err(SshExitError::InvalidUrl);
    }
    let Some((scheme, rest)) = s.split_once("://") else {
        return Err(SshExitError::InvalidUrl);
    };
    if !scheme.eq_ignore_ascii_case("ssh") || rest.contains(['/', '?', '#']) {
        return Err(SshExitError::InvalidUrl);
    }
    let Some((user, hostport)) = rest.split_once('@') else {
        return Err(SshExitError::InvalidUrl);
    };
    if user.contains(':') || hostport.contains('@') {
        return Err(SshExitError::InvalidUrl);
    }
    validate_ssh_user(user)?;
    let (host, port) = parse_ssh_hostport(hostport)?;
    Ok((user.to_owned(), canonicalize_ssh_host(host), port))
}

fn parse_ssh_hostport(hostport: &str) -> Result<(&str, u16), SshExitError> {
    if let Some(inner) = hostport.strip_prefix('[') {
        let Some((host, after)) = inner.split_once(']') else {
            return Err(SshExitError::InvalidUrl);
        };
        if host.parse::<Ipv6Addr>().is_err() {
            return Err(SshExitError::InvalidHost);
        }
        let port = if after.is_empty() {
            DEFAULT_SSH_PORT
        } else if let Some(port_str) = after.strip_prefix(':') {
            parse_port_str(port_str)?
        } else {
            return Err(SshExitError::InvalidUrl);
        };
        return Ok((host, port));
    }
    let colon_count = hostport.bytes().filter(|&b| b == b':').count();
    if colon_count > 1 {
        return Err(SshExitError::InvalidUrl);
    }
    let (host, port) = if let Some((h, p)) = hostport.split_once(':') {
        (h, parse_port_str(p)?)
    } else {
        (hostport, DEFAULT_SSH_PORT)
    };
    validate_ssh_host(host)?;
    Ok((host, port))
}

fn parse_port_str(s: &str) -> Result<u16, SshExitError> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SshExitError::InvalidPort);
    }
    let port: u16 = s.parse().map_err(|_| SshExitError::InvalidPort)?;
    validate_ssh_port(port)?;
    Ok(port)
}
