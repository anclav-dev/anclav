//! Low-level `SSH` tunnel helpers for [`super::SshTunnel`]: its private directory,
//! spawning `ssh`, waiting for its socket, and stopping it.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt as _, MetadataExt as _, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, getuid, kill_process};

use super::{SshTunnelConfig, SshTunnelError, build_ssh_args};

const STARTUP_POLL: Duration = Duration::from_millis(40);
const SOCKS_GREET_TIMEOUT: Duration = Duration::from_millis(250);
const STOP_GRACE: Duration = Duration::from_millis(500);
const STOP_POLL: Duration = Duration::from_millis(25);
const MAX_STDERR_BYTES: u64 = 4096;
pub(super) const PRIVATE_DIR: u32 = 0o700;
pub(super) const PRIVATE_FILE: u32 = 0o600;
/// Where a host program that is not installed is said to be missing from.
const MISSING_DIR: &str = "/usr/bin";
/// The longest socket path both systems take (`sun_path` is 104 bytes on macOS).
const SOCKET_PATH_MAX: usize = 100;

static SEQ: AtomicU64 = AtomicU64::new(0);

pub(super) enum AttemptErr {
    Exited(String),
    TimedOut,
    Cancelled,
    Io(io::Error),
}

/// Creates `dir` with mode `0o700` (`PRIVATE_DIR`), enforcing permissions even
/// under a permissive process umask.
pub(super) fn create_private_dir(dir: &Path) -> io::Result<()> {
    DirBuilder::new().mode(PRIVATE_DIR).create(dir)?;
    fs::set_permissions(dir, Permissions::from_mode(PRIVATE_DIR))
}

/// The tunnel's private directory, `<base>/s-<pid>-<n>`: short, since the
/// tunnel's sockets live in it.
pub(super) fn create_private_work_dir(base_dir: &Path) -> io::Result<PathBuf> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = base_dir.join(format!(
        "{}{}-{seq}",
        super::reap::WORK_PREFIX,
        std::process::id()
    ));
    create_private_dir(&dir)?;
    Ok(dir)
}

/// A socket path `ssh` takes as it is: short enough, and nothing it would read as
/// a `host:port` separator or a `%` token.
pub(super) fn socket_path(dir: &Path, name: &str) -> Result<PathBuf, SshTunnelError> {
    let path = dir.join(name);
    let text = super::path_utf8(&path)?;
    if text.len() > SOCKET_PATH_MAX || text.contains([':', '%']) {
        return Err(SshTunnelError::InvalidConfig(format!(
            "the tunnel's socket path is not usable: {text}"
        )));
    }
    Ok(path)
}

pub(super) fn write_new_file(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    if let Err(e) = file
        .write_all(data)
        .and_then(|()| file.set_permissions(Permissions::from_mode(mode)))
    {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

/// Writes `pids` (`ssh`'s first) to `path` atomically, for the orphan reapers.
pub(super) fn write_pid_file(path: &Path, pids: &[u32]) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to write symlink pid file",
        ));
    }
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}.{seq}", std::process::id()));
    let tmp_path = PathBuf::from(tmp);
    let mut text = pids.iter().map(u32::to_string).collect::<Vec<_>>().join("\n");
    text.push('\n');
    write_new_file(&tmp_path, text.as_bytes(), PRIVATE_FILE)?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

/// `bin` with a cleared environment and a fixed `PATH`: as given when it is an
/// absolute path, else the host's program of that name from absolute folders
/// only (never from a folder the caller's `PATH` names relatively, A-05).
pub(super) fn clean_command(bin: &OsStr) -> Command {
    let named = Path::new(bin);
    let program = if named.is_absolute() {
        named.to_owned()
    } else {
        // Not installed: a path that fails to start, with the program's name in the error.
        anclav_host_program::host_program(&bin.to_string_lossy())
            .unwrap_or_else(|| Path::new(MISSING_DIR).join(named))
    };
    anclav_host_program::command_at(&program, &[])
}

/// A new file for a child's stderr, replacing an old one of the same name.
pub(super) fn stderr_file(path: &Path) -> io::Result<fs::File> {
    let _ = fs::remove_file(path);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.set_permissions(Permissions::from_mode(PRIVATE_FILE))?;
    Ok(file)
}

