//! `GuestShell` over ssh: a script goes in on standard input, so nothing of it is
//! on a command line in the guest.

use std::io::{self, Write};
use std::process::{Child, Output, Stdio};

use anclav_app::{GuestShell, MachineRuntime, SshKeys};
use anclav_domain::Profile;

use crate::Result;
use crate::login::Ssh;

#[derive(Debug)]
pub struct SshShell<'a, R, K> {
    pub ssh: &'a Ssh,
    pub runtime: &'a R,
    pub keys: &'a K,
}

/// Feeds `input` to `child`'s stdin concurrently on a scoped thread (ignoring
/// `BrokenPipe`) while waiting for the child so large scripts (>64 KiB) cannot
/// deadlock and early-exiting children are always reaped.
fn run_with_stdin(mut child: Child, input: &[u8]) -> io::Result<Output> {
    let stdin = child.stdin.take();
    let (write_res, out_res) = std::thread::scope(|s| {
        let writer = s.spawn(move || -> io::Result<()> {
            if let Some(mut stdin) = stdin {
                match stdin.write_all(input) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        });
        let out_res = child.wait_with_output();
        let write_res = writer
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("stdin writer thread panicked")));
        (write_res, out_res)
    });
    let out = out_res?;
    if out.status.success() {
        write_res?;
    }
    Ok(out)
}

impl<R: MachineRuntime, K: SshKeys> GuestShell for SshShell<'_, R, K> {
    fn run_script(&self, profile: &Profile, script: &str) -> Result<String> {
        let login = self.ssh.login(profile, self.runtime, self.keys)?;
        let child = login
            .command(&["bash".to_owned(), "-s".to_owned()])?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let out = run_with_stdin(child, script.as_bytes())?;
        if !out.status.success() {
            return Err(format!("ssh: {}", String::from_utf8_lossy(&out.stderr).trim()).into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn large_stdin_does_not_deadlock_and_broken_pipe_reaps_child() {
        let payload = vec![b'x'; 256 * 1024];
        let child = Command::new("/bin/sh")
            .args(["-c", "cat"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = run_with_stdin(child, &payload).unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout.len(), payload.len());

        let failing = Command::new("/bin/sh")
            .args(["-c", "echo boom >&2; exit 1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = run_with_stdin(failing, &payload).unwrap();
        assert!(!out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stderr).trim(), "boom");
    }
}
