//! `SO_PEERCRED`-verified Unix socket (`<ANCLAV_HOME>/run/vault-key.sock`) that
//! serves the unsealed 32-byte Windows DPAPI master key in RAM to same-UID local
//! `anclav` CLI invocations inside WSL2.

#[path = "headless_vault_sock_ops.rs"]
mod ops;

use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixListener;
use tokio::sync::{Notify, Semaphore};
use tokio::task::JoinHandle;
use zeroize::Zeroizing;

pub(crate) use ops::write_vault_locked_marker;
#[cfg(test)]
use ops::vault_locked_marker_path;

const KEY_LEN: usize = 32;
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(test)]
const PROBE_CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
const MAX_CONCURRENT_CLIENTS: usize = 16;

type KeySlot = Mutex<Option<Zeroizing<[u8; KEY_LEN]>>>;

static ACTIVE_KEY_SLOT: Mutex<Option<Weak<KeySlot>>> = Mutex::new(None);

/// Updates the active `vault-key.sock` key in place after a recovery-key restore.
pub(crate) fn update_active_key(key: Zeroizing<[u8; KEY_LEN]>) {
    let slot = ACTIVE_KEY_SLOT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(Weak::upgrade);
    if let Some(slot) = slot {
        *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
    }
}

/// Active Unix socket listener serving the RAM-only DPAPI master key.
/// Automatically zeroizes the key, aborts the accept task, and unlinks the socket
/// on drop ONLY if the path still resolves to the same `(dev, ino)` it bound.
pub(crate) struct VaultKeyServer {
    socket_path: PathBuf,
    socket_id: (u64, u64),
    key: Arc<KeySlot>,
    revoked: Arc<Notify>,
    task: JoinHandle<()>,
}

impl std::fmt::Debug for VaultKeyServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultKeyServer")
            .field("socket_path", &self.socket_path)
            .finish_non_exhaustive()
    }
}

impl VaultKeyServer {
    /// Hardens the daemon process (`RLIMIT_CORE = 0`, Linux `PR_SET_DUMPABLE = 0`),
    /// prepares `<ANCLAV_HOME>/run` (`0700`), clears any Panic Lock marker, sweeps
    /// stale CLI sockets, and binds canonical `vault-key.sock` (`0600`).
    pub(crate) fn start(home: &Path, key: Zeroizing<[u8; KEY_LEN]>) -> io::Result<Self> {
        let expected_uid = anclav_store_fs::current_uid();
        let run_dir = home.join("run");
        ops::prepare_private_run_dir(&run_dir, expected_uid)?;
        ops::remove_vault_locked_marker(home, expected_uid)?;
        ops::sweep_stale_cli_sockets(&run_dir, expected_uid);
        Self::start_at(home, anclav_store_fs::vault_key_socket_path(home), key, true)
    }

