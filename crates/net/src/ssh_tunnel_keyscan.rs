//! Probing an `SSH` server's host key with `ssh-keyscan`, for the person to
//! confirm its fingerprint before an exit or entry pins it (ADR 0034).

use std::ffi::OsStr;
use std::process::Stdio;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::{Digest as _, Sha256};

use super::ops::{clean_command, sanitize_diagnostic};
use super::{ProbedHostKey, SshTunnelError, validate_host_port};

fn key_type_rank(key_type: &str) -> Option<u8> {
    match key_type {
        "ssh-ed25519" => Some(0),
        "sk-ssh-ed25519@openssh.com" => Some(1),
        "ecdsa-sha2-nistp256" => Some(2),
        "sk-ecdsa-sha2-nistp256@openssh.com" => Some(3),
        "ecdsa-sha2-nistp384" => Some(4),
        "ecdsa-sha2-nistp521" => Some(5),
        "ssh-rsa" => Some(6),
        _ => None,
    }
}

pub(super) fn parse_keyscan_output(stdout: &str) -> Result<ProbedHostKey, SshTunnelError> {
    let mut best: Option<(u8, ProbedHostKey)> = None;
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(_host), Some(key_type), Some(blob_b64)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Some(rank) = key_type_rank(key_type) else {
            continue;
        };
        let Ok(decoded) = STANDARD.decode(blob_b64) else {
            continue;
        };
        if decoded.is_empty() || best.as_ref().is_some_and(|(best_rank, _)| rank >= *best_rank) {
            continue;
        }
        let digest = Sha256::digest(&decoded);
        let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(digest));
        best = Some((
            rank,
            ProbedHostKey {
                key_type: key_type.to_owned(),
                host_key: format!("{key_type} {blob_b64}"),
                fingerprint,
            },
        ));
    }
    best.map(|(_, key)| key).ok_or_else(|| {
        SshTunnelError::InvalidHostKey("no valid supported host key in ssh-keyscan output".to_owned())
    })
}

/// The preferred host key in what `ssh-keyscan` printed elsewhere (on the server a
/// profile runs on, so the probe leaves from where its tunnel will).
pub fn host_key_from_keyscan(stdout: &str) -> Result<ProbedHostKey, SshTunnelError> {
    if stdout
        .lines()
        .map(str::trim)
        .all(|l| l.is_empty() || l.starts_with('#'))
    {
        return Err(SshTunnelError::KeyscanFailed(
            "no host keys returned by ssh-keyscan on the server".to_owned(),
        ));
    }
    parse_keyscan_output(stdout)
}

/// Probes an `SSH` server's public host key via `ssh-keyscan` and computes its
/// `OpenSSH` `SHA256:<base64>` fingerprint for explicit TOFU confirmation.
pub fn probe_ssh_host_key(host: &str, port: u16) -> Result<ProbedHostKey, SshTunnelError> {
    validate_host_port(host, port)?;
    let out = clean_command(OsStr::new("ssh-keyscan"))
        .args([
            "-T",
            "10",
            "-p",
            &port.to_string(),
            "-t",
            "ed25519,ecdsa,rsa",
            "--",
            host,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| SshTunnelError::KeyscanFailed(format!("failed to run ssh-keyscan: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let has_key_lines = stdout
        .lines()
        .map(str::trim)
        .any(|l| !l.is_empty() && !l.starts_with('#'));
    if has_key_lines {
        return parse_keyscan_output(&stdout);
    }
    let stderr = sanitize_diagnostic(&String::from_utf8_lossy(&out.stderr));
    let detail = if stderr.is_empty() {
        "no host keys returned by ssh-keyscan".to_owned()
    } else {
        stderr
    };
    Err(SshTunnelError::KeyscanFailed(detail))
}
