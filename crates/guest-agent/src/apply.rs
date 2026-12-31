//! Applies the profile's device (and the network's addresses) to the guest. Every
//! step is idempotent and checks the state as it is: running the whole list again
//! with the same device changes nothing, and finishes a run that failed halfway.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use anclav_domain::GuestAddressing;
use anclav_guest_protocol::GuestDevice;
use anyhow::{Context, Result, bail};

use crate::network;
use crate::rules::{self, SSHD_CONFIG_DIR, SSHD_DIR_MODE, SSHD_FILE_MODE, UserStep};
use crate::system::{cmd, write_if_changed};

const STATE_DIR: &str = "/var/lib/guest-agent";
const STATE_DIR_MODE: u32 = 0o700;
const REVISION_FILE: &str = "/var/lib/guest-agent/revision";
/// The machine-id the disk's GUID and the ssh host keys were made for.
const DISK_ID_MARK: &str = "/var/lib/guest-agent/disk-id-set";
const HOST_KEYS_MARK: &str = "/var/lib/guest-agent/host-keys-for";
const HOST_KEY_GLOB_DIR: &str = "/etc/ssh";
const ZONEINFO: &str = "/usr/share/zoneinfo";
const SUPPORTED_LOCALES: &str = "/usr/share/i18n/SUPPORTED";
const USER_UID: &str = "1000";

pub fn applied_revision() -> Option<u32> {
    fs::read_to_string(REVISION_FILE).ok()?.trim().parse().ok()
}

pub fn apply(d: &GuestDevice, addressing: &GuestAddressing) -> Result<()> {
    let previous_id = machine_id(d).context("machine-id")?;
    hostname(d).context("host name")?;
    timezone(d).context("time zone")?;
    locale(d).context("locale")?;
    user(d).context("user")?;
    ssh_host_keys(d, &previous_id).context("ssh host keys")?;
    disk(d, &previous_id).context("disk")?;
    network::apply(addressing).context("network")?;
    ensure_state_dir()?;
    write_if_changed(Path::new(REVISION_FILE), &format!("{}\n", d.revision))?;
    harden_state_and_ssh_dirs()?;
    cmd("sync", &[])?;
    Ok(())
}

fn ensure_state_dir() -> Result<()> {
    fs::create_dir_all(STATE_DIR)?;
    fs::set_permissions(STATE_DIR, fs::Permissions::from_mode(STATE_DIR_MODE))?;
    Ok(())
}

/// Tightens `/var/lib/guest-agent` (`0o700`) and `/etc/ssh/sshd_config.d`
/// (`0o700` dir, `0o600` files) on both newly provisioned and existing disks.
pub fn harden_state_and_ssh_dirs() -> Result<()> {
    let state = Path::new(STATE_DIR);
    if state.is_dir() {
        fs::set_permissions(state, fs::Permissions::from_mode(STATE_DIR_MODE))?;
    }
    harden_sshd_config_dir()
}

fn harden_sshd_config_dir() -> Result<()> {
    let dir = Path::new(SSHD_CONFIG_DIR);
    if !dir.is_dir() {
        return Ok(());
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(SSHD_DIR_MODE))?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::set_permissions(entry.path(), fs::Permissions::from_mode(SSHD_FILE_MODE))?;
        }
    }
    Ok(())
}

/// systemd reads the id at boot; on the first boot it lays a temporary one over the
/// empty file, which has to go before the real one can be written. Returns the id
/// that was on disk before.
fn machine_id(d: &GuestDevice) -> Result<String> {
    let mounted = || cmd("mountpoint", &["-q", "/etc/machine-id"]).is_ok();
    // systemd may take its temporary mount away at the same moment: only a mount
    // that is still there afterwards is an error.
    if mounted()
        && let Err(e) = cmd("umount", &["-l", "/etc/machine-id"])
        && mounted()
    {
        return Err(e);
    }
    let previous = fs::read_to_string("/etc/machine-id").unwrap_or_default();
    write_if_changed(
        Path::new("/etc/machine-id"),
        &format!("{}\n", d.machine_id.as_str()),
    )?;
    Ok(previous.trim().to_owned())
}

