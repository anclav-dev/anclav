//! Ephemeral `0o600` staging for SSH private keys whose source permissions
//! expose group/other bits (e.g., WSL2 `DrvFs` `/mnt/c/...` where files report
//! mode `0777` and OpenSSH refuses them as unprotected).
//!
//! Files that already have safe permissions (`mode & 0o077 == 0`) are returned
//! as-is without copying. Any staged copy is created atomically with
//! `O_CREAT | O_EXCL | O_NOFOLLOW` at mode `0o600`, and zeroized + unlinked on
//! [`Drop`].

use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ring::rand::{SecureRandom, SystemRandom};
use rustix::fs::{Mode, OFlags, open as open_fd};
use zeroize::Zeroizing;

use crate::command::Paths;

/// Upper bound on an SSH private key file staged to a `0o600` temp file (64 KiB).
const MAX_KEY_BYTES: usize = 64 * 1024;
const MAX_KEY_BYTES_U64: u64 = 64 * 1024;
const PRIVATE_DIR_MODE: u32 = 0o700;
const PRIVATE_KEY_MODE: u32 = 0o600;
const STAGE_ATTEMPTS: usize = 16;
const ZERO_CHUNK: usize = 4096;

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Holds either the original safe-mode private key path or an ephemeral `0o600`
/// copy that is zeroized and unlinked when dropped.
#[derive(Debug)]
pub(crate) struct StagedOwnKey {
    path: PathBuf,
    staged: bool,
}

impl StagedOwnKey {
    /// Returns a path OpenSSH will accept for `src`.
    ///
    /// When `src` has group/other permission bits (`mode & 0o077 != 0`), copies
    /// it into an ephemeral `0o600` file under `stage_dir` (falling back to
    /// `std::env::temp_dir()` if `stage_dir` is empty or unavailable).
    pub(crate) fn stage(src: &Path, stage_dir: &Path) -> io::Result<Self> {
        let meta = fs::metadata(src)?;
        if !meta.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "own SSH key is not a regular file",
            ));
        }
        if meta.permissions().mode().trailing_zeros() >= 6 {
            return Ok(Self {
                path: src.to_path_buf(),
                staged: false,
            });
        }
        if meta.len() > MAX_KEY_BYTES_U64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "own SSH key exceeds 64 KiB limit",
            ));
        }

        let mut bytes = Zeroizing::new(Vec::new());
        File::open(src)?
            .take(MAX_KEY_BYTES_U64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_KEY_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "own SSH key exceeds 64 KiB limit",
            ));
        }

        let dir = ensure_stage_dir(stage_dir)?;
        let candidate = write_private_ephemeral(&dir, &bytes)?;
        Ok(Self {
            path: candidate,
            staged: true,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) const fn is_staged(&self) -> bool {
        self.staged
    }
}

impl Drop for StagedOwnKey {
    fn drop(&mut self) {
        if !self.staged {
            return;
        }
        zeroize_and_unlink(&self.path);
    }
}

/// If `paths.own_key` exists on disk with overly permissive mode bits
/// (`mode & 0o077 != 0`), stages it to an ephemeral `0o600` file under
/// `stage_dir`, rewrites `paths.own_key`, and returns the RAII guard.
pub(crate) fn stage_paths_own_key(paths: &mut Paths, stage_dir: &Path) -> Option<Arc<StagedOwnKey>> {
    let raw = paths.own_key.as_deref()?;
    let staged = StagedOwnKey::stage(raw, stage_dir).ok()?;
    if !staged.is_staged() {
        return None;
    }
    paths.own_key = Some(staged.path().to_path_buf());
    Some(Arc::new(staged))
}

fn ensure_stage_dir(preferred: &Path) -> io::Result<PathBuf> {
    if !preferred.as_os_str().is_empty()
        && DirBuilder::new()
            .recursive(true)
            .mode(PRIVATE_DIR_MODE)
            .create(preferred)
            .is_ok()
    {
        return Ok(preferred.to_path_buf());
    }
    let fallback = std::env::temp_dir();
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR_MODE)
        .create(&fallback)?;
    Ok(fallback)
}

fn random_nonce() -> io::Result<u64> {
    let mut bytes = [0u8; 8];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("system CSPRNG unavailable for staged key nonce"))?;
    Ok(u64::from_ne_bytes(bytes))
}

fn write_private_ephemeral(dir: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let pid = std::process::id();
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode = Mode::RUSR | Mode::WUSR;
    for _ in 0..STAGE_ATTEMPTS {
        let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
        let nonce = random_nonce()?;
        let candidate = dir.join(format!("ownkey-{pid}-{seq}-{nonce:016x}.tmp"));
        match open_fd(&candidate, flags, mode) {
            Ok(fd) => {
                let mut file = File::from(fd);
                let res = file
                    .write_all(bytes)
                    .and_then(|()| file.set_permissions(Permissions::from_mode(PRIVATE_KEY_MODE)))
                    .and_then(|()| file.flush());
                drop(file);
                if let Err(err) = res {
                    zeroize_and_unlink(&candidate);
                    return Err(err);
                }
                return Ok(candidate);
            }
            Err(rustix::io::Errno::EXIST) => {}
            Err(err) => return Err(io::Error::from(err)),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate ephemeral staged key file",
    ))
}

