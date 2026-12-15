//! The server's own tools: the user's systemd manager, logind's lingering, and
//! `/proc` for which versions running processes came from.

use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use zeroize::Zeroizing;

use crate::crypt::{Crypt, proc_mounts_has};
use crate::machine::Units;
use crate::place::System;
use crate::unit::{DIRECT_UNIT_PATTERN, UNIT_PATTERN};

const PROC_MOUNTS: &str = "/proc/mounts";
/// Linux kernel boot id, refreshed on every reboot (ADR 0019, Phase 6).
pub(crate) const BOOT_ID_PATH: &str = "/proc/sys/kernel/random/boot_id";
/// Longest accepted boot id length.
const BOOT_ID_MAX: usize = 64;
/// Retries for `fusermount -u` while the kernel drains FUSE after VM exit.
pub(crate) const UNMOUNT_ATTEMPTS: usize = 5;
const UNMOUNT_RETRY_DELAY: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct Linux;

/// Runs a tool; its own words when it fails.
fn run(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("run {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn uid() -> Result<u32> {
    Ok(fs::metadata("/proc/self").context("read /proc/self")?.uid())
}

impl System for Linux {
    fn daemon_reload(&self) -> Result<()> {
        run("systemctl", &["--user", "daemon-reload"]).map(drop)
    }

    fn lingering(&self) -> Result<bool> {
        let uid = uid()?.to_string();
        let said = run("loginctl", &["show-user", &uid, "--property=Linger", "--value"])?;
        Ok(said.trim() == "yes")
    }

    fn enable_linger(&self) -> Result<()> {
        run("loginctl", &["enable-linger"]).map(drop)
    }

    fn disable_linger(&self) -> Result<()> {
        run("loginctl", &["disable-linger"]).map(drop)
    }

    fn running_machines(&self) -> Result<Vec<String>> {
        let said = run(
            "systemctl",
            &[
                "--user",
                "list-units",
                "--plain",
                "--no-legend",
                "--state=active,activating,deactivating,reloading",
                UNIT_PATTERN,
                DIRECT_UNIT_PATTERN,
            ],
        )?;
        Ok(said
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .map(str::to_owned)
            .collect())
    }

    fn versions_in_use(&self, versions: &Path) -> Result<Vec<String>> {
        let versions = versions.canonicalize()?;
        let mut used = Vec::new();
        for entry in fs::read_dir("/proc")?.flatten() {
            // Another user's processes cannot be read, and are not ours.
            let Ok(exe) = fs::read_link(entry.path().join("exe")) else {
                continue;
            };
            if let Ok(rest) = exe.strip_prefix(&versions)
                && let Some(first) = rest.components().next()
            {
                let name = first.as_os_str().to_string_lossy().into_owned();
                if !used.contains(&name) {
                    used.push(name);
                }
            }
        }
        Ok(used)
    }
}

impl Units for Linux {
    fn state(&self, unit: &str) -> Result<String> {
        // `is-active` exits non-zero for anything but active: its words count.
        let out = Command::new("systemctl")
            .args(["--user", "is-active", unit])
            .output()
            .context("run systemctl")?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn start(&self, unit: &str) -> Result<()> {
        run("systemctl", &["--user", "start", "--no-block", unit]).map(drop)
    }

    fn stop(&self, unit: &str) -> Result<()> {
        run("systemctl", &["--user", "stop", unit]).map(drop)
    }

    fn stop_lock(&self, id: &str) -> Result<()> {
        let unit = crate::machine::lock_unit(id);
        let out = Command::new("systemctl")
            .args(["--user", "stop", &unit])
            .output()
            .context("run systemctl")?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            if !stderr.contains("not loaded") && !stderr.contains("not found") {
                bail!("systemctl --user stop {unit}: {}", stderr.trim());
            }
        }
        Ok(())
    }

    fn fifo(&self, path: &Path) -> Result<()> {
        let path = path.to_str().context("a run folder that is not text")?;
        run("mkfifo", &["-m", "600", path]).map(drop)
    }
}

/// Reads and validates the kernel boot id from `path`.
pub(crate) fn read_boot_id(path: &Path) -> Option<String> {
    parse_boot_id(&fs::read_to_string(path).ok()?)
}

/// Validates a boot id: 1–64 ASCII alphanumeric or `-` chars, not starting with `-`.
pub(crate) fn parse_boot_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= BOOT_ID_MAX
        && !trimmed.starts_with('-')
        && trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    valid.then(|| trimmed.to_owned())
}

/// `$XDG_RUNTIME_DIR` (the user's tmpfs), or where logind puts it.
pub fn runtime_dir() -> Result<PathBuf> {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) if Path::new(&dir).is_absolute() => Ok(dir.into()),
        _ => Ok(format!("/run/user/{}", uid()?).into()),
    }
}

