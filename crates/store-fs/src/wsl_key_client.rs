//! WSL2 `anclav-engine` DPAPI master-key socket client (`<ANCLAV_HOME>/run/vault-key.sock`)
//! and safe process-hardening helpers shared with `anclav-daemon`.
//!
//! Anti-split-brain invariant: when running inside the WSL2 `anclav-engine`, the
//! CLI and daemon NEVER fall back to `KeyfileMasterKey`. If `vault-key.sock` is
//! absent or refused (because the Windows shell is closed or locked), vault access
//! fails closed with [`WSL_LOCKED_ERROR`].

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anclav_app::AdapterError;
use zeroize::Zeroizing;

use crate::vault_crypto::{MASTER_KEY_LEN, MasterKey, MasterKeyProvider, VaultError};

/// Socket filename under `<ANCLAV_HOME>/run/` served by `anclav-daemon`.
pub const VAULT_KEY_SOCKET_NAME: &str = "vault-key.sock";
/// Optional environment variable pointing a single CLI invocation at its private
/// ephemeral vault-key socket inside `<ANCLAV_HOME>/run/`.
pub const VAULT_KEY_SOCK_ENV: &str = "ANCLAV_VAULT_KEY_SOCK";

/// Fail-closed error returned when `anclav-daemon` has not unlocked the DPAPI key.
pub const WSL_LOCKED_ERROR: &str = "Windows DPAPI vault is locked; open anclav desktop to unlock";

const SOCKET_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Canonical path to the daemon's RAM-only DPAPI master-key socket.
#[must_use]
pub fn vault_key_socket_path(home: &Path) -> PathBuf {
    home.join("run").join(VAULT_KEY_SOCKET_NAME)
}

/// Returns `true` when running inside the Windows WSL2 `anclav-engine` distro.
#[must_use]
pub fn wsl_engine_detected() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("ANCLAV_WIN_ENGINE").is_some_and(|v| !v.is_empty())
            || Path::new("/usr/lib/anclav/ENGINE_VERSION").is_file()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Hardens a process holding the unsealed DPAPI master key in RAM: disables core
/// dumps (`RLIMIT_CORE = 0`) and on Linux clears `PR_SET_DUMPABLE` without `unsafe`.
pub fn harden_key_holder_process() {
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    let _ = rustix::process::setrlimit(rustix::process::Resource::Core, none);
    #[cfg(target_os = "linux")]
    {
        let _ = rustix::process::set_dumpable_behavior(
            rustix::process::DumpableBehavior::NotDumpable,
        );
    }
}

/// Returns the current real UID (for `SO_PEERCRED` verification on `vault-key.sock`).
#[must_use]
pub fn current_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

/// [`MasterKeyProvider`] that fetches the 32-byte Windows DPAPI master key from
/// `anclav-daemon`'s `SO_PEERCRED`-verified Unix socket into RAM only.
#[derive(Debug, Clone)]
pub(crate) struct WslSocketMasterKey {
    socket_path: PathBuf,
}

impl WslSocketMasterKey {
    pub(crate) fn new(socket_path: PathBuf) -> Self {
        Self { socket_path }
    }

