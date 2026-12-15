//! A profile's machine on this server (ADR 0019, Phase 4): its disk, and
//! starting, stopping and asking after its unit.
//!
//! At a start the app sends the VMM's spec (one line of JSON) and then its
//! secrets on this helper's stdin. The spec goes into the tmpfs run folder
//! (`offered.json`, which the unit hands the VMM); the secrets go only through
//! a FIFO there, which the unit opens as the VMM's stdin: they are never on a
//! disk, and the FIFO is removed once the VMM holds it open.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::crypt::{self, Crypt, CryptState};

#[path = "report.rs"]
mod report;

pub use report::report;
#[cfg(test)]
pub(crate) use report::report_with_boot_id;

/// The spec the unit starts the VMM with (`ExecStart=… offered.json`).
pub const SPEC: &str = "offered.json";
/// Non-secret JSON config for a `DirectHost` VPS daemon (`direct.json`, ADR 0032).
pub const DIRECT_CONFIG: &str = "direct.json";
/// The FIFO the unit opens as the VMM's stdin.
pub const SECRETS: &str = "secrets";
/// The VMM's control socket: there once it is up.
pub(crate) const CONTROL: &str = "control.sock";
/// A profile's disk in its folder.
pub const DISK: &str = "disk.raw";
/// How long the VMM may take to open its secrets and then its control socket.
const START_WAIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(100);
/// `O_NONBLOCK` (Linux's on `aarch64` and `x86_64` alike; macOS's for the
/// tests): opening a FIFO to write fails at once while nothing reads it,
/// instead of blocking.
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(not(target_os = "linux"))]
const O_NONBLOCK: i32 = 0x4;
/// `ENXIO`: a FIFO with no reader yet.
const ENXIO: i32 = 6;
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
const PROFILE_ID_MAX: usize = 64;
/// GNU cp keeps the image's holes and shares its blocks where the file
/// system can (the tests' BSD cp has neither option).
#[cfg(target_os = "linux")]
const CP_SPARSE: &[&str] = &["--sparse=always", "--reflink=auto"];
#[cfg(not(target_os = "linux"))]
const CP_SPARSE: &[&str] = &[];

/// The user's systemd manager, for the machines' unit.
pub trait Units {
    /// `active`, `activating`, `inactive`, `failed`, …
    fn state(&self, unit: &str) -> Result<String>;
    /// Starts it without waiting for it.
    fn start(&self, unit: &str) -> Result<()>;
    /// Stops it: the VMM is asked to end, then killed after the unit's timeout.
    fn stop(&self, unit: &str) -> Result<()>;
    /// Waits for or stops any in-flight `anclav-lock@<id>.service` before mounting.
    fn stop_lock(&self, id: &str) -> Result<()>;
    /// Makes a FIFO private to the user.
    fn fifo(&self, path: &Path) -> Result<()>;
}

/// Where a machine's things are: its profile's folder and its run folder.
#[derive(Debug, Clone)]
pub struct Places {
    pub data: PathBuf,
    /// `$XDG_RUNTIME_DIR/anclav/run`.
    pub runs: PathBuf,
}

impl Places {
    pub fn profile(&self, id: &str) -> PathBuf {
        self.data.join("profiles").join(id)
    }
    pub fn run(&self, id: &str) -> PathBuf {
        self.runs.join(id)
    }
}

/// A profile's or an image's id as the app makes them: letters, digits and
/// '-' (not first), so it is a plain folder name and a unit instance name.
pub fn profile_id(s: &str) -> Result<&str> {
    let plain = s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if s.is_empty() || s.len() > PROFILE_ID_MAX || s.starts_with('-') || !plain {
        bail!("not a profile id: {s:?}");
    }
    Ok(s)
}

pub fn unit(id: &str) -> String {
    format!("anclav-machine@{id}.service")
}

pub fn direct_unit(id: &str) -> String {
    format!("anclav-direct@{id}.service")
}

pub fn lock_unit(id: &str) -> String {
    format!("anclav-lock@{id}.service")
}

pub(crate) fn is_running(state: &str) -> bool {
    matches!(state, "active" | "activating" | "deactivating" | "reloading")
}

pub(crate) fn private_dir(path: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        bail!("refusing symlink at {}", path.display());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(path)
        .with_context(|| format!("make {}", path.display()))?;
    fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_DIR))?;
    Ok(())
}

