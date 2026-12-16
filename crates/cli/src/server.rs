//! `anclav server`: manage remote Linux KVM servers (ADR 0019).

use anclav_app::{InstallStep, KeyChoice, NewServer, ServerAutoStartStore};
use anclav_domain::{Exit, ServerHealth, ServerId, ServerKey};
use anyhow::{Context, Result};
use clap::{Subcommand, ValueEnum};
use rand::rng;

use crate::ctx::Ctx;
use crate::exit_arg::ExitArgs;
use crate::server_fmt::{health_summary, print_server_details, route_summary};

const DEFAULT_SSH_PORT: u16 = 22;

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnOff {
    On,
    Off,
}

#[derive(Subcommand, Debug)]
pub enum ServerCmd {
    /// List saved servers, their endpoint, health, and auto-start setting.
    List,
    /// Save a new remote server (run `anclav server check <id>` next to probe and pin its host key).
    Add {
        /// Display name for the server.
        name: String,
        /// Hostname or IP address.
        host: String,
        /// SSH login user on the server.
        #[arg(long)]
        user: String,
        /// SSH port on the server.
        #[arg(long, default_value_t = DEFAULT_SSH_PORT)]
        port: u16,
        /// Name of an existing key pair in `~/.ssh` (omit to generate a dedicated key in the secret store).
        #[arg(long)]
        key: Option<String>,
        #[command(flatten)]
        route: ExitArgs,
    },
    /// Connect to a server, pin its host key on first contact, and print its capabilities.
    Check { id: String },
    /// Create a dedicated `anclav` user on a root server, copy its SSH key, and switch login to `anclav`.
    SetupUser { id: String },
    /// Change how the app reaches a server (directly, through a proxy, or WireGuard).
    Route {
        id: String,
        #[command(flatten)]
        route: ExitArgs,
    },
    /// Control whether machines that ran start again after the server reboots.
    AutoStart {
        id: String,
        #[arg(value_enum)]
        state: OnOff,
    },
    /// Upload and install (or update) the `anclav-remote` server part on the server.
    Install { id: String },
    /// Remove the `anclav-remote` server part from the server (refused while profiles live there).
    Uninstall { id: String },
    /// Forget a saved server (refused while profiles live there).
    Rm { id: String },
}

pub fn run(ctx: &Ctx, cmd: ServerCmd) -> Result<()> {
    match cmd {
        ServerCmd::List => list(ctx),
        ServerCmd::Add {
            name,
            host,
            user,
            port,
            key,
            route,
        } => add(ctx, name, host, user, port, key, &route),
        ServerCmd::Check { id } => check(ctx, &id),
        ServerCmd::SetupUser { id } => setup_user(ctx, &id),
        ServerCmd::Route { id, route: args } => route(ctx, &id, &args),
        ServerCmd::AutoStart { id, state } => auto_start(ctx, &id, state),
        ServerCmd::Install { id } => install(ctx, &id),
        ServerCmd::Uninstall { id } => uninstall(ctx, &id),
        ServerCmd::Rm { id } => remove(ctx, &id),
    }
}

fn server_id(raw: &str) -> Result<ServerId> {
    Ok(ServerId::try_from(raw)?)
}

fn list(ctx: &Ctx) -> Result<()> {
    let servers = ctx.servers_service().list()?;
    if servers.is_empty() {
        println!("no servers saved");
        return Ok(());
    }
    for s in &servers {
        let auto = if s.auto_start { "on" } else { "off" };
        println!(
            "{:<18} {:<20} {}@{}:{}  {}  auto-start:{}",
            s.id.as_str(),
            s.name.as_str(),
            s.user.as_str(),
            s.host.as_str(),
            s.port.get(),
            health_summary(s),
            auto,
        );
    }
    Ok(())
}