    fn resolve_socket_path(&self, env_override: Option<&OsStr>) -> Result<PathBuf, AdapterError> {
        let Some(raw) = env_override.filter(|v| !v.is_empty()) else {
            return Ok(self.socket_path.clone());
        };
        let candidate = PathBuf::from(raw);
        if !candidate.is_absolute()
            || candidate
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err("refusing ANCLAV_VAULT_KEY_SOCK outside <ANCLAV_HOME>/run/".into());
        }
        let Some(run_dir) = self.socket_path.parent() else {
            return Err("vault-key.sock has no run directory".into());
        };
        let Some(cand_parent) = candidate.parent() else {
            return Err("refusing ANCLAV_VAULT_KEY_SOCK without parent directory".into());
        };
        let run_meta = match fs::symlink_metadata(run_dir) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(WSL_LOCKED_ERROR.into()),
            Err(e) => return Err(e.into()),
        };
        if run_meta.file_type().is_symlink() || run_meta.uid() != current_uid() {
            return Err("refusing ANCLAV_VAULT_KEY_SOCK with invalid run directory".into());
        }
        let cand_meta = match fs::symlink_metadata(&candidate) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(WSL_LOCKED_ERROR.into()),
            Err(e) => return Err(e.into()),
        };
        if cand_meta.file_type().is_symlink() {
            return Err("refusing symlink at ANCLAV_VAULT_KEY_SOCK".into());
        }
        let canon_run = fs::canonicalize(run_dir)?;
        let canon_parent = fs::canonicalize(cand_parent)?;
        if canon_parent != canon_run {
            return Err("refusing ANCLAV_VAULT_KEY_SOCK outside <ANCLAV_HOME>/run/".into());
        }
        if cand_meta.uid() != current_uid() || !cand_meta.file_type().is_socket() {
            return Err("refusing ANCLAV_VAULT_KEY_SOCK not owned by current user".into());
        }
        Ok(candidate)
    }

    fn fetch_key(&self) -> Result<MasterKey, AdapterError> {
        let env_val = std::env::var_os(VAULT_KEY_SOCK_ENV);
        self.fetch_key_with_override(env_val.as_deref())
    }

    fn fetch_key_with_override(&self, env_override: Option<&OsStr>) -> Result<MasterKey, AdapterError> {
        // Harden this CLI/process (`RLIMIT_CORE = 0`, Linux `PR_SET_DUMPABLE = 0`)
        // before bringing the 32-byte DPAPI master key into process memory.
        harden_key_holder_process();

        let target = self.resolve_socket_path(env_override)?;
        let expected_uid = current_uid();
        match fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err("refusing symlink at vault-key.sock".into());
            }
            Ok(meta) if meta.uid() != expected_uid => {
                return Err("refusing vault-key.sock owned by another user".into());
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(WSL_LOCKED_ERROR.into());
            }
            Err(e) => return Err(e.into()),
        }

        let mut stream = match UnixStream::connect(&target) {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Err(WSL_LOCKED_ERROR.into());
            }
            Err(e) => return Err(e.into()),
        };
        let _ = stream.set_read_timeout(Some(SOCKET_READ_TIMEOUT));

        let mut buf = Zeroizing::new([0u8; MASTER_KEY_LEN + 1]);
        let mut total = 0usize;
        while total < buf.len() {
            match stream.read(&mut buf[total..]) {
                Ok(0) => break,
                Ok(n) => total += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        if total == 0 {
            return Err(WSL_LOCKED_ERROR.into());
        }
        if total != MASTER_KEY_LEN {
            return Err(Box::new(VaultError::InvalidMasterKey));
        }
        let mut key = Zeroizing::new([0u8; MASTER_KEY_LEN]);
        key.copy_from_slice(&buf[..MASTER_KEY_LEN]);
        Ok(key)
    }
}

impl MasterKeyProvider for WslSocketMasterKey {
    fn load(&self, _account: &str) -> Result<Option<MasterKey>, AdapterError> {
        self.fetch_key().map(Some)
    }

    fn store(&self, _account: &str, _key: &MasterKey) -> Result<(), AdapterError> {
        Err("Windows DPAPI master key is managed by anclav desktop".into())
    }

