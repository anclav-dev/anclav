//! In-guest preflight workspace trust for synced project directories under
//! `/home/<user>/work/<project_name>`.
//!
//! Strictly refuses `/`, `$HOME`, symlinks, multi-segment subpaths, or any path
//! outside `~/work/<single_segment>`. All config writes are fd-pinned with
//! `O_NOFOLLOW` and `fchown` before atomic `renameat`.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "called from Linux-only agent paths")
)]

#[path = "workspace_trust_formats.rs"]
mod formats;

use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use rustix::fs::{
    AtFlags, Gid, Mode, OFlags, Uid, fchmod, fchown, mkdirat, open, openat, renameat, unlinkat,
};

use formats::{update_claude_json, update_codex_toml, update_copilot_json, update_kimi_toml};

/// Where installed CLI harnesses reside inside the guest.
const HARNESS_DIR: &str = "/opt/harness";
/// Work directory directly beneath a user's home.
const WORK_DIR: &str = "work";
/// Maximum project folder segment length.
const SEGMENT_MAX: usize = 64;
/// Maximum config file size read for `.claude.json` (may hold project history).
const CLAUDE_CONFIG_MAX: u64 = 4 << 20;
/// Maximum config file size read for smaller TOML/JSON harness configs.
const SMALL_CONFIG_MAX: u64 = 256 * 1024;
const DIR_MODE: Mode = Mode::RWXU;
const FILE_MODE: Mode = Mode::RUSR.union(Mode::WUSR);

/// Which harnesses are installed and should receive workspace trust entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InstalledTrustTargets(u8);

impl InstalledTrustTargets {
    pub const CLAUDE: u8 = 1 << 0;
    pub const CODEX: u8 = 1 << 1;
    pub const KIMI: u8 = 1 << 2;
    pub const COPILOT: u8 = 1 << 3;
    #[cfg(test)]
    pub const ALL: Self = Self(Self::CLAUDE | Self::CODEX | Self::KIMI | Self::COPILOT);

    #[cfg(test)]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    /// Detects installed harnesses under `/opt/harness`.
    pub fn detect() -> Self {
        Self::detect_in(Path::new(HARNESS_DIR))
    }

    pub fn detect_in(root: &Path) -> Self {
        let mut bits = 0u8;
        if root.join("claude-code").is_dir() {
            bits |= Self::CLAUDE;
        }
        if root.join("codex").is_dir() {
            bits |= Self::CODEX;
        }
        if root.join("kimi").is_dir() {
            bits |= Self::KIMI;
        }
        if root.join("copilot").is_dir() {
            bits |= Self::COPILOT;
        }
        Self(bits)
    }

    pub const fn has(self, flag: u8) -> bool {
        (self.0 & flag) != 0
    }

    pub const fn any(self) -> bool {
        self.0 != 0
    }
}

/// Validates that `home` is `/home/<plain_user>` and `project_dir` is strictly
/// `/home/<plain_user>/work/<plain_project>` (no symlinks, traversal, or extra segments).
pub fn validate_guest_project_path(home: &Path, project_dir: &Path) -> Result<String> {
    let mut home_parts = home.components();
    let ok_home = matches!(home_parts.next(), Some(Component::RootDir))
        && matches!(home_parts.next(), Some(Component::Normal(s)) if s == "home")
        && matches!(home_parts.next(), Some(Component::Normal(u)) if valid_user_segment(u.to_str()))
        && home_parts.next().is_none();
    if !ok_home {
        bail!("refusing workspace trust outside /home/<user>");
    }
    validate_project_under_home(home, project_dir)
}