fn read_mark(path: &str) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn write_mark(path: &str, d: &GuestDevice) -> Result<()> {
    ensure_state_dir()?;
    write_if_changed(Path::new(path), d.machine_id.as_str())?;
    Ok(())
}

fn hostname(d: &GuestDevice) -> Result<()> {
    let name = d.hostname.as_str();
    write_if_changed(Path::new("/etc/hostname"), &format!("{name}\n"))?;
    write_if_changed(
        Path::new("/etc/hosts"),
        &format!("127.0.0.1\tlocalhost\n127.0.1.1\t{name}\n"),
    )?;
    cmd("hostname", &[name])?;
    Ok(())
}

fn timezone(d: &GuestDevice) -> Result<()> {
    let tz = d.timezone.as_str();
    let zone = Path::new(ZONEINFO).join(tz);
    if !zone.is_file() {
        bail!("unknown time zone {tz}");
    }
    let target = PathBuf::from("..").join(zone.strip_prefix("/").unwrap_or(&zone));
    if fs::read_link("/etc/localtime").ok().as_deref() != Some(target.as_path()) {
        let tmp = Path::new("/etc/localtime.guest-agent.tmp");
        let _ = fs::remove_file(tmp);
        symlink(&target, tmp)?;
        fs::rename(tmp, "/etc/localtime")?;
    }
    write_if_changed(Path::new("/etc/timezone"), &format!("{tz}\n"))?;
    Ok(())
}

fn locale(d: &GuestDevice) -> Result<()> {
    let name = d.locale.as_str();
    if name == "C.UTF-8" {
        write_if_changed(Path::new("/etc/locale.gen"), "")?;
    } else {
        let line = format!("{name} UTF-8");
        let supported = fs::read_to_string(SUPPORTED_LOCALES)?;
        if !supported.lines().any(|l| l.trim() == line) {
            bail!("unknown locale {name}");
        }
        write_if_changed(Path::new("/etc/locale.gen"), &format!("{line}\n"))?;
        if !rules::locale_available(name, &cmd("locale", &["-a"])?) {
            cmd("locale-gen", &[])?;
        }
    }
    // Debian 13 keeps the setting in /etc/locale.conf and links /etc/default/locale to
    // it; systemd restores that link at boot, so a plain file there would be lost.
    write_if_changed(Path::new("/etc/locale.conf"), &format!("LANG={name}\n"))?;
    let link = Path::new("/etc/default/locale");
    if fs::read_link(link).is_err() {
        let tmp = Path::new("/etc/default/locale.guest-agent.tmp");
        let _ = fs::remove_file(tmp);
        symlink("../locale.conf", tmp)?;
        fs::rename(tmp, link)?;
    }
    Ok(())
}

fn user(d: &GuestDevice) -> Result<()> {
    let name = d.user.as_str();
    let entry_name = |db: &str| {
        cmd("getent", &[db, USER_UID])
            .ok()
            .and_then(|l| l.split(':').next().map(str::to_owned))
    };
    let (user, group) = (entry_name("passwd"), entry_name("group"));
    for step in rules::user_steps(user.as_deref(), group.as_deref(), name) {
        match step {
            UserStep::Create => {
                cmd(
                    "useradd",
                    &["-m", "-u", USER_UID, "-U", "-G", "sudo", "-s", "/bin/bash", name],
                )?;
            }
            UserStep::RenameUser { from } => {
                let home = format!("/home/{name}");
                cmd("usermod", &["-l", name, "-d", &home, "-m", &from])?;
            }
            UserStep::RenameGroup { from } => {
                cmd("groupmod", &["-n", name, &from])?;
            }
        }
    }
    cmd("usermod", &["-aG", "sudo", name])?;
    let ssh_dir = PathBuf::from(format!("/home/{name}/.ssh"));
    fs::create_dir_all(&ssh_dir)?;
    let mut keys = d.authorized_keys.join("\n");
    keys.push('\n');
    write_if_changed(&ssh_dir.join("authorized_keys"), &keys)?;
    let owner = format!("{name}:{name}");
    cmd("chown", &["-R", &owner, &ssh_dir.to_string_lossy()])?;
    cmd("chmod", &["700", &ssh_dir.to_string_lossy()])?;
    cmd(
        "chmod",
        &["600", &ssh_dir.join("authorized_keys").to_string_lossy()],
    )?;
    let (uid, gid, home) = crate::system::account(name)?;
    crate::browser_profile::ensure_xdg_dirs(&home, uid, gid)?;
    Ok(())
}

