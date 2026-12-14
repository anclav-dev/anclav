//! SSH server entry hop (ADR 0029): launches a hardened `ssh -N -D <run_dir/entry-ssh.sock>`
//! process so `anclav-net` can route exit proxy connections through the user's SSH server
//! via `Entry::UnixSocks5` without adding any dependency from `anclav-net` to `anclav-remote`.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anclav_app::{EntryTunnel, ServerStore, ServerVault};
use anclav_domain::{ProfileId, Server, ServerId};
use anclav_vmm_protocol::{ENTRY_SSH_PID, ENTRY_SSH_SOCKET, cleanup_entry_ssh};

use crate::command::{Call, Paths, call};
use crate::run_dir::check_socket_path;
use crate::{Result, SshRemote};

/// How long to wait for `ssh -N -D <socket>` to bind and listen.
const ENTRY_START_TIMEOUT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(25);
const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
static PID_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Ensures `dir` exists as a regular directory (never a symlink) with `0o700`.
fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.file_type().is_dir() => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a regular directory", dir.display()),
            ));
        }
        Ok(meta) => {
            if meta.permissions().mode() & 0o777 != PRIVATE_DIR {
                fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
            }
            return Ok(());
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(dir)?;
    let meta = fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} is not a regular directory", dir.display()),
        ));
    }
    if meta.permissions().mode() & 0o777 != PRIVATE_DIR {
        fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR))?;
    }
    Ok(())
}

/// Atomically writes `content` to `path` with explicit `0o600` mode, refusing
/// to follow or overwrite a symlink.
fn write_private_file(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("refusing to write symlink {}", path.display()),
        ));
    }
    let seq = PID_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}.{seq}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?;
    if let Err(e) = file.write_all(content) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Builds the hardened `ssh -N -D <socket>` invocation reusing [`crate::command::call`].
/// Disables ControlMaster/ControlPath so this child owns the dynamic forward lifecycle.
pub fn entry_call(
    server: &Server,
    paths: &Paths,
    pipe: &Path,
    own_agent: Option<&OsString>,
    socket: &Path,
) -> Call {
    let mut standalone = paths.clone();
    standalone.control = PathBuf::new();
    let sock = socket.to_string_lossy().into_owned();
    call(
        server,
        &standalone,
        pipe,
        own_agent,
        &["-N", "-o", "ExitOnForwardFailure=yes", "-D", &sock],
    )
}

/// Adapter implementing [`EntryTunnel`] over [`SshRemote`].
pub struct SshEntryTunnel<S, V> {
    remote: Arc<SshRemote>,
    servers: S,
    vault: V,
    run_dir: Box<dyn Fn(&ProfileId) -> PathBuf + Send + Sync>,
}

impl<S, V> std::fmt::Debug for SshEntryTunnel<S, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshEntryTunnel").finish_non_exhaustive()
    }
}

impl<S: ServerStore, V: ServerVault> SshEntryTunnel<S, V> {
    pub fn new(
        remote: Arc<SshRemote>,
        servers: S,
        vault: V,
        run_dir: impl Fn(&ProfileId) -> PathBuf + Send + Sync + 'static,
    ) -> Self {
        Self {
            remote,
            servers,
            vault,
            run_dir: Box::new(run_dir),
        }
    }
}