/// Validates that `project_dir` is strictly `<home>/work/<single_segment>` and
/// verifies on disk that `work` and `project_dir` are real directories (not symlinks).
pub fn validate_project_under_home(home: &Path, project_dir: &Path) -> Result<String> {
    if !home.is_absolute() || !project_dir.is_absolute() {
        bail!("refusing relative workspace path");
    }
    if project_dir == Path::new("/") || project_dir == home {
        bail!("refusing root or home directory for workspace trust");
    }
    let work_dir = home.join(WORK_DIR);
    let rel = project_dir
        .strip_prefix(&work_dir)
        .map_err(|_| anyhow::anyhow!("refusing path outside ~/work/<project>"))?;
    let mut parts = rel.components();
    let Some(Component::Normal(seg)) = parts.next() else {
        bail!("refusing path without single project segment");
    };
    if parts.next().is_some() {
        bail!("refusing nested path under ~/work/<project>");
    }
    let Some(name) = seg.to_str().filter(|s| valid_project_segment(s)) else {
        bail!("refusing invalid project segment");
    };
    let work_meta = fs::symlink_metadata(&work_dir).context("stat ~/work")?;
    if work_meta.file_type().is_symlink() || !work_meta.is_dir() {
        bail!("refusing non-directory or symlink ~/work");
    }
    let proj_meta = fs::symlink_metadata(project_dir).context("stat project directory")?;
    if proj_meta.file_type().is_symlink() || !proj_meta.is_dir() {
        bail!("refusing non-directory or symlink project path");
    }
    work_dir
        .join(name)
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("non-UTF-8 workspace path"))
}

fn valid_user_segment(s: Option<&str>) -> bool {
    s.is_some_and(|u| {
        (1..=SEGMENT_MAX).contains(&u.len())
            && !u.starts_with('.')
            && u.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    })
}

