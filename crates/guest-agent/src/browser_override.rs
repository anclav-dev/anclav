//! Optional read-only browser override disk (`VOLUME_ID = "MEDIA1"`, legacy `"CAMOUFOX"`):
//! probes attached ISO 9660 disks deterministically by Primary Volume Descriptor
//! Volume ID, extracts `CAMOUFOX.ZIP` safely into `/var/cache/browser/<sha256>`
//! once, prunes stale cache dirs, and hands the ready directory to the browser
//! namespace for a read-only bind mount over `/opt/browser`.
#![cfg_attr(
    not(target_os = "linux"),
    allow(
        dead_code,
        reason = "used by the Linux-only browser start and host unit tests"
    )
)]

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::time::Duration;

use anclav_domain::is_sha256_hex;
use anyhow::{Context, Result, bail};

/// Maximum symlink indirection hops when verifying extracted symlinks stay in root.
const MAX_SYMLINK_HOPS: usize = 16;
#[cfg(target_os = "linux")]
const UMOUNT_TIMEOUT: Duration = Duration::from_secs(10);

#[path = "browser_override_zip.rs"]
mod zip;

pub use zip::extract_override_zip;

#[cfg(target_os = "linux")]
use crate::browser_plan::{ISO_DISKS, OVERRIDE_CACHE_DIR, OVERRIDE_MOUNT_DIR, is_override_volume_id};
use crate::browser_plan::{ISO_PVD_AT, ISO_PVD_HEADER, ISO_VOL_ID_LEN, ISO_VOL_ID_OFFSET};
#[cfg(target_os = "linux")]
use crate::system::cmd_by;
#[cfg(target_os = "linux")]
use crate::work::Deadline;

/// Reads the ISO 9660 Primary Volume Descriptor at sector 16 (`32768`) and
/// returns the trimmed ASCII Volume Identifier (offset 40, 32 bytes), or `None`
/// if `path` is not a valid ISO 9660 image.
pub fn probe_iso_volume_id(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut pvd = [0u8; ISO_VOL_ID_OFFSET + ISO_VOL_ID_LEN];
    f.seek(SeekFrom::Start(ISO_PVD_AT)).ok()?;
    f.read_exact(&mut pvd).ok()?;
    if &pvd[..ISO_PVD_HEADER.len()] != ISO_PVD_HEADER {
        return None;
    }
    let raw = &pvd[ISO_VOL_ID_OFFSET..ISO_VOL_ID_OFFSET + ISO_VOL_ID_LEN];
    let trimmed = std::str::from_utf8(raw).ok()?.trim_end_matches([' ', '\0']);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Parses `VERSION.TXT` (`<tag>\n<sha256>\n`) from the override ISO.
pub fn parse_version_txt(raw: &str) -> Option<(String, String)> {
    let mut lines = raw.lines().map(str::trim).filter(|l| !l.is_empty());
    let tag = lines.next()?;
    let sha = lines.next()?.to_ascii_lowercase();
    if tag.len() > 64 || !is_sha256_hex(&sha) {
        return None;
    }
    Some((tag.to_owned(), sha))
}

#[cfg(target_os = "linux")]
struct UmountGuard;

#[cfg(target_os = "linux")]
impl Drop for UmountGuard {
    fn drop(&mut self) {
        let umount_deadline = Deadline::after(UMOUNT_TIMEOUT);
        let _ = cmd_by(&umount_deadline, "umount", &[OVERRIDE_MOUNT_DIR]);
    }
}

#[cfg(target_os = "linux")]
pub fn prepare_override(deadline: &Deadline) -> Result<Option<PathBuf>> {
    let Some(disk) = ISO_DISKS
        .into_iter()
        .find(|d| probe_iso_volume_id(Path::new(d)).as_deref().is_some_and(is_override_volume_id))
    else {
        return Ok(None);
    };
    cmd_by(deadline, "modprobe", &["isofs"])?;
    fs::create_dir_all(OVERRIDE_MOUNT_DIR)?;
    cmd_by(
        deadline,
        "mount",
        &[
            "-t",
            "iso9660",
            "-o",
            "ro,nodev,nosuid,noexec",
            disk,
            OVERRIDE_MOUNT_DIR,
        ],
    )?;
    let _guard = UmountGuard;
    let ready = ensure_cached_override(Path::new(OVERRIDE_MOUNT_DIR), Path::new(OVERRIDE_CACHE_DIR))?;
    Ok(Some(ready))
}

/// Extracts `CAMOUFOX.ZIP` from a mounted override ISO into `<cache_root>/<sha256>`
/// if not already cached, atomically moves it into place, and prunes older cached dirs.
pub fn ensure_cached_override(iso_mount: &Path, cache_root: &Path) -> Result<PathBuf> {
    let version_path = find_iso_file(iso_mount, "VERSION.TXT", "version.txt")
        .context("VERSION.TXT missing on override disk")?;
    let version_raw = fs::read_to_string(&version_path).context("read VERSION.TXT")?;
    let (_tag, sha) = parse_version_txt(&version_raw).context("invalid VERSION.TXT")?;
    let final_dir = cache_root.join(&sha);
    if is_ready_override_dir(&final_dir) {
        prune_old_caches(cache_root, &sha);
        return Ok(final_dir);
    }
    let zip_path = find_iso_file(iso_mount, "CAMOUFOX.ZIP", "camoufox.zip")
        .context("CAMOUFOX.ZIP missing on override disk")?;
    fs::create_dir_all(cache_root)?;
    fs::set_permissions(cache_root, fs::Permissions::from_mode(0o755))?;
    let staging = cache_root.join(format!(".staging-{sha}"));
    remove_if_exists(&staging)?;
    fs::create_dir(&staging)?;
    fs::set_permissions(&staging, fs::Permissions::from_mode(0o755))?;
    if let Err(err) = extract_override_zip(&zip_path, &staging) {
        let _ = remove_if_exists(&staging);
        return Err(err);
    }
    remove_if_exists(&final_dir)?;
    fs::rename(&staging, &final_dir).context("install extracted browser override")?;
    prune_old_caches(cache_root, &sha);
    Ok(final_dir)
}

pub(crate) fn validate_rel_path(raw: &str) -> Result<String> {
    let trimmed = raw.strip_suffix('/').unwrap_or(raw);
    if trimmed.is_empty() || raw.starts_with('/') || raw.contains('\\') || raw.contains('\0') {
        bail!("invalid archive path");
    }
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.chars().any(char::is_control) {
            bail!("invalid archive path segment");
        }
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn ensure_real_dir(root: &Path, rel: &str) -> Result<()> {
    let mut cur = root.to_owned();
    for part in rel.split('/') {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
                bail!("unexpected non-directory or symlink in extraction path");
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&cur)?;
                fs::set_permissions(&cur, fs::Permissions::from_mode(0o755))?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub(crate) fn ensure_parent_dirs(root: &Path, rel: &str) -> Result<PathBuf> {
    if let Some((parent, name)) = rel.rsplit_once('/') {
        ensure_real_dir(root, parent)?;
        Ok(root.join(parent).join(name))
    } else {
        Ok(root.join(rel))
    }
}

/// Validates a symlink target before creation: relative only, no backslashes or
/// control characters, no `..` after any normal path segment, and never escaping
/// above `entry_path`'s depth inside the extraction root.
pub(crate) fn validate_symlink_target(entry_path: &str, target: &str) -> Result<()> {
    if target.is_empty()
        || target.starts_with('/')
        || target.contains('\\')
        || target.contains('\0')
        || target.chars().any(char::is_control)
    {
        bail!("escaping or invalid symlink target in archive");
    }
    let mut depth = entry_path.split('/').count().saturating_sub(1);
    let mut saw_normal = false;
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if saw_normal || depth == 0 {
                    bail!("symlink target escapes extraction root");
                }
                depth -= 1;
            }
            _ => {
                saw_normal = true;
                depth += 1;
            }
        }
    }
    Ok(())
}

