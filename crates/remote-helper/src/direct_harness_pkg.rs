//! Package download, digest verification, hardened unpacking, inner launcher
//! generation, and old-version pruning for `DirectHost` VPS harnesses (ADR 0032).

use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anclav_domain::{Digest, Install, Packing, shell_quote_single};
use anyhow::{Context, Result, bail};

use crate::direct_tools::{remove_if_present, write_if_changed};

pub(super) const LAUNCH_PREFIX: &str = ".anclav-launch-";
pub(super) const EXEC_MODE: u32 = 0o755;

struct StageGuard(Option<PathBuf>);

impl StageGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_dir_all(path);
        }
    }
}

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
const ELF_LITTLE_ENDIAN: u8 = 1;
const EM_X86_64: u16 = 62;
const EM_AARCH64: u16 = 183;

/// Ensures `dest` contains the verified unpacked package, skipping download/unpack
/// when `dest` already exists with all expected native command targets (fast relink).
pub(super) fn ensure_package_unpacked(
    dest: &Path,
    pkg: &Install,
    url: &str,
    digest: &Digest,
    packing: &Packing,
) -> Result<()> {
    if dest.is_dir()
        && pkg.commands.iter().all(|(_, inner)| {
            let path = dest.join(inner.as_str());
            path.is_file() && command_matches_host_arch(&path)
        })
    {
        return Ok(());
    }
    let pkg_root = dest
        .parent()
        .ok_or_else(|| anyhow::anyhow!("package destination has no parent: {}", dest.display()))?;
    fs::create_dir_all(pkg_root)?;

    let stage = pkg_root.join(format!(".{}.stage.{}", pkg.version.as_str(), std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage)?;
    let mut guard = StageGuard::new(stage.clone());

    let dl = stage.join(".download.part");
    download_https(url, &dl, pkg.id.as_str())?;
    verify_digest(&dl, digest, pkg.id.as_str())?;
    unpack_artifact(&dl, &stage, packing, pkg.id.as_str())?;
    for (_, inner) in &pkg.commands {
        verify_command_target(&stage, inner.as_str())?;
    }

    if fs::symlink_metadata(dest).is_ok() {
        let _ = fs::remove_dir_all(dest);
    }
    fs::rename(&stage, dest)
        .with_context(|| format!("install {} into {}", pkg.id.as_str(), dest.display()))?;
    guard.disarm();
    Ok(())
}

fn download_https(url: &str, dl: &Path, pkg_id: &str) -> Result<()> {
    let status = Command::new("curl")
        .args([
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "30",
            "--max-time",
            "600",
            "-fsSL",
            "-o",
        ])
        .arg(dl)
        .arg("--")
        .arg(url)
        .status()
        .with_context(|| format!("download {pkg_id}"))?;
    if !status.success() {
        let _ = fs::remove_file(dl);
        bail!("download {pkg_id} exited with {status}");
    }
    Ok(())
}

fn verify_digest(dl: &Path, digest: &Digest, pkg_id: &str) -> Result<()> {
    let (hash_cmd, expected_hex) = match digest {
        Digest::Sha256(hex) => ("sha256sum", hex.as_str()),
        Digest::Sha512(hex) => ("sha512sum", hex.as_str()),
    };
    let check = Command::new("sh")
        .args([
            "-c",
            "s=$($1 \"$2\" | cut -d' ' -f1) && [ \"$s\" = \"$3\" ]",
            "--",
        ])
        .arg(hash_cmd)
        .arg(dl)
        .arg(expected_hex)
        .status()?;
    if !check.success() {
        let _ = fs::remove_file(dl);
        bail!("digest mismatch for {pkg_id}");
    }
    Ok(())
}

fn unpack_artifact(dl: &Path, stage: &Path, packing: &Packing, pkg_id: &str) -> Result<()> {
    match packing {
        Packing::File { name } => {
            let target = stage.join(name.as_str());
            fs::rename(dl, &target)?;
            fs::set_permissions(&target, fs::Permissions::from_mode(EXEC_MODE))?;
        }
        Packing::Zstd { name } => {
            let target = stage.join(name.as_str());
            let out = match Command::new("zstd")
                .args(["-d", "-f", "-o"])
                .arg(&target)
                .arg(dl)
                .status()
            {
                Ok(status) => status,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    let _ = fs::remove_file(dl);
                    bail!(
                        "zstd is not installed on this VPS (required to unpack {pkg_id}); \
                         install it with: sudo apt-get install -y zstd"
                    );
                }
                Err(e) => {
                    let _ = fs::remove_file(dl);
                    return Err(e).with_context(|| format!("decompress {pkg_id}"));
                }
            };
            let _ = fs::remove_file(dl);
            if !out.success() {
                bail!("decompress {pkg_id} exited with {out}");
            }
            fs::set_permissions(&target, fs::Permissions::from_mode(EXEC_MODE))?;
        }
        Packing::TarGz => {
            let out = Command::new("tar")
                .arg("-xzf")
                .arg(dl)
                .arg("-C")
                .arg(stage)
                .args(["--no-same-owner", "--no-same-permissions"])
                .status()
                .with_context(|| format!("unpack {pkg_id}"))?;
            let _ = fs::remove_file(dl);
            if !out.success() {
                bail!("unpack {pkg_id} exited with {out}");
            }
        }
    }
    Ok(())
}