impl<S: ServerStore, V: ServerVault> EntryTunnel for SshEntryTunnel<S, V> {
    fn start_ssh_entry(&self, profile: &ProfileId, server_id: &ServerId) -> Result<PathBuf> {
        let server = self
            .servers
            .list()?
            .into_iter()
            .find(|s| &s.id == server_id)
            .ok_or_else(|| format!("entry SSH server {server_id} not found"))?;
        let secrets = self.vault.get(server_id)?;
        let paths = self.remote.prepare_entry(&server, &secrets)?;

        let dir = (self.run_dir)(profile);
        ensure_private_dir(&dir)?;
        let socket = dir.join(ENTRY_SSH_SOCKET);
        check_socket_path(&socket)?;
        cleanup_entry_ssh(&dir);

        let own_agent = std::env::var_os("SSH_AUTH_SOCK");
        let cmd = entry_call(&server, &paths, self.remote.pipe(), own_agent.as_ref(), &socket);
        let mut child = cmd
            .command()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Err(e) = write_private_file(&dir.join(ENTRY_SSH_PID), child.id().to_string().as_bytes()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }

        let started = Instant::now();
        while started.elapsed() < ENTRY_START_TIMEOUT {
            if let Some(status) = child.try_wait()? {
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err);
                }
                cleanup_entry_ssh(&dir);
                let msg = err.trim();
                let detail = if msg.is_empty() {
                    format!("ssh entry exited ({status})")
                } else {
                    msg.to_owned()
                };
                return Err(format!("SSH entry tunnel failed: {detail}").into());
            }
            if socket.exists() && UnixStream::connect(&socket).is_ok() {
                let stderr = child.stderr.take();
                std::thread::spawn(move || {
                    if let Some(mut err) = stderr {
                        let _ = io::copy(&mut err, &mut io::sink());
                    }
                    let _ = child.wait();
                });
                return Ok(socket);
            }
            std::thread::sleep(POLL);
        }
        let _ = child.kill();
        let _ = child.wait();
        cleanup_entry_ssh(&dir);
        Err("SSH entry tunnel timed out waiting for SOCKS5 socket".into())
    }

    fn stop_ssh_entry(&self, profile: &ProfileId) -> Result<()> {
        cleanup_entry_ssh(&(self.run_dir)(profile));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{PublicKey, SSH_PORT, ServerHost, ServerKey, ServerName, ServerUser};

    #[test]
    fn entry_ssh_call_hardens_options_and_binds_unix_socks5_socket() {
        let server = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("hop").unwrap(),
            ServerHost::try_from("hop.example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("tunnel").unwrap(),
            ServerKey::Keychain(PublicKey::try_from("ssh-ed25519 AAAA").unwrap()),
        );
        let paths = Paths {
            control: "/run/s.ctl".into(),
            agent: "/run/s.agent".into(),
            public: "/run/s.pub".into(),
            route: None,
            known_hosts: "/data/servers/s.known_hosts".into(),
            own_key: None,
        };
        let sock = PathBuf::from("/tmp/anclav-run/entry-ssh.sock");
        check_socket_path(&sock).unwrap();
        let c = entry_call(&server, &paths, Path::new("/app/anclav"), None, &sock);
        let line: String = c
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(line.starts_with("-F none "), "{line}");
        for req in [
            "IdentitiesOnly=yes",
            "UserKnownHostsFile=/data/servers/s.known_hosts",
            "ExitOnForwardFailure=yes",
            "ServerAliveInterval=15",
            "ServerAliveCountMax=3",
            "ControlMaster=no",
            "ControlPath=none",
            "-N",
            "-D /tmp/anclav-run/entry-ssh.sock",
        ] {
            assert!(line.contains(req), "missing {req} in: {line}");
        }
        // Overly long socket path (> 103 bytes) is rejected.
        let too_long = PathBuf::from(format!("/{}/entry-ssh.sock", "x".repeat(100)));
        assert!(check_socket_path(&too_long).is_err());
    }

    #[test]
    fn private_dir_tightens_existing_permissions_and_rejects_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let existing = tmp.path().join("loose");
        fs::create_dir(&existing).unwrap();
        fs::set_permissions(&existing, fs::Permissions::from_mode(0o755)).unwrap();

        ensure_private_dir(&existing).unwrap();
        let mode = fs::symlink_metadata(&existing).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, PRIVATE_DIR);

        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&existing, &link).unwrap();
        let err = ensure_private_dir(&link).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn write_private_file_enforces_0600_and_refuses_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let pid_file = tmp.path().join(ENTRY_SSH_PID);
        write_private_file(&pid_file, b"12345").unwrap();
        assert_eq!(fs::read_to_string(&pid_file).unwrap(), "12345");
        let mode = fs::symlink_metadata(&pid_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, PRIVATE_FILE);

        let outside = tmp.path().join("outside");
        fs::write(&outside, "keep").unwrap();
        let link = tmp.path().join("pid-link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let err = write_private_file(&link, b"99999").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
    }
}