/// Post-extraction verification: resolves every intermediate symlink along
/// `link_rel`'s target chain against `dest_dir` with a hop cap, bailing if any
/// chain escapes `dest_dir` or loops.
pub(crate) fn verify_symlink_stays_inside(dest_dir: &Path, link_rel: &str) -> Result<()> {
    let mut stack: Vec<String> = link_rel
        .rsplit_once('/')
        .map(|(p, _)| p.split('/').map(str::to_owned).collect())
        .unwrap_or_default();
    let initial = read_relative_link(&dest_dir.join(link_rel))?;
    let mut pending: VecDeque<String> = initial.split('/').map(str::to_owned).collect();
    let mut hops = 0usize;

    while let Some(seg) = pending.pop_front() {
        match seg.as_str() {
            "" | "." => {}
            ".." => {
                if stack.pop().is_none() {
                    bail!("symlink chain resolves outside extraction root");
                }
            }
            _ => {
                stack.push(seg);
                let mut cur = dest_dir.to_owned();
                for part in &stack {
                    cur.push(part);
                }
                if let Ok(meta) = fs::symlink_metadata(&cur)
                    && meta.file_type().is_symlink()
                {
                    hops += 1;
                    if hops > MAX_SYMLINK_HOPS {
                        bail!("symlink loop or excessive indirection in archive");
                    }
                    let next = read_relative_link(&cur)?;
                    stack.pop();
                    for part in next.split('/').rev() {
                        pending.push_front(part.to_owned());
                    }
                }
            }
        }
    }
    Ok(())
}

fn read_relative_link(path: &Path) -> Result<String> {
    let raw = fs::read_link(path).context("read extracted symlink")?;
    let s = raw.to_str().context("non-UTF-8 symlink target")?;
    if s.is_empty()
        || s.starts_with('/')
        || s.contains('\\')
        || s.contains('\0')
        || s.chars().any(char::is_control)
    {
        bail!("invalid extracted symlink target");
    }
    Ok(s.to_owned())
}

pub(crate) fn is_ready_override_dir(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join("camoufox")).is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
}

pub(crate) fn remove_if_exists(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() || !m.is_dir() => fs::remove_file(path)?,
        Ok(_) => fs::remove_dir_all(path)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn find_iso_file(dir: &Path, upper: &str, lower: &str) -> Option<PathBuf> {
    let u = dir.join(upper);
    if u.is_file() {
        return Some(u);
    }
    let l = dir.join(lower);
    l.is_file().then_some(l)
}

fn prune_old_caches(cache_root: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(cache_root) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str() != Some(keep) {
            let _ = remove_if_exists(&entry.path());
        }
    }
}

#[cfg(test)]
#[path = "browser_override_tests.rs"]
mod tests;
