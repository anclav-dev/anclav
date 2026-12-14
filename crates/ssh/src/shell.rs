//! `GuestShell` over ssh: a script goes in on standard input, so nothing of it is
//! on a command line in the guest.

use std::io::Write;
use std::process::Stdio;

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

impl<R: MachineRuntime, K: SshKeys> GuestShell for SshShell<'_, R, K> {
    fn run_script(&self, profile: &Profile, script: &str) -> Result<String> {
        let login = self.ssh.login(profile, self.runtime, self.keys)?;
        let mut child = login
            .command(&["bash".to_owned(), "-s".to_owned()])?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(script.as_bytes())?;
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            return Err(format!("ssh: {}", String::from_utf8_lossy(&out.stderr).trim()).into());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}