    fn delete(&self, _account: &str) -> Result<(), AdapterError> {
        Err("Windows DPAPI master key is managed by anclav desktop".into())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::net::UnixListener;
    use std::thread;

    use anclav_app::SecretVault;
    use anclav_domain::{ProfileSecrets, VaultId};
    use rand::SeedableRng;

    use super::*;
    use crate::{Layout, ProgramDirs, Vault};

    #[test]
    fn missing_socket_fails_closed_without_creating_keyfile() {
        let dir = tempfile::tempdir().expect("tempdir");
        let layout = Layout::new(dir.path());
        let sock = vault_key_socket_path(layout.home());

        let vault = Vault::with_wsl_socket_for_tests(&layout, ProgramDirs::only(Vec::new()), sock);
        let mut rng = rand::rngs::StdRng::seed_from_u64(11);
        let vid = VaultId::generate(&mut rng);
        let mut secrets = ProfileSecrets::default();
        secrets.exit.proxy_password = Some("pw".into());

        let err = vault.set(&vid, &secrets).expect_err("must fail closed");
        assert!(err.to_string().contains(WSL_LOCKED_ERROR), "{err}");
        assert!(!dir.path().join("vault.enc").exists());
    }

    #[test]
    fn socket_serves_ram_key_and_unlocks_vault_without_keyfile() {
        let dir = tempfile::tempdir().expect("tempdir");
        let layout = Layout::new(dir.path());
        let sock = vault_key_socket_path(layout.home());
        fs::create_dir_all(sock.parent().expect("parent")).expect("mkdir run");

        let listener = UnixListener::bind(&sock).expect("bind");
        let expected_key = [0x7Bu8; MASTER_KEY_LEN];
        let server = thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.write_all(&expected_key);
                }
            }
        });

        let vault = Vault::with_wsl_socket_for_tests(&layout, ProgramDirs::only(Vec::new()), sock.clone());
        let mut rng = rand::rngs::StdRng::seed_from_u64(22);
        let vid = VaultId::generate(&mut rng);
        let mut secrets = ProfileSecrets::default();
        secrets.exit.proxy_password = Some("from-dpapi-sock".into());
        vault.set(&vid, &secrets).expect("save via socket key");

        // Fresh Vault handle reloads from the socket and decrypts the same secret.
        let vault2 = Vault::with_wsl_socket_for_tests(&layout, ProgramDirs::only(Vec::new()), sock.clone());
        let loaded = vault2.get(&vid).expect("load via socket key");
        assert_eq!(loaded.exit.proxy_password.as_deref(), Some("from-dpapi-sock"));

        let _ = server.join();
        // Removing the socket locks subsequent fresh readers.
        let _ = fs::remove_file(&sock);
        let vault3 = Vault::with_wsl_socket_for_tests(&layout, ProgramDirs::only(Vec::new()), sock);
        let err = vault3.get(&vid).expect_err("must fail after unlink");
        assert!(err.to_string().contains(WSL_LOCKED_ERROR), "{err}");
    }

    #[test]
    fn symlink_socket_path_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("real.sock");
        let link = dir.path().join("vault-key.sock");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let provider = WslSocketMasterKey::new(link);
        let err = provider.load("scope.master").expect_err("must reject symlink");
        assert!(err.to_string().contains("symlink"), "{err}");
    }

    #[test]
    fn env_override_accepts_private_run_socket_and_rejects_escape_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        let run_dir = dir.path().join("run");
        fs::create_dir_all(&run_dir).expect("mkdir run");
        let canonical = run_dir.join(VAULT_KEY_SOCKET_NAME);
        let private_sock = run_dir.join("vault-key-cli-9999.sock");

        let listener = UnixListener::bind(&private_sock).expect("bind private");
        let expected_key = [0x4Eu8; MASTER_KEY_LEN];
        let srv = thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = s.write_all(&expected_key);
            }
        });

        let provider = WslSocketMasterKey::new(canonical);
        let got = provider
            .fetch_key_with_override(Some(private_sock.as_os_str()))
            .expect("valid private socket inside run dir must work");
        assert_eq!(*got, expected_key);
        let _ = srv.join();

        // Reject socket outside <ANCLAV_HOME>/run/.
        let outside = dir.path().join("outside.sock");
        let _outside_listener = UnixListener::bind(&outside).expect("bind outside");
        assert!(
            provider
                .fetch_key_with_override(Some(outside.as_os_str()))
                .is_err(),
            "socket outside run/ must be rejected"
        );

        // Reject parent traversal (`..`), relative paths, and symlinks inside run/.
        let traversal = run_dir.join("..").join("outside.sock");
        assert!(provider.fetch_key_with_override(Some(traversal.as_os_str())).is_err());
        assert!(provider.fetch_key_with_override(Some(OsStr::new("vault-key-cli-1.sock"))).is_err());

        let sym = run_dir.join("sym.sock");
        std::os::unix::fs::symlink(&outside, &sym).expect("symlink");
        let err = provider
            .fetch_key_with_override(Some(sym.as_os_str()))
            .expect_err("symlink override must be rejected");
        assert!(err.to_string().contains("symlink"), "{err}");
    }
}