    /// Binds a per-invocation private socket (`<ANCLAV_HOME>/run/vault-key-cli-<pid>.sock`)
    /// for standalone CLI shim invocations without touching desktop's canonical `vault-key.sock`.
    /// Refuses to start while `<ANCLAV_HOME>/run/vault.locked` is present.
    pub(crate) fn start_ephemeral(home: &Path, key: Zeroizing<[u8; KEY_LEN]>) -> io::Result<Self> {
        if ops::is_vault_locked(home) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "vault is locked",
            ));
        }
        let name = format!("vault-key-cli-{}.sock", std::process::id());
        Self::start_at(home, home.join("run").join(name), key, false)
    }

    pub(crate) fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn start_at(
        home: &Path,
        socket_path: PathBuf,
        key: Zeroizing<[u8; KEY_LEN]>,
        register_active: bool,
    ) -> io::Result<Self> {
        anclav_store_fs::harden_key_holder_process();

        let expected_uid = anclav_store_fs::current_uid();
        let run_dir = socket_path
            .parent()
            .ok_or_else(|| io::Error::other("vault-key socket has no parent directory"))?;
        ops::prepare_private_run_dir(run_dir, expected_uid)?;
        if !register_active && ops::is_vault_locked(home) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "vault is locked",
            ));
        }
        ops::remove_stale_socket(&socket_path, expected_uid)?;

        let listener = UnixListener::bind(&socket_path)?;
        let bound_meta = fs::symlink_metadata(&socket_path)?;
        if bound_meta.file_type().is_symlink()
            || !bound_meta.file_type().is_socket()
            || bound_meta.uid() != expected_uid
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("unexpected socket metadata at {}", socket_path.display()),
            ));
        }
        fs::set_permissions(&socket_path, Permissions::from_mode(0o600))?;
        let socket_id = (bound_meta.dev(), bound_meta.ino());

        let key_slot: Arc<KeySlot> = Arc::new(Mutex::new(Some(key)));
        if register_active {
            *ACTIVE_KEY_SLOT
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(Arc::downgrade(&key_slot));
        }

        let slot_for_task = Arc::clone(&key_slot);
        let home_for_task = home.to_path_buf();
        let sock_for_task = socket_path.clone();
        let revoked = Arc::new(Notify::new());
        let revoked_for_task = Arc::clone(&revoked);
        let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_CLIENTS));
        let task = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                if ops::is_vault_locked(&home_for_task) {
                    *slot_for_task.lock().unwrap_or_else(PoisonError::into_inner) = None;
                    ops::remove_owned_socket(&sock_for_task, socket_id);
                    revoked_for_task.notify_one();
                    break;
                }
                let Ok(cred) = stream.peer_cred() else {
                    continue;
                };
                if cred.uid() != expected_uid {
                    continue;
                }
                let current_key = slot_for_task
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                let Ok(permit) = Arc::clone(&sem).try_acquire_owned() else {
                    continue;
                };
                tokio::spawn(async move {
                    let _permit = permit;
                    if let Some(secret) = current_key {
                        let _ = tokio::time::timeout(WRITE_TIMEOUT, async {
                            let _ = stream.write_all(&secret[..]).await;
                            let _ = stream.shutdown().await;
                        })
                        .await;
                    }
                });
            }
        });

        Ok(Self {
            socket_path,
            socket_id,
            key: key_slot,
            revoked,
            task,
        })
    }

    /// Immediately zeroizes the in-memory key, stops accepting connections,
    /// and unlinks `vault-key.sock` if it still matches our bound `(dev, ino)`.
    pub(crate) fn lock_and_zeroize(&self) {
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.task.abort();
        ops::remove_owned_socket(&self.socket_path, self.socket_id);
    }
}

impl Drop for VaultKeyServer {
    fn drop(&mut self) {
        self.lock_and_zeroize();
    }
}

/// Standalone helper mode (`anclav-daemon --serve-vault-key`) invoked by the
/// Windows CLI shim (`anclav.exe`).
pub async fn serve_ephemeral_vault_key_stdin() -> Result<(), Box<dyn std::error::Error>> {
    anclav_vmm_protocol::disable_core_dumps();
    anclav_store_fs::harden_key_holder_process();

    let mut stdin = tokio::io::stdin();
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    stdin.read_exact(&mut key[..]).await?;

    let home = anclav_store_fs::Layout::from_env().home().to_path_buf();
    let server = VaultKeyServer::start_ephemeral(&home, key)?;

    let mut stdout = tokio::io::stdout();
    let ready_line = format!("R {}\n", server.socket_path().display());
    stdout.write_all(ready_line.as_bytes()).await?;
    stdout.flush().await?;

    wait_for_stdin_eof_or_signal(stdin, Arc::clone(&server.revoked)).await;
    drop(server);
    Ok(())
}

#[cfg(test)]
async fn probe_live_socket(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_socket() {
        return false;
    }
    matches!(
        tokio::time::timeout(PROBE_CONNECT_TIMEOUT, tokio::net::UnixStream::connect(path)).await,
        Ok(Ok(_))
    )
}

async fn wait_for_stdin_eof_or_signal(mut stdin: tokio::io::Stdin, revoked: Arc<Notify>) {
    let eof_fut = async move {
        let mut drain = [0u8; 64];
        loop {
            match stdin.read(&mut drain).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    };
    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    let term_fut = async {
        match sigterm.as_mut() {
            Some(s) => {
                let _ = s.recv().await;
            }
            None => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = eof_fut => {}
        () = term_fut => {}
        () = revoked.notified() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "headless_vault_sock_tests.rs"]
mod tests;