/// Builds program + args for `gocryptfs -init` (short-lived, passphrase on stdin).
pub(crate) fn init_command_args(cipher_dir: &Path) -> (&'static str, Vec<OsString>) {
    (
        "gocryptfs",
        vec![
            OsString::from("-init"),
            OsString::from("-q"),
            OsString::from("--"),
            cipher_dir.as_os_str().to_os_string(),
        ],
    )
}

/// Builds program + args to mount `gocryptfs` inside a systemd user scope so
/// closing an SSH session (`KillUserProcesses=yes`) cannot kill the live FUSE daemon.
pub(crate) fn mount_command_args(cipher_dir: &Path, mountpoint: &Path) -> (&'static str, Vec<OsString>) {
    (
        "systemd-run",
        vec![
            OsString::from("--user"),
            OsString::from("--scope"),
            OsString::from("--quiet"),
            OsString::from("--"),
            OsString::from("gocryptfs"),
            OsString::from("-q"),
            OsString::from("--"),
            cipher_dir.as_os_str().to_os_string(),
            mountpoint.as_os_str().to_os_string(),
        ],
    )
}

/// Spawns `program`, feeds `passphrase` strictly over its stdin pipe, discards
/// stdout (never buffering `gocryptfs -init` master key output), and wipes the
/// buffer immediately.
fn run_with_passphrase(program: &str, args: &[OsString], passphrase: &[u8]) -> Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("run {program}"))?;
    let mut line = Zeroizing::new(Vec::with_capacity(passphrase.len() + 1));
    line.extend_from_slice(passphrase);
    line.push(b'\n');
    let write_res = if let Some(mut stdin) = child.stdin.take() {
        let res = stdin.write_all(&line).and_then(|()| stdin.flush());
        drop(stdin);
        res
    } else {
        Ok(())
    };
    drop(line);
    let output = child
        .wait_with_output()
        .with_context(|| format!("wait for {program}"))?;
    if !output.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    write_res.with_context(|| format!("write passphrase to {program} stdin"))
}

fn run_fusermount(mountpoint: &Path) -> Result<()> {
    let out = match Command::new("fusermount3").arg("-u").arg(mountpoint).output() {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::NotFound => Command::new("fusermount")
            .arg("-u")
            .arg(mountpoint)
            .output()
            .context("run fusermount")?,
        Err(e) => return Err(e).context("run fusermount3"),
    };
    if !out.status.success() {
        bail!(
            "unmount {}: {}",
            mountpoint.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Retries unmount up to `UNMOUNT_ATTEMPTS` times while the mountpoint remains
/// mounted (absorbs transient `EBUSY` during kernel FUSE drain after VM exit).
pub(crate) fn unmount_with_retry(
    mut try_unmount: impl FnMut() -> Result<()>,
    mut check_mounted: impl FnMut() -> Result<bool>,
    delay: Duration,
) -> Result<()> {
    let mut last_err = None;
    for attempt in 0..UNMOUNT_ATTEMPTS {
        match try_unmount() {
            Ok(()) => return Ok(()),
            Err(err) => {
                if !check_mounted().unwrap_or(true) {
                    return Ok(());
                }
                last_err = Some(err);
                if attempt + 1 < UNMOUNT_ATTEMPTS && !delay.is_zero() {
                    std::thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("unmount failed")))
}

/// Resolves symlinks on `path` (or its parent if `path` does not exist yet)
/// so comparisons against `/proc/mounts` match canonical mount paths.
fn resolve_mount_path(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        && let Ok(canon_parent) = fs::canonicalize(parent)
    {
        return canon_parent.join(name);
    }
    path.to_path_buf()
}

impl Crypt for Linux {
    fn init(&self, cipher_dir: &Path, passphrase: &[u8]) -> Result<()> {
        let (program, args) = init_command_args(cipher_dir);
        run_with_passphrase(program, &args, passphrase)
    }

    fn mount(&self, cipher_dir: &Path, mountpoint: &Path, passphrase: &[u8]) -> Result<()> {
        let (program, args) = mount_command_args(cipher_dir, mountpoint);
        run_with_passphrase(program, &args, passphrase)
    }

    fn unmount(&self, mountpoint: &Path) -> Result<()> {
        unmount_with_retry(
            || run_fusermount(mountpoint),
            || self.is_mounted(mountpoint),
            UNMOUNT_RETRY_DELAY,
        )
    }

    fn is_mounted(&self, mountpoint: &Path) -> Result<bool> {
        let contents = fs::read_to_string(PROC_MOUNTS).context("read /proc/mounts")?;
        let target = resolve_mount_path(mountpoint);
        Ok(proc_mounts_has(&contents, &target))
    }
}
