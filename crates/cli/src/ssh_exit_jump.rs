//! A bastion has its own identity and pin. The target's --trust-host-key
//! never approves an unknown bastion.
use super::{Ctx, SshExitResolve, read_passphrase_file, read_private_key_file, resolve_host_key};
use crate::exit_arg::JumpArgs;
use anclav_domain::{SshJumpHost, parse_ssh_exit_url};
use anyhow::{Context, Result, bail};

pub(super) fn resolve(
    args: &JumpArgs,
    ctx: Option<&Ctx>,
    opts: &SshExitResolve<'_>,
) -> Result<Option<Box<SshJumpHost>>> {
    let Some(url) = args.endpoint.as_deref() else {
        return Ok(None);
    };
    let (user, host, port) = parse_ssh_exit_url(url)?;
    if let Some(ctx) = ctx
        && anclav_app::routed_at(&ctx.servers_service().list()?, &host, port).is_some()
    {
        bail!("the SSH jump host requires a saved server route");
    }
    let mut key = read_private_key_file(
        args.key
            .as_deref()
            .context("--ssh-jump requires --ssh-jump-key")?,
    )?;
    let pass = args
        .passphrase_file
        .as_deref()
        .map(read_passphrase_file)
        .transpose()?
        .flatten();
    let jump_opts = SshExitResolve {
        ssh_host_key: args.host_key.as_deref(),
        trust_host_key: false,
        probe_for: opts.probe_for.clone(),
        endpoint_override: None,
        jump: None,
        ..*opts
    };
    let pin = resolve_host_key(ctx, &host, port, &jump_opts, None)?;
    Ok(Some(Box::new(SshJumpHost::new(
        &host,
        port,
        &user,
        &pin,
        std::mem::take(&mut *key),
        pass.map(|mut p| std::mem::take(&mut *p)),
    )?)))
}
#[cfg(test)]
mod tests {
    use super::super::tests::{SAMPLE_HOST_KEY, SAMPLE_PRIV_KEY};
    use crate::Cli;
    use anclav_domain::{Exit, PublicExit};
    use clap::Parser;

    use crate::exit_arg::ExitArgs;

    #[derive(Parser)]
    struct Flags {
        #[command(flatten)]
        exit: ExitArgs,
    }

    #[test]
    fn cli_jump_requires_its_own_key_and_keeps_the_two_pins_separate() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let jump = dir.path().join("jump");
        let pass = dir.path().join("pass");
        std::fs::write(&target, SAMPLE_PRIV_KEY).unwrap();
        std::fs::write(&jump, SAMPLE_PRIV_KEY.replace("SECRET", "OTHER")).unwrap();
        std::fs::write(&pass, "second-password\n").unwrap();
        let jump_pin = SAMPLE_HOST_KEY.replace("IOMq", "IOMr");
        let flags = [
            "anclav",
            "set",
            "work",
            "--exit",
            "ssh://alice@target.internal",
            "--ssh-key",
            target.to_str().unwrap(),
            "--ssh-host-key",
            SAMPLE_HOST_KEY,
            "--ssh-jump",
            "ssh://bob@bastion.example:2200",
        ];
        assert!(Cli::try_parse_from(flags).is_err());
        let keys = [
            "--ssh-jump-key",
            jump.to_str().unwrap(),
            "--ssh-jump-host-key",
            &jump_pin,
            "--ssh-jump-passphrase-file",
            pass.to_str().unwrap(),
        ];
        assert!(Cli::try_parse_from(flags.into_iter().chain(keys)).is_ok());
        assert!(Cli::try_parse_from(flags.into_iter().chain(keys).chain(["--ssh-server", "id"])).is_err());
        let args = Flags::parse_from(
            ["anclav"]
                .into_iter()
                .chain(flags[3..].iter().copied())
                .chain(keys),
        )
        .exit;
        let Some(Exit::Ssh(ssh)) = args.exit(&PublicExit::None).unwrap() else {
            unreachable!()
        };
        let via = ssh.jump.as_ref().unwrap();
        assert_eq!(via.host_key, jump_pin);
        assert_eq!(ssh.host_key, SAMPLE_HOST_KEY);
        assert_eq!(via.port, 2200);
        assert_eq!(via.user, "bob");
        assert_eq!(via.passphrase.as_deref(), Some("second-password"));
        assert!(ssh.passphrase.is_none());
        assert_ne!(ssh.private_key, via.private_key);
        assert_eq!(ssh.host, "target.internal");
    }
}
