//! `anclav new`: create a profile locally or on a remote server.

use anclav_app::NewProfileOptions;
use anclav_domain::{FolderId, Location, ServerHealth, ServerId};
use anyhow::Result;
use rand::rng;

use crate::ctx::Ctx;
use crate::exit_arg::ExitArgs;
use crate::server::OnOff;
use crate::show::show;

#[derive(clap::Args)]
pub(crate) struct NewArgs {
    pub(crate) name: String,
    /// Place the profile on a remote server instead of this computer.
    #[arg(long)]
    pub(crate) server: Option<String>,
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
    let exit = args.exit.exit_for_new()?;
    let folder_id = args.folder.as_deref().map(FolderId::try_from).transpose()?;
    let (location, server_free_bytes) = match args.server.as_deref() {
        Some(raw_sid) => {
            let sid = ServerId::try_from(raw_sid)?;
            let place = if args.encrypted {
                ctx.servers_service().place_encrypted(&sid)?
            } else {
                ctx.servers_service().place(&sid)?
            };
            let free = match ctx.servers_service().get(&sid).ok().map(|s| s.health) {
                Some(ServerHealth::Checked { facts }) => facts.free_bytes,
                _ => None,
            };
            (place, free)
        }
        None => (Location::Local, None),
    };
    if exit.is_some() || args.encrypted {
        ctx.prepare_secrets();
    }
    let options = NewProfileOptions {
        agents_enabled: !matches!(args.agents, Some(OnOff::Off)),
        vault_enabled: matches!(args.vault, Some(OnOff::On)),
        ..NewProfileOptions::default()
    };
    let svc = ctx.profile_service();
    let mut r = rng();
    let device = svc.draw(&mut r);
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
    if let Some(exit) = exit {
        p = svc.set_exit(&p.id, &exit)?;
    }
    ctx.refresh_ssh_config_if_enabled();
    show(&p);
    Ok(())
}