/// Splits what the app sent: the spec's line, then the secrets.
fn split(input: &[u8]) -> Result<(&[u8], &[u8])> {
    let end = input
        .iter()
        .position(|&b| b == b'\n')
        .context("no spec line on stdin")?;
    let (spec, rest) = input.split_at(end);
    if spec.first() != Some(&b'{') {
        bail!("the spec is not JSON");
    }
    Ok((spec, &rest[1..]))
}

/// Unlinks a temporary path (such as the secrets FIFO) on every exit path.
struct RemoveOnDrop<'a>(&'a Path);

impl Drop for RemoveOnDrop<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0);
    }
}

/// Starts profile `id`'s machine with the spec and secrets on `input`.
pub fn start(
    places: &Places,
    id: &str,
    units: &impl Units,
    crypt: &impl Crypt,
    input: &mut impl Read,
) -> Result<()> {
    let name = unit(id);
    if is_running(&units.state(&name)?) {
        bail!("the machine is already running");
    }
    if crypt::state(places, id, crypt)? == CryptState::Locked {
        bail!("the profile's encrypted container is locked");
    }
    if !places.profile(id).join(DISK).is_file() {
        bail!("the profile has no disk on this server");
    }
    let mut sent = zeroize::Zeroizing::new(Vec::new());
    input.read_to_end(&mut sent)?;
    let (spec, secrets) = split(&sent)?;
    let run = places.run(id);
    private_dir(&run)?;
    for stale in [SPEC, SECRETS, CONTROL] {
        match fs::remove_file(run.join(stale)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(run.join(SPEC))?
        .write_all(spec)?;
    let fifo = run.join(SECRETS);
    units.fifo(&fifo)?;
    let remove_fifo = RemoveOnDrop(&fifo);
    units.start(&name)?;
    let fed = feed(&fifo, secrets, units, &name);
    drop(remove_fifo);
    drop(sent);
    let up = fed.and_then(|()| report::wait_up(&run, units, &name, START_WAIT, POLL));
    if up.is_err() {
        // Not left half started (a unit still waiting on its pipe, a VMM
        // without its control socket): the next start begins clean.
        let _ = units.stop(&name);
    }
    up
}

/// Writes the secrets into the FIFO once the VMM opened it.
fn feed(fifo: &Path, secrets: &[u8], units: &impl Units, name: &str) -> Result<()> {
    let t = Instant::now();
    let mut writer = loop {
        match fs::OpenOptions::new()
            .write(true)
            .custom_flags(O_NONBLOCK)
            .open(fifo)
        {
            Ok(w) => break w,
            Err(e) if e.raw_os_error() == Some(ENXIO) => {}
            Err(e) => return Err(e).context("open the secrets' pipe"),
        }
        let state = units.state(name)?;
        if t.elapsed() > START_WAIT || state == "failed" || state == "inactive" {
            bail!("the machine did not take its secrets ({state})");
        }
        std::thread::sleep(POLL);
    };
    let mut remaining = secrets;
    while !remaining.is_empty() {
        match writer.write(remaining) {
            Ok(0) => bail!("the secrets' pipe closed early"),
            Ok(n) => remaining = &remaining[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                let state = units.state(name)?;
                if t.elapsed() > START_WAIT || state == "failed" || state == "inactive" {
                    bail!("the machine did not finish taking its secrets ({state})");
                }
                std::thread::sleep(POLL);
            }
            Err(e) => return Err(e).context("hand over the secrets"),
        }
    }
    Ok(())
}

/// Starts a non-KVM `DirectHost` workspace daemon with non-secret JSON config on `input`
/// (ADR 0032: no `/dev/kvm`, no disk image, real API keys remain strictly on the host).
pub fn start_direct(places: &Places, id: &str, units: &impl Units, input: &mut impl Read) -> Result<()> {
    let vm_name = unit(id);
    let direct_name = direct_unit(id);
    if is_running(&units.state(&vm_name)?) || is_running(&units.state(&direct_name)?) {
        bail!("the machine is already running");
    }
    let mut cfg = Vec::new();
    input.read_to_end(&mut cfg)?;
    if cfg.first() != Some(&b'{') {
        bail!("the direct config is not JSON");
    }
    private_dir(&places.profile(id))?;
    let run = places.run(id);
    private_dir(&run)?;
    for stale in [DIRECT_CONFIG, CONTROL, "sync.sock", "api-proxy.path"] {
        match fs::remove_file(run.join(stale)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(run.join(DIRECT_CONFIG))?
        .write_all(&cfg)?;
    units.start(&direct_name)?;
    let up = report::wait_up(&run, units, &direct_name, START_WAIT, POLL);
    if up.is_err() {
        let _ = units.stop(&direct_name);
    }
    up
}

/// Stops profile `id`'s machine (either microVM or Direct VPS daemon) and locks
/// its encrypted container if mounted.
pub fn stop(places: &Places, id: &str, units: &impl Units, crypt: &impl Crypt) -> Result<()> {
    let vm = unit(id);
    let direct = direct_unit(id);
    if is_running(&units.state(&direct)?) {
        units.stop(&direct)?;
    } else {
        units.stop(&vm)?;
    }
    let plain = places.profile(id);
    if crypt.is_mounted(&plain)? {
        crypt.unmount(&plain)?;
    }
    Ok(())
}

/// Makes profile `id`'s disk from image `image`'s root, if it has none, and
/// grows it to `size_mib`. Prints nothing: the disk's place is fixed.
pub fn disk(places: &Places, id: &str, image: &str, size_mib: u64, crypt: &impl Crypt) -> Result<PathBuf> {
    profile_id(image)?;
    if crypt::state(places, id, crypt)? == CryptState::Locked {
        bail!("the profile's encrypted container is locked");
    }
    let folder = places.profile(id);
    private_dir(&folder)?;
    let disk = folder.join(DISK);
    if !disk.exists() {
        let from = places.data.join("images").join(image).join("rootfs.raw");
        if !from.is_file() {
            bail!("the image is not on this server");
        }
        let part = folder.join("disk.raw.new");
        let copied = std::process::Command::new("cp")
            .args(CP_SPARSE)
            .arg(&from)
            .arg(&part)
            .status()
            .context("run cp")?;
        if !copied.success() {
            let _ = fs::remove_file(&part);
            bail!("could not copy the image's disk");
        }
        fs::set_permissions(&part, fs::Permissions::from_mode(PRIVATE_FILE))?;
        fs::rename(&part, &disk)?;
    }
    let file = fs::OpenOptions::new().write(true).open(&disk)?;
    let want = size_mib.saturating_mul(1024 * 1024);
    if file.metadata()?.len() < want {
        file.set_len(want)?;
    }
    Ok(disk)
}

/// Removes profile `id`'s folder, encrypted cipher folder, and run folder;
/// refused while it runs or while its encrypted container is mounted.
pub fn forget(places: &Places, id: &str, units: &impl Units, crypt: &impl Crypt) -> Result<()> {
    if is_running(&units.state(&unit(id))?) {
        bail!("the machine is running");
    }
    let plain = places.profile(id);
    let cipher = crypt::cipher_dir(places, id);
    if crypt.is_mounted(&plain)? {
        bail!("the profile's encrypted container is still mounted");
    }
    let has_cipher = match fs::symlink_metadata(&cipher) {
        Ok(_) => true,
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e).with_context(|| format!("stat {}", cipher.display())),
    };
    if has_cipher {
        // Non-recursive remove_dir lets the kernel reject mounted (EBUSY) or
        // non-empty (ENOTEMPTY) mountpoints before touching ciphertext.
        match fs::remove_dir(&plain) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("remove mountpoint {}", plain.display())),
        }
    }
    let data_dir = if has_cipher { &cipher } else { &plain };
    for dir in [data_dir, &places.run(id)] {
        match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Safely removes ONLY `anclav`-owned service state for a `DirectHost` profile
/// (`<data>/profiles/<id>`, `<run>/<id>`, and `~/.config/anclav/env-<id>.sh`),
/// never touching `~`, `~/work`, `~/.ssh`, or any user files on the VPS.
pub fn forget_direct(places: &Places, id: &str, units: &impl Units) -> Result<()> {
    let direct_name = direct_unit(id);
    if is_running(&units.state(&direct_name)?) {
        bail!("the machine is running");
    }
    for dir in [places.profile(id), places.run(id)] {
        match fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        crate::direct_env::cleanup_env_file(&home, id);
    }
    Ok(())
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
