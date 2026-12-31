//! `GuestUserData` over authenticated SSH: streams `$HOME` tar archives out of or into
//! a running guest strictly as the profile's unprivileged user (`uid 1000`).

use std::io::{self, Read};
use std::process::Stdio;

use anclav_app::{GuestUserData, MachineRuntime, SshKeys, StagedUserData};
use anclav_domain::Profile;

use crate::Result;
use crate::login::{Ssh, shell_quote};

/// `tar` exit code 1 means a file changed while archiving; the tar stream is still complete.
const TAR_FILE_CHANGED: i32 = 1;
const MAX_STDERR_BYTES: usize = 4096;

/// Runs `tar` inside the guest as the profile user, skipping caches, locks, and the host's
/// generated `.ssh/authorized_keys` before bytes even leave the guest.
/// Contains no single quotes so `sh -c <shell_quote(EXPORT_SCRIPT)>` is valid under any login shell.
const EXPORT_SCRIPT: &str = "\
tar --create --one-file-system --hard-dereference --ignore-failed-read --warning=no-file-changed \
  --exclude=./.ssh/authorized_keys \
  --exclude=./.cache \
  --exclude=./.local/share/Trash \
  --exclude=./.local/share/browser/cache2 \
  --exclude=./.local/share/browser/startupCache \
  --exclude=./.local/share/browser/shader-cache \
  --exclude=./.local/share/browser/thumbnails \
  --exclude=./.local/share/browser/safebrowsing \
  --exclude=./.local/share/browser/storage/temporary \
  --exclude=./.local/share/browser/minidumps \
  --exclude=./.local/share/browser/crashes \
  --exclude=./.local/share/browser/datareporting \
  --exclude=./.local/share/browser/lock \
  --exclude=./.local/share/browser/.parentlock \
  --exclude=./.local/share/browser/parent.lock \
  -C \"$HOME\" .";

/// Extracts a host-validated gzipped tar archive into `$HOME` as the profile user.
/// Uses `--no-overwrite-dir` so existing non-empty directories (like `.ssh` `0700` and `.config`)
/// are merged with their permissions preserved while files/symlinks are safely replaced, and
/// excludes `authorized_keys`.
const RESTORE_SCRIPT: &str = "\
tar --extract --gzip --directory \"$HOME\" --no-same-owner --delay-directory-restore \
  --no-overwrite-dir --exclude=./.ssh/authorized_keys --exclude=.ssh/authorized_keys --file -";

/// Streams `$HOME` tar data over the profile's authenticated SSH login.
#[derive(Debug)]
pub struct SshUserData<'a, R, K> {
    pub ssh: &'a Ssh,
    pub runtime: &'a R,
    pub keys: &'a K,
}

fn drain_bounded(mut reader: impl Read) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if kept.len() < MAX_STDERR_BYTES {
                    let take = (MAX_STDERR_BYTES - kept.len()).min(n);
                    kept.extend_from_slice(&buf[..take]);
                }
            }
        }
    }
    kept
}

fn sh_c_args(script: &str) -> Result<Vec<String>> {
    // OpenSSH concatenates remote argv with spaces before handing it to the remote login shell.
    // Passing a single quoted `-c` script ensures word-splitting never breaks flags or arguments.
    let quoted = shell_quote(script).map_err(|e| format!("quote remote script: {e}"))?;
    Ok(vec!["sh".to_owned(), "-c".to_owned(), quoted])
}

impl<R: MachineRuntime, K: SshKeys> GuestUserData for SshUserData<'_, R, K> {
    fn export_home(
        &self,
        profile: &Profile,
        sink: &mut dyn FnMut(&mut dyn Read) -> Result<StagedUserData>,
    ) -> Result<StagedUserData> {
        let login = self.ssh.login(profile, self.runtime, self.keys)?;
        let remote = sh_c_args(EXPORT_SCRIPT)?;
        let mut child = login
            .command(&remote)?
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("ssh tar export stdout missing"))?;
        let stderr = child.stderr.take();
        let (staged_res, err_buf) = std::thread::scope(|s| {
            let err_reader = s.spawn(move || stderr.map(drain_bounded).unwrap_or_default());
            let res = sink(&mut stdout);
            drop(stdout);
            if res.is_err() {
                let _ = child.kill();
            }
            let err_buf = err_reader.join().unwrap_or_default();
            (res, err_buf)
        });
        let status = child.wait()?;
        let staged = staged_res?;
        if !status.success() && status.code() != Some(TAR_FILE_CHANGED) {
            let msg = String::from_utf8_lossy(&err_buf);
            return Err(format!("ssh export user data failed ({status}): {}", msg.trim()).into());
        }
        Ok(staged)
    }

    fn restore_home(&self, profile: &Profile, tar_gz: &mut dyn Read) -> Result<()> {
        let login = self.ssh.login(profile, self.runtime, self.keys)?;
        let remote = sh_c_args(RESTORE_SCRIPT)?;
        let mut child = login
            .command(&remote)?
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take();
        let stderr = child.stderr.take();
        let (copy_res, err_buf) = std::thread::scope(|s| {
            let err_reader = s.spawn(move || stderr.map(drain_bounded).unwrap_or_default());
            let copy_res = if let Some(mut stdin) = stdin.take() {
                match io::copy(tar_gz, &mut stdin) {
                    Ok(_) => Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                    Err(e) => Err(e),
                }
            } else {
                Ok(())
            };
            let err_buf = err_reader.join().unwrap_or_default();
            (copy_res, err_buf)
        });
        let status = child.wait()?;
        if !status.success() {
            let msg = String::from_utf8_lossy(&err_buf);
            return Err(format!("ssh restore user data failed ({status}): {}", msg.trim()).into());
        }
        copy_res?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_scripts_survive_openssh_space_joining_and_contain_no_single_quotes() {
        assert!(!EXPORT_SCRIPT.contains('\''));
        assert!(EXPORT_SCRIPT.contains("--hard-dereference"));
        assert!(!RESTORE_SCRIPT.contains('\''));
        assert!(!RESTORE_SCRIPT.contains("--unlink-first"));
        assert!(!RESTORE_SCRIPT.contains("--overwrite "));
        assert!(RESTORE_SCRIPT.contains("--no-overwrite-dir"));
        let args = sh_c_args("echo ok-test").unwrap();
        let joined = args.join(" ");
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &joined])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ok-test");
    }
}
