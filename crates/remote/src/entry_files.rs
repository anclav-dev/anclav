//! The SSH entry hop's private run-folder files (ADR 0029): its directory, its
//! PID file and its log, never through a symlink and never readable by anyone
//! else; and its `ssh`, started out of its starter's reach.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const PRIVATE_DIR: u32 = 0o700;
const PRIVATE_FILE: u32 = 0o600;
static PID_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Starts the entry tunnel so it lives as long as the machine, not as the
/// process that started it (a command line, an MCP server): in a process
/// group of its own, so the terminal's Ctrl+C to the starting command's group
/// never reaches it, and telling what it has to say to `log` (private, made
/// anew), never to a pipe that would break when the starter ends. The VMM's
/// stop and exit end it.
pub(crate) fn spawn_for_the_machine(mut command: Command, log: &Path) -> io::Result<Child> {
    // Made anew (`O_EXCL`), so never through a link left in its place.
    let _ = fs::remove_file(log);
    let log = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(log)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0)
        .spawn()
}

/// Ensures `dir` exists as a regular directory (never a symlink) with `0o700`.
pub(crate) fn ensure_private_dir(dir: &Path) -> io::Result<()> {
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
pub(crate) fn write_private_file(path: &Path, content: &[u8]) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_vmm_protocol::{ENTRY_SSH_LOG, ENTRY_SSH_PID};

    fn process_group(pid: u32) -> String {
        let out = Command::new("/bin/ps")
            .args(["-o", "pgid=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    #[test]
    fn the_entry_tunnel_is_out_of_reach_of_its_starters_ctrl_c_and_says_its_words_to_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(ENTRY_SSH_LOG);
        let mut sh = Command::new("/bin/sh");
        sh.args(["-c", "echo 'Permission denied (publickey).' >&2; exec sleep 30"]);
        let mut child = spawn_for_the_machine(sh, &log).unwrap();
        let (ours, its) = (process_group(std::process::id()), process_group(child.id()));
        let said = (0..200)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(25));
                fs::read_to_string(&log).unwrap_or_default()
            })
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let _ = child.kill();
        let _ = child.wait();
        assert_ne!(ours, its, "a Ctrl+C to the starter's group would end it");
        assert_eq!(its, child.id().to_string(), "a group of its own");
        assert_eq!(said.trim(), "Permission denied (publickey).");
        let mode = fs::metadata(&log).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, PRIVATE_FILE);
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