/// Verifies `dest.join(inner)` resolves strictly inside `dest` (defending against
/// tar-slip / symlink escapes) and marks the resolved executable `0o755`.
pub(super) fn verify_command_target(dest: &Path, inner: &str) -> Result<PathBuf> {
    let target = dest.join(inner);
    let canon_dest = dest
        .canonicalize()
        .with_context(|| format!("canonicalize {}", dest.display()))?;
    let canon_target = target
        .canonicalize()
        .with_context(|| format!("resolve command {}", target.display()))?;
    if !canon_target.starts_with(&canon_dest) {
        bail!("command target escapes package directory: {inner}");
    }
    if !canon_target.is_file() {
        bail!("command target is not a regular file: {inner}");
    }
    fs::set_permissions(&canon_target, fs::Permissions::from_mode(EXEC_MODE))?;
    Ok(target)
}

/// Writes `<dest>/.anclav-launch-<cmd>` (`0o755`) from `pkg.launcher(&target)` when
/// the harness needs env overrides, permission flags, or endpoint launch vars;
/// removes any stale launcher and returns `target` directly otherwise.
pub(super) fn write_inner_launcher(
    dest: &Path,
    cmd_name: &str,
    pkg: &Install,
    target: &Path,
) -> Result<PathBuf> {
    let launch_path = dest.join(format!("{LAUNCH_PREFIX}{cmd_name}"));
    let target_q = shell_quote_single(&target.to_string_lossy()).map_err(|e| anyhow::anyhow!("{e}"))?;
    if let Some(script) = pkg.launcher(&target_q) {
        write_if_changed(&launch_path, script.as_bytes(), EXEC_MODE)
            .with_context(|| format!("write launcher {}", launch_path.display()))?;
        Ok(launch_path)
    } else {
        let _ = remove_if_present(&launch_path);
        Ok(target.to_path_buf())
    }
}

/// Removes older version directories under `root/<pkg_id>/` after linking `keep_version`.
pub(super) fn prune_old_versions(pkg_root: &Path, keep_version: &str) {
    let Ok(entries) = fs::read_dir(pkg_root) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str() == Some(keep_version) {
            continue;
        }
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Returns `true` when `path` is a `#!` script or a little-endian ELF binary
/// matching the running host architecture (`x86_64` or `aarch64`), so stale
/// wrong-arch harness binaries re-download cleanly instead of failing with
/// `Exec format error`.
pub(super) fn command_matches_host_arch(path: &Path) -> bool {
    command_matches_arch(path, std::env::consts::ARCH)
}

pub(super) fn command_matches_arch(path: &Path, arch: &str) -> bool {
    let Some((buf, n)) = read_header(path) else {
        return false;
    };
    if n >= 2 && &buf[..2] == b"#!" {
        return sibling_elfs_match_arch(path, arch);
    }
    elf_matches_arch(&buf, n, arch)
}

fn sibling_elfs_match_arch(script: &Path, arch: &str) -> bool {
    let Some(dir) = script.parent() else {
        return true;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p == script || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if let Some((buf, n)) = read_header(&p)
            && n >= 4
            && &buf[..4] == ELF_MAGIC
            && !elf_matches_arch(&buf, n, arch)
        {
            return false;
        }
    }
    true
}

fn elf_matches_arch(buf: &[u8; 20], n: usize, arch: &str) -> bool {
    if n >= 20 && &buf[..4] == ELF_MAGIC && buf[5] == ELF_LITTLE_ENDIAN {
        let e_machine = u16::from_le_bytes([buf[18], buf[19]]);
        return match arch {
            "x86_64" => e_machine == EM_X86_64,
            "aarch64" => e_machine == EM_AARCH64,
            _ => false,
        };
    }
    false
}

fn read_header(path: &Path) -> Option<([u8; 20], usize)> {
    let mut file = fs::File::open(path).ok()?;
    let mut buf = [0u8; 20];
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some((buf, total))
}