fn valid_project_segment(name: &str) -> bool {
    (1..=SEGMENT_MAX).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Pre-trusts all existing real directories under `/home/<user>/work/<project>`
/// for installed harnesses, pinning ownership to `(uid, gid)`.
#[cfg(target_os = "linux")]
pub fn trust_existing_for_user(user: &str) -> Result<()> {
    let targets = InstalledTrustTargets::detect();
    if !targets.any() {
        return Ok(());
    }
    let (uid, gid, home) = crate::system::account(user)?;
    if uid == 0 {
        bail!("refusing workspace trust for root");
    }
    let work_dir = home.join(WORK_DIR);
    let Ok(entries) = fs::read_dir(&work_dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(trusted_path) = validate_guest_project_path(&home, &path)
            && let Err(e) = trust_validated(&home, &trusted_path, Some((uid, gid)), targets)
        {
            eprintln!("guest-agent: workspace trust {}: {e:#}", path.display());
        }
    }
    Ok(())
}

/// Pre-trusts a single synced project directory as the current non-root user.
#[cfg(target_os = "linux")]
pub fn trust_synced_dir(home: &Path, project_dir: &Path) -> Result<()> {
    let targets = InstalledTrustTargets::detect();
    if !targets.any() {
        return Ok(());
    }
    let trusted_path = validate_guest_project_path(home, project_dir)?;
    trust_validated(home, &trusted_path, None, targets)
}

/// Validates `<home>/work/<project>` and updates the selected harness trust files
/// using fd-pinned `O_NOFOLLOW` + `fchown` atomic writes.
#[cfg(test)]
pub fn trust_project_for_targets(
    home: &Path,
    project_dir: &Path,
    owner: Option<(u32, u32)>,
    targets: InstalledTrustTargets,
) -> Result<()> {
    let trusted_path = validate_project_under_home(home, project_dir)?;
    trust_validated(home, &trusted_path, owner, targets)
}

fn trust_validated(
    home: &Path,
    project_path: &str,
    owner: Option<(u32, u32)>,
    targets: InstalledTrustTargets,
) -> Result<()> {
    let home_fd = open_dir_nofollow(home)?;
    let mut first_err: Option<anyhow::Error> = None;
    let mut record = |name: &str, res: Result<()>| {
        if let Err(e) = res {
            eprintln!("guest-agent: workspace trust ({name}): {e:#}");
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    };
    if targets.has(InstalledTrustTargets::CLAUDE) {
        record(
            "claude",
            update_fd_file(&home_fd, ".claude.json", CLAUDE_CONFIG_MAX, owner, |old| {
                update_claude_json(old, project_path)
            }),
        );
    }
    if targets.has(InstalledTrustTargets::CODEX) {
        record(
            "codex",
            ensure_subdir_nofollow(&home_fd, ".codex", owner).and_then(|dir| {
                update_fd_file(&dir, "config.toml", SMALL_CONFIG_MAX, owner, |old| {
                    update_codex_toml(old, project_path)
                })
            }),
        );
    }
    if targets.has(InstalledTrustTargets::KIMI) {
        record(
            "kimi",
            ensure_subdir_nofollow(&home_fd, ".kimi-code", owner).and_then(|dir| {
                update_fd_file(&dir, "config.toml", SMALL_CONFIG_MAX, owner, |old| {
                    update_kimi_toml(old, project_path)
                })
            }),
        );
    }
    if targets.has(InstalledTrustTargets::COPILOT) {
        record(
            "copilot",
            ensure_subdir_nofollow(&home_fd, ".copilot", owner).and_then(|dir| {
                update_fd_file(&dir, "config.json", SMALL_CONFIG_MAX, owner, |old| {
                    update_copilot_json(old, project_path)
                })
            }),
        );
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn open_dir_nofollow(path: &Path) -> Result<OwnedFd> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    open(path, flags, Mode::empty()).with_context(|| format!("open directory {}", path.display()))
}

fn ensure_subdir_nofollow(parent: &OwnedFd, name: &str, owner: Option<(u32, u32)>) -> Result<OwnedFd> {
    match mkdirat(parent, name, DIR_MODE) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(e) => return Err(e).with_context(|| format!("mkdir {name}")),
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = openat(parent, name, flags, Mode::empty()).with_context(|| format!("open {name}"))?;
    if let Some((uid, gid)) = owner {
        let _ = fchown(&fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)));
    }
    Ok(fd)
}

fn read_fd_bounded(dir: &OwnedFd, name: &str, max_bytes: u64) -> Result<Option<Vec<u8>>> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let fd = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("open {name}")),
    };
    let file = File::from(fd);
    let meta = file.metadata().with_context(|| format!("stat {name}"))?;
    if !meta.is_file() {
        bail!("{name} is not a regular file");
    }
    if meta.len() > max_bytes {
        bail!("{name} exceeds size limit");
    }
    let mut buf = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        bail!("{name} exceeds size limit");
    }
    Ok(Some(buf))
}

fn update_fd_file(
    dir: &OwnedFd,
    name: &str,
    max_bytes: u64,
    owner: Option<(u32, u32)>,
    transform: impl FnOnce(Option<&[u8]>) -> Result<Option<Vec<u8>>>,
) -> Result<()> {
    let existing = read_fd_bounded(dir, name, max_bytes)?;
    let Some(next) = transform(existing.as_deref())? else {
        return Ok(());
    };
    let tmp = format!(".{name}.tmp.{}", std::process::id());
    let _ = unlinkat(dir, &tmp, AtFlags::empty());
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = openat(dir, &tmp, flags, FILE_MODE).with_context(|| format!("create {tmp}"))?;
    fchmod(&fd, FILE_MODE).with_context(|| format!("chmod {tmp}"))?;
    if let Some((uid, gid)) = owner {
        fchown(&fd, Some(Uid::from_raw(uid)), Some(Gid::from_raw(gid)))
            .with_context(|| format!("fchown {tmp}"))?;
    }
    let mut file = File::from(fd);
    file.write_all(&next)?;
    file.sync_all()?;
    drop(file);
    renameat(dir, &tmp, dir, name).with_context(|| format!("replace {name}"))?;
    Ok(())
}

#[cfg(test)]
#[path = "workspace_trust_tests.rs"]
mod tests;
