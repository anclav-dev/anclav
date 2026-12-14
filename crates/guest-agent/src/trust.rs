//! The host's authority for this boot, trusted in the machine (ADR 0025): its
//! certificate where Debian keeps local authorities (so the person's own
//! `update-ca-certificates` keeps it), added to the system's bundle in place of
//! the one of the boot before, and the variables the tools read their roots
//! from, for every session. A boot without one takes the last one out.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::EnvVar;
use anclav_guest_protocol::{GuestMessage, send};
use anyhow::{Context, Result};

use crate::system::write_if_changed;

/// This boot's authority, for Node and Bun (they add it to their own roots);
/// in `/run`, so the sessions' variables name it only while it is current.
const RUN_DIR: &str = "/run/tls";
const RUN_CERT: &str = "/run/tls/ca.pem";
/// Where Debian keeps local authorities: `update-ca-certificates` adds them.
const LOCAL_CERT: &str = "/usr/local/share/ca-certificates/local-root-ca.crt";
/// Where `update-ca-certificates` links local authorities and their OpenSSL hashes.
const CERTS_DIR: &str = "/etc/ssl/certs";
const LOCAL_CERT_PEM_NAME: &str = "local-root-ca.pem";
/// Debian's bundle, which OpenSSL, curl, Go, Python and most others read.
const BUNDLE: &str = "/etc/ssl/certs/ca-certificates.crt";
const DIR_MODE: u32 = 0o755;
const FILE_MODE: u32 = 0o644;

fn is_pem(text: &str) -> bool {
    let t = text.trim();
    t.starts_with("-----BEGIN CERTIFICATE-----")
        && t.ends_with("-----END CERTIFICATE-----")
        && t.matches("-----BEGIN").count() == 1
}

/// The bundle with `old` taken out and `new` added, each at most once.
fn bundle_with(bundle: &str, old: Option<&str>, new: Option<&str>) -> String {
    let mut text = bundle.to_owned();
    for pem in [old, new]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        text = text.replace(&format!("{pem}\n"), "").replace(pem, "");
    }
    let mut text = text.trim_end().to_owned();
    text.push('\n');
    if let Some(pem) = new {
        text.push_str(pem.trim());
        text.push('\n');
    }
    text
}

fn write(path: &str, content: &str) -> Result<()> {
    if let Some(dir) = Path::new(path).parent() {
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        fs::set_permissions(dir, fs::Permissions::from_mode(DIR_MODE))?;
    }
    write_if_changed(Path::new(path), content)?;
    fs::set_permissions(path, fs::Permissions::from_mode(FILE_MODE))
        .with_context(|| format!("set the mode of {path}"))
}

/// Removes a file if present; ignores `NotFound`.
fn remove_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Defensively removes `local_pem_name`, any hash symlink inside `certs_dir`
/// pointing to it, and `run_cert` so no stale trust entry survives a boot
/// without a journal CA.
fn cleanup_stale_trust_files(certs_dir: &Path, local_pem_name: &str, run_cert: &Path) -> Result<()> {
    remove_if_exists(run_cert)?;
    let local_pem_path = certs_dir.join(local_pem_name);
    remove_if_exists(&local_pem_path)?;
    let Ok(entries) = fs::read_dir(certs_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(target) = fs::read_link(&path)
            && target.file_name().is_some_and(|name| name == local_pem_name)
        {
            remove_if_exists(&path)?;
        }
    }
    Ok(())
}

/// Trusts `pem` (this boot's authority), or nothing new (none: the last one goes).
pub fn apply(pem: Option<&str>) -> Result<()> {
    if let Some(p) = pem {
        anyhow::ensure!(is_pem(p), "the authority is not one PEM certificate");
    }
    let old = fs::read_to_string(LOCAL_CERT).ok();
    if old.is_none() && pem.is_none() {
        return cleanup_stale_trust_files(Path::new(CERTS_DIR), LOCAL_CERT_PEM_NAME, Path::new(RUN_CERT));
    }
    let bundle = fs::read_to_string(BUNDLE).with_context(|| format!("read {BUNDLE}"))?;
    write(BUNDLE, &bundle_with(&bundle, old.as_deref(), pem))?;
    if let Some(p) = pem {
        let p = format!("{}\n", p.trim());
        write(LOCAL_CERT, &p)?;
        write(RUN_CERT, &p)?;
        fs::set_permissions(RUN_DIR, fs::Permissions::from_mode(DIR_MODE))?;
    } else {
        remove_if_exists(Path::new(LOCAL_CERT)).context("remove the last authority")?;
        cleanup_stale_trust_files(Path::new(CERTS_DIR), LOCAL_CERT_PEM_NAME, Path::new(RUN_CERT))?;
    }
    Ok(())
}

