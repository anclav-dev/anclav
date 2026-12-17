//! `anclav new`: create a profile locally or on a remote server.

use anclav_app::NewProfileOptions;
use anclav_domain::{FolderId, Location, PublicExit, ServerHealth, ServerId, ServerMode, UserName};
use anyhow::Result;
use clap::ValueEnum;
use rand::rng;

use crate::ctx::Ctx;
use crate::exit_arg::ExitArgs;
use crate::server::OnOff;
use crate::show::show;

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuntimeModeArg {
    Vm,
    Direct,
}

impl From<RuntimeModeArg> for ServerMode {
    fn from(m: RuntimeModeArg) -> Self {
        match m {
            RuntimeModeArg::Vm => Self::MicroVm,
            RuntimeModeArg::Direct => Self::DirectHost,
        }
    }
}

#[derive(clap::Args)]
pub(crate) struct NewArgs {
    pub(crate) name: String,
    /// Place the profile on a remote server instead of this computer.
    #[arg(long)]
    pub(crate) server: Option<String>,
    /// Execution mode on a remote server (`vm` for KVM microVM, `direct` for non-KVM Direct VPS).
    #[arg(long, value_enum)]
    pub(crate) mode: Option<RuntimeModeArg>,
    /// Encrypt the profile's disk (AES-256 container locally, or gocryptfs on a server).
    #[arg(long)]
    pub(crate) encrypted: bool,
    /// Assign the new profile to an existing folder id.
    #[arg(long)]
    pub(crate) folder: Option<String>,
    /// Optional AI agents module (`on` or `off`, default `on`).
    #[arg(long, value_enum)]
    pub(crate) agents: Option<OnOff>,
    /// Optional per-profile encrypted credentials Vault module (`on` or `off`, default `off`).
    #[arg(long, value_enum)]
    pub(crate) vault: Option<OnOff>,
    #[command(flatten)]
    pub(crate) exit: ExitArgs,
}

pub(crate) fn run(ctx: &Ctx, args: &NewArgs) -> Result<()> {
    if args.encrypted && args.mode == Some(RuntimeModeArg::Direct) {
        return Err(anclav_app::AppError::DirectHostUnsupported {
            feature: "disk encryption",
        }
        .into());
    }
    let folder_id = args.folder.as_deref().map(FolderId::try_from).transpose()?;
    let (location, runtime_mode, server_free_bytes, server_user) = match args.server.as_deref() {
        Some(raw_sid) => {
            let sid = ServerId::try_from(raw_sid)?;
            let (place, mode) = if args.encrypted {
                (ctx.servers_service().place_encrypted(&sid)?, ServerMode::MicroVm)
            } else {
                ctx.servers_service()
                    .place_with_mode(&sid, args.mode.map(ServerMode::from))?
            };
            let srv = ctx.servers_service().get(&sid).ok();
            let free = match srv.as_ref().map(|s| &s.health) {
                Some(ServerHealth::Checked { facts }) => facts.free_bytes,
                _ => None,
            };
            let user = srv.and_then(|s| UserName::direct_host_login(s.user.as_str()).ok());
            (place, mode, free, user)
        }
        None => (Location::Local, ServerMode::MicroVm, None, None),
    };
    // After the place: an SSH exit's host key is probed from where it will connect.
    let whose = crate::exit_arg::ssh::ProbeFor::NewAt(location.clone());
    let exit_for = if args.server.is_some() {
        anclav_app::ExitFor::Server
    } else {
        anclav_app::ExitFor::ThisComputer
    };
    let for_new = crate::exit_arg::ssh::ForProfile {
        exit_for,
        current: &anclav_domain::Exit::None,
    };
    // A proxy of the list is bound after the profile is made, never copied.
    let exit = if args.exit.saved_proxy.is_some() {
        None
    } else {
        args.exit.exit_for(ctx, &PublicExit::None, for_new, whose)?
    };
    if exit.is_some() || args.encrypted {
        ctx.prepare_secrets();
    }
    let options = NewProfileOptions {
        agents_enabled: !matches!(args.agents, Some(OnOff::Off)),
        vault_enabled: matches!(args.vault, Some(OnOff::On)),
        runtime_mode,
        ..NewProfileOptions::default()
    };
    let svc = ctx.profile_service();
    let mut r = rng();
    let mut device = svc.draw(&mut r);
    if runtime_mode.is_direct_host()
        && let Some(user) = server_user
    {
        device.user = user;
    }
    let resources = if location.is_local() {
        svc.new_resources()
    } else {
        svc.new_resources_for_server(server_free_bytes)
    };
    let mut p = ctx
        .folder_service()
        .with_verified_folder(folder_id.as_ref(), |fid| match (args.encrypted, &location) {
            (true, Location::Local) => svc.create_local_encrypted_with_options(
                &args.name,
                device,
                resources,
                fid,
                options,
                ctx.local_crypt.as_ref(),
            ),
            (true, Location::Server(_)) => svc.create_encrypted_on_server_with_options(
                &args.name,
                device,
                resources,
                location,
                fid,
                options,
                &ctx.servers,
            ),
            (false, _) => {
                svc.create_in_folder_with_options(&args.name, device, resources, location, fid, options)
            }
        })?;
    if !runtime_mode.is_direct_host() {
        if let Some(id) = args.exit.saved_proxy()? {
            p = svc.set_saved_exit(&p.id, &id, &ctx.proxies)?;
        } else if let Some(exit) = exit {
            p = svc.set_exit(&p.id, &exit)?;
        }
    }
    ctx.refresh_ssh_config_if_enabled();
    show(&p);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_with_direct_mode_is_rejected_explicitly() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let args = NewArgs {
            name: "DirectEnc".into(),
            server: Some("vps1".into()),
            mode: Some(RuntimeModeArg::Direct),
            encrypted: true,
            folder: None,
            agents: None,
            vault: None,
            exit: ExitArgs::default(),
        };
        let err = run(&ctx, &args).unwrap_err();
        assert!(
            err.downcast_ref::<anclav_app::AppError>()
                .is_some_and(|e| matches!(e, anclav_app::AppError::DirectHostUnsupported { .. })),
            "{err:#}"
        );
    }
}
