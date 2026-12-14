//! Logging into a machine (`anclav-ssh` builds the command line).

use std::os::unix::process::CommandExt;
use std::process::Command;

use anclav_domain::Profile;
use anyhow::{Context, Result};

use crate::ctx::Ctx;

/// The ssh command line for a profile, ready to run.
pub fn command(ctx: &Ctx, profile: &Profile, remote: &[String]) -> Result<Command> {
    ctx.login(profile)?
        .command(remote)
        .map_err(anyhow::Error::from_boxed)
}

/// Replaces this process with ssh.
pub fn exec(ctx: &Ctx, profile: &Profile, remote: &[String]) -> Result<()> {
    let err = command(ctx, profile, remote)?.exec();
    Err(err).context("run ssh")
}
