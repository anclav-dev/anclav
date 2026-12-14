//! Programs run as the profile's user, never as root: the machine's own
//! permissions decide what they may do. The agent's asks about the user's
//! files and the harnesses' accounts run in such children.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::system::account;

/// The profile's user, as each child runs.
pub struct AsUser {
    uid: u32,
    gid: u32,
    home: PathBuf,
    /// This binary, which answers asks as the user given an argument.
    exe: PathBuf,
}

impl AsUser {
    pub fn new(user: &str) -> Result<Self> {
        let (uid, gid, home) = account(user)?;
        if uid == 0 {
            bail!("the user's children never run as root");
        }
        Ok(Self {
            uid,
            gid,
            home,
            exe: std::env::current_exe().context("find the agent's binary")?,
        })
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// This binary as the user, with `args`.
    pub fn this<const N: usize>(&self, args: [&str; N]) -> Command {
        let mut cmd = self.command(&self.exe);
        cmd.args(args);
        cmd
    }

    /// `program` as the user, in a plain environment.
    pub fn command(&self, program: &Path) -> Command {
        let mut cmd = Command::new(program);
        cmd.env_clear()
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C.UTF-8")
            .current_dir("/")
            .uid(self.uid)
            .gid(self.gid);
        cmd
    }
}