/// Where `ssh` finds what it needs in the tunnel's directory.
pub(super) struct Files<'a> {
    pub socket: &'a Path,
    pub jump: Option<String>,
    pub public_key: &'a Path,
    pub agent: &'a Path,
    pub known_hosts: &'a Path,
}

pub(super) fn spawn_ssh(
    ssh_bin: &OsStr,
    cfg: &SshTunnelConfig,
    files: &Files<'_>,
    stderr_path: &Path,
) -> Result<Child, SshTunnelError> {
    let stderr = stderr_file(stderr_path)?;
    let mut cmd = clean_command(ssh_bin);
    if cfg.route.is_some() || files.jump.is_some() {
        cmd.env("SHELL", "/bin/sh");
    }
    cmd.args(build_ssh_args(cfg, files))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr))
        .spawn()
        .map_err(SshTunnelError::SpawnFailed)
}

/// Waits until `ssh` listens on its socket, which it does only once logged in.
pub(super) fn wait_for_ready(
    child: &mut Child,
    socket: &Path,
    stderr_path: &Path,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), AttemptErr> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().map_err(AttemptErr::Io)? {
            return Err(AttemptErr::Exited(read_stderr_summary(stderr_path, status)));
        }
        if socket_ready(socket) {
            if let Some(status) = child.try_wait().map_err(AttemptErr::Io)? {
                return Err(AttemptErr::Exited(read_stderr_summary(stderr_path, status)));
            }
            return Ok(());
        }
        if cancelled() {
            stop_child(child);
            return Err(AttemptErr::Cancelled);
        }
        if Instant::now() >= deadline {
            stop_child(child);
            return Err(AttemptErr::TimedOut);
        }
        std::thread::sleep(STARTUP_POLL);
    }
}

/// Whether `socket` is ours (a socket of this user that only it can open) and
/// speaks `SOCKS5` with no authentication, as `ssh -D` does.
pub(super) fn socket_ready(socket: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(socket) else {
        return false;
    };
    meta.file_type().is_socket()
        && meta.uid() == getuid().as_raw()
        && meta.mode() & 0o777 == 0o600
        && UnixStream::connect(socket).is_ok_and(socks5_greets)
}

fn socks5_greets(mut stream: UnixStream) -> bool {
    let _ = stream.set_read_timeout(Some(SOCKS_GREET_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKS_GREET_TIMEOUT));
    let mut reply = [0_u8; 2];
    stream.write_all(&[0x05, 0x01, 0x00]).is_ok()
        && stream.read_exact(&mut reply).is_ok()
        && reply == [0x05, 0x00]
}

pub(super) fn stop_child(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    if let Ok(raw) = i32::try_from(child.id())
        && let Some(pid) = Pid::from_raw(raw)
    {
        let _ = kill_process(pid, Signal::TERM);
    }
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(STOP_POLL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub(super) fn sanitize_diagnostic(raw: &str) -> String {
    raw.lines()
        .filter_map(|line| {
            let clean: String = line.chars().filter(|c| !c.is_control() || *c == '\t').collect();
            let trimmed = clean.trim();
            (!trimmed.is_empty() && !trimmed.contains("PRIVATE KEY")).then(|| trimmed.to_owned())
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn read_bounded_stderr(path: &Path) -> String {
    let mut buf = Vec::new();
    if let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        let _ = file.take(MAX_STDERR_BYTES).read_to_end(&mut buf);
    }
    sanitize_diagnostic(&String::from_utf8_lossy(&buf))
}

pub(super) fn read_stderr_summary(path: &Path, status: ExitStatus) -> String {
    let text = read_bounded_stderr(path);
    if text.is_empty() {
        format!("exited with status {status}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_programs_are_taken_from_absolute_folders_only() {
        let dir = tempfile::tempdir().unwrap();
        let given = dir.path().join("ssh");
        assert_eq!(clean_command(given.as_os_str()).get_program(), given.as_os_str());
        for name in ["ssh", "ssh-keyscan", "ps"] {
            let cmd = clean_command(OsStr::new(name));
            assert!(Path::new(cmd.get_program()).is_absolute(), "{name}");
            let envs: Vec<_> = cmd.get_envs().map(|(k, _)| k.to_owned()).collect();
            assert_eq!(envs, ["PATH"], "nothing of the caller's environment");
        }
    }
}