fn add(
    ctx: &Ctx,
    name: String,
    host: String,
    user: String,
    port: u16,
    key: Option<String>,
    route: &ExitArgs,
) -> Result<()> {
    let route = route.exit_for_new_with_ctx(ctx)?.unwrap_or(Exit::System);
    ctx.prepare_secrets();
    let new = NewServer {
        name,
        host,
        port,
        user,
        key: key.map_or(KeyChoice::Generate, KeyChoice::Own),
        route,
    };
    let server = ctx.servers_service().add(new, &mut rng())?;
    println!(
        "added server {} ({}) {}@{}:{}",
        server.name,
        server.id,
        server.user,
        server.host,
        server.port.get()
    );
    match &server.key {
        ServerKey::Own(k) => println!("  key         ~/.ssh/{k}"),
        ServerKey::Keychain(public) => {
            println!("  key         generated in secret store");
            println!("  public key  {public}");
            println!("  add the public key to the server's ~/.ssh/authorized_keys before checking");
        }
    }
    println!("  next        anclav server check {}", server.id);
    Ok(())
}

fn check(ctx: &Ctx, id: &str) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    let server = ctx.servers_service().check(&sid)?;
    print_server_details(ctx, &server);
    Ok(())
}

fn setup_user(ctx: &Ctx, id: &str) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    let server = ctx.servers_service().setup_dedicated_user(&sid)?;
    println!("switched {} ({}) to user {}", server.name, server.id, server.user);
    print_server_details(ctx, &server);
    if server.usable() {
        println!("  next        anclav new <name> --server {}", server.id);
    } else if matches!(&server.health, ServerHealth::Checked { facts } if facts.installable()) {
        println!("  next        anclav server install {}", server.id);
    } else {
        println!("  next        anclav server check {}", server.id);
    }
    Ok(())
}

fn route(ctx: &Ctx, id: &str, args: &ExitArgs) -> Result<()> {
    let sid = server_id(id)?;
    let current = ctx.servers_service().get(&sid)?;
    let exit = args
        .exit_with_ctx(Some(ctx), &current.route)?
        .context("give --exit, --proxy, or --wg to set the server's route")?;
    ctx.prepare_secrets();
    let server = ctx.servers_service().set_route(&sid, &exit)?;
    println!(
        "updated route for {} ({}): {}",
        server.name,
        server.id,
        route_summary(&server.route)
    );
    println!("  next        anclav server check {}", server.id);
    Ok(())
}

fn auto_start(ctx: &Ctx, id: &str, state: OnOff) -> Result<()> {
    let sid = server_id(id)?;
    let enabled = matches!(state, OnOff::On);
    let server = ctx.servers_service().set_auto_start(&sid, enabled)?;
    println!(
        "auto-start for {} ({}): {}",
        server.name,
        server.id,
        if server.auto_start { "on" } else { "off" }
    );
    Ok(())
}

fn install(ctx: &Ctx, id: &str) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    let mut last_percent = None;
    let server = ctx
        .servers_service()
        .install(&sid, &ctx.parts, &mut |step| match step {
            InstallStep::Checking => println!("checking server..."),
            InstallStep::Uploading { sent, total } if total > 0 => {
                let pct = sent.saturating_mul(100) / total;
                if last_percent != Some(pct) && (pct == 0 || pct == 100 || pct % 25 == 0) {
                    last_percent = Some(pct);
                    println!("uploading server part... {pct}%");
                }
            }
            InstallStep::Uploading { .. } => println!("uploading server part..."),
            InstallStep::Unpacking => println!("unpacking server part..."),
            InstallStep::Installing => println!("installing server part..."),
        })?;
    println!("installed server part on {} ({})", server.name, server.id);
    print_server_details(ctx, &server);
    Ok(())
}

fn uninstall(ctx: &Ctx, id: &str) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    let server = ctx.servers_service().uninstall(&sid)?;
    println!("uninstalled server part on {} ({})", server.name, server.id);
    Ok(())
}

fn remove(ctx: &Ctx, id: &str) -> Result<()> {
    let sid = server_id(id)?;
    ctx.prepare_secrets();
    ctx.servers_service().remove(&sid)?;
    let _ = ctx.server_autostart.forget_server(&sid);
    println!("removed server {sid}");
    Ok(())
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