/// Host keys belong to one machine: a new machine-id gets new keys.
fn ssh_host_keys(d: &GuestDevice, previous_id: &str) -> Result<()> {
    let stale = rules::ids_stale(
        read_mark(HOST_KEYS_MARK).as_deref(),
        previous_id,
        d.machine_id.as_str(),
    );
    if stale {
        for entry in fs::read_dir(HOST_KEY_GLOB_DIR)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with("ssh_host_") {
                fs::remove_file(entry.path())?;
            }
        }
    }
    if stale || !Path::new("/etc/ssh/ssh_host_ed25519_key").exists() {
        cmd("ssh-keygen", &["-A"])?;
    }
    write_mark(HOST_KEYS_MARK, d)
}

/// The root partition and the disk it lives on, as the kernel names them.
struct RootDisk {
    partition: String,
    disk: String,
    number: String,
}

fn root_disk() -> Result<RootDisk> {
    let partition = cmd("findmnt", &["-no", "SOURCE", "/"])?.trim().to_owned();
    let name = partition.trim_start_matches("/dev/");
    let parent = cmd("lsblk", &["-no", "PKNAME", &partition])?.trim().to_owned();
    let number = fs::read_to_string(format!("/sys/class/block/{name}/partition"))?
        .trim()
        .to_owned();
    if parent.is_empty() {
        bail!("root {partition} is not a partition");
    }
    Ok(RootDisk {
        partition,
        disk: format!("/dev/{parent}"),
        number,
    })
}

/// Grows the root partition and its filesystem to the disk size and gives them the
/// profile's identifiers, all while mounted.
fn disk(d: &GuestDevice, previous_id: &str) -> Result<()> {
    let r = root_disk()?;
    cmd("sfdisk", &["--relocate", "gpt-bak-std", &r.disk])?;
    grow_partition(&r)?;
    cmd("partx", &["-u", "-n", &r.number, &r.disk])?;
    cmd("resize2fs", &[&r.partition])?;

    // The GPT's own GUID is not in the profile: drawn here, again for a new machine.
    if rules::ids_stale(
        read_mark(DISK_ID_MARK).as_deref(),
        previous_id,
        d.machine_id.as_str(),
    ) {
        let id = fs::read_to_string("/proc/sys/kernel/random/uuid")?;
        cmd("sfdisk", &["--disk-id", &r.disk, id.trim()])?;
        write_mark(DISK_ID_MARK, d)?;
    }
    let part_uuid = d.part_uuid.as_str();
    let current = cmd("lsblk", &["-dno", "PARTUUID", &r.partition])?;
    if current.trim() != part_uuid {
        cmd("sfdisk", &["--part-uuid", &r.disk, &r.number, part_uuid])?;
    }
    let fs_uuid = d.fs_uuid.as_str();
    let current = cmd("blkid", &["-s", "UUID", "-o", "value", &r.partition])?;
    if current.trim() != fs_uuid {
        cmd("tune2fs", &["-U", fs_uuid, &r.partition])?;
    }
    let root_line = format!("UUID={fs_uuid} / ext4 errors=remount-ro,discard 0 1");
    let fstab = rules::update_fstab(
        &fs::read_to_string("/etc/fstab").unwrap_or_default(),
        &root_line,
    );
    write_if_changed(Path::new("/etc/fstab"), &fstab)?;
    Ok(())
}

fn grow_partition(r: &RootDisk) -> Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("sfdisk")
        .args(["--no-reread", "--no-tell-kernel", "-N", &r.number, &r.disk])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("start sfdisk")?;
    child.stdin.take().context("sfdisk stdin")?.write_all(b", +\n")?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!(
            "sfdisk grow failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}