/// [`apply`], then the host told once the authority is trusted; a failure is the
/// journal's only (connections then pass unread), never the boot's.
pub fn apply_and_tell(writer: &mut impl std::io::Write, pem: Option<&str>) -> Result<()> {
    match apply(pem) {
        Ok(()) if pem.is_some() => send(writer, &GuestMessage::Trusted)?,
        Ok(()) => {}
        Err(e) => eprintln!("guest-agent: authority not trusted: {e:#}"),
    }
    Ok(())
}

/// The sessions' variables that point the tools at the roots, while this
/// boot's authority is trusted; none otherwise.
pub fn environment() -> Vec<EnvVar> {
    if !Path::new(RUN_CERT).exists() {
        return Vec::new();
    }
    [
        ("NODE_EXTRA_CA_CERTS", RUN_CERT),
        ("SSL_CERT_FILE", BUNDLE),
        ("REQUESTS_CA_BUNDLE", BUNDLE),
        ("CODEX_CA_CERTIFICATE", BUNDLE),
    ]
    .into_iter()
    .filter_map(|(k, v)| EnvVar::new(k, v).ok())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----";
    const B: &str = "-----BEGIN CERTIFICATE-----\nBBBB\n-----END CERTIFICATE-----";
    const SYSTEM: &str = "-----BEGIN CERTIFICATE-----\nSYS\n-----END CERTIFICATE-----\n";

    #[test]
    fn only_one_certificate_is_taken() {
        assert!(is_pem(A));
        assert!(!is_pem(&format!("{A}\n{A}")));
        assert!(!is_pem(
            "-----BEGIN PRIVATE KEY-----\nx\n-----END PRIVATE KEY-----"
        ));
    }

    #[test]
    fn a_new_boot_replaces_the_last_authority_in_the_bundle_and_none_takes_it_out() {
        let first = bundle_with(SYSTEM, None, Some(A));
        assert_eq!(first, format!("{SYSTEM}{A}\n"));
        let second = bundle_with(&first, Some(A), Some(B));
        assert_eq!(second, format!("{SYSTEM}{B}\n"));
        assert_eq!(bundle_with(&second, Some(B), None), SYSTEM);
        // The person's own update-ca-certificates put it in already: once only.
        assert_eq!(
            bundle_with(&format!("{SYSTEM}{B}\n"), Some(B), Some(B)),
            format!("{SYSTEM}{B}\n")
        );
    }

    #[test]
    fn none_cleanup_removes_local_pem_hash_symlinks_and_run_cert() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let certs = dir.path().join("certs");
        let run_cert = dir.path().join("run-ca.pem");
        fs::create_dir_all(&certs).unwrap();

        let local_pem = certs.join(LOCAL_CERT_PEM_NAME);
        let rel_hash = certs.join("deadbeef.0");
        let abs_hash = certs.join("cafebabe.0");
        let other_cert = certs.join("system-root.pem");
        let other_hash = certs.join("11223344.0");

        fs::write(&local_pem, A).unwrap();
        fs::write(&run_cert, A).unwrap();
        fs::write(&other_cert, SYSTEM).unwrap();
        symlink(LOCAL_CERT_PEM_NAME, &rel_hash).unwrap();
        symlink(&local_pem, &abs_hash).unwrap();
        symlink("system-root.pem", &other_hash).unwrap();

        cleanup_stale_trust_files(&certs, LOCAL_CERT_PEM_NAME, &run_cert).unwrap();

        assert!(!local_pem.exists());
        assert!(!rel_hash.exists() && fs::symlink_metadata(&rel_hash).is_err());
        assert!(!abs_hash.exists() && fs::symlink_metadata(&abs_hash).is_err());
        assert!(!run_cert.exists());
        assert!(other_cert.exists());
        assert!(other_hash.exists());
    }
}