fn zeroize_and_unlink(path: &Path) {
    let flags = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    if let Ok(fd) = open_fd(path, flags, Mode::empty()) {
        let mut file = File::from(fd);
        if let Ok(meta) = file.metadata()
            && meta.is_file()
        {
            let zeros = [0u8; ZERO_CHUNK];
            let mut rem = meta.len();
            while rem > 0 {
                let n = usize::try_from(rem.min(ZERO_CHUNK as u64)).unwrap_or(ZERO_CHUNK);
                if file.write_all(&zeros[..n]).is_err() {
                    break;
                }
                rem = rem.saturating_sub(u64::try_from(n).unwrap_or(0));
            }
            let _ = file.flush();
        }
    }
    let _ = fs::remove_file(path);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use std::sync::Arc;

    use anclav_domain::{KeyName, SSH_PORT, Server, ServerHost, ServerId, ServerKey, ServerName, ServerUser};

    use super::*;
    use crate::caller::Caller;

    const SAMPLE_KEY: &str =
        "-----BEGIN OPENSSH PRIVATE KEY-----\ntest-key-body\n-----END OPENSSH PRIVATE KEY-----\n";

    #[test]
    fn stages_0644_key_to_0600_temp_file_and_cleans_up_on_drop() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("id_ed25519");
        let run_dir = tmp.path().join("run");
        fs::write(&src, SAMPLE_KEY).unwrap();
        fs::set_permissions(&src, Permissions::from_mode(0o644)).unwrap();

        let staged_path = {
            let staged = StagedOwnKey::stage(&src, &run_dir).unwrap();
            assert!(staged.is_staged());
            assert_ne!(staged.path(), src);
            assert!(staged.path().starts_with(&run_dir));
            let mode = fs::metadata(staged.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            assert_eq!(fs::read_to_string(staged.path()).unwrap(), SAMPLE_KEY);
            staged.path().to_path_buf()
        };

        assert!(!staged_path.exists(), "staged key must be removed on drop");
        assert!(src.exists(), "original key file must remain untouched");
    }

    #[test]
    fn keeps_0600_key_in_place_without_copying_or_deleting() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("id_ed25519");
        let run_dir = tmp.path().join("run");
        fs::write(&src, SAMPLE_KEY).unwrap();
        fs::set_permissions(&src, Permissions::from_mode(0o600)).unwrap();

        {
            let staged = StagedOwnKey::stage(&src, &run_dir).unwrap();
            assert!(!staged.is_staged());
            assert_eq!(staged.path(), src);
        }

        assert!(src.exists(), "in-place 0600 key must not be deleted on drop");
    }

    #[test]
    fn caller_stages_world_readable_own_key_and_drops_copy_with_call() {
        let tmp = tempfile::tempdir().unwrap();
        let ssh_dir = tmp.path().join(".ssh");
        let run_dir = tmp.path().join("run");
        fs::create_dir_all(&ssh_dir).unwrap();
        let src = ssh_dir.join("id_ed25519");
        fs::write(&src, SAMPLE_KEY).unwrap();
        fs::set_permissions(&src, Permissions::from_mode(0o644)).unwrap();

        let caller = Caller {
            pipe: PathBuf::from("/app/anclav"),
            run: run_dir.clone(),
            home: tmp.path().to_path_buf(),
            known_hosts: Arc::new(|_| PathBuf::from("/tmp/kh")),
        };
        let server = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("vps").unwrap(),
            ServerHost::try_from("example.com").unwrap(),
            SSH_PORT,
            ServerUser::try_from("root").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );

        let staged_path = {
            let call = caller.call(&server, &[]);
            let identity = call
                .args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .find_map(|a| a.strip_prefix("IdentityFile=").map(str::to_owned))
                .unwrap();
            let path = PathBuf::from(identity.trim_matches('"'));
            assert!(path.starts_with(&run_dir), "expected staged path in run dir: {path:?}");
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            path
        };

        assert!(!staged_path.exists(), "staged key must be removed when Call drops");
    }

    #[test]
    fn staged_filename_includes_random_hex_nonce() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("id_ed25519");
        let run_dir = tmp.path().join("run");
        fs::write(&src, SAMPLE_KEY).unwrap();
        fs::set_permissions(&src, Permissions::from_mode(0o644)).unwrap();

        let a = StagedOwnKey::stage(&src, &run_dir).unwrap();
        let b = StagedOwnKey::stage(&src, &run_dir).unwrap();
        let extract_nonce = |p: &Path| -> String {
            let name = p.file_name().unwrap().to_str().unwrap();
            let stem = name.strip_prefix("ownkey-").unwrap().strip_suffix(".tmp").unwrap();
            let parts: Vec<&str> = stem.split('-').collect();
            assert_eq!(parts.len(), 3, "expected ownkey-<pid>-<seq>-<nonce>.tmp, got {name}");
            assert_eq!(parts[2].len(), 16, "nonce must be 16 hex chars: {name}");
            assert!(parts[2].bytes().all(|c| c.is_ascii_hexdigit()), "non-hex nonce: {name}");
            parts[2].to_owned()
        };
        assert_ne!(extract_nonce(a.path()), extract_nonce(b.path()));
    }
}
