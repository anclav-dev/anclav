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
    /// It logs in with the app's key only; nothing else is tried unless you ask.
    Check {
        id: String,
        #[command(flatten)]
        add_key: crate::server_key::AddKeyArgs,
    },
    /// Create a dedicated `anclav` user on a root server, copy its SSH key, and switch login to `anclav`.
    SetupUser { id: String },
    /// Change how the app reaches a server (directly, through Tor, a proxy, WireGuard, or another server).
    Route {
        id: String,
        /// Reach it through another of your servers (its id) instead.
        #[arg(long, value_name = "SERVER", conflicts_with_all = ["exit", "proxy", "wg", "ssh_server", "tor_bridge", "saved_proxy"])]
        via: Option<String>,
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
    /// Take a profile's folder on its server over for this install, when the server says it
    /// belongs to another install but it is this one's (its data folder was restored or moved).
    Adopt {
        /// The profile on the server.
        profile: String,
        /// Take it over without asking.
        #[arg(long)]
        yes: bool,
    },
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
        ServerCmd::Check { id, add_key } => crate::server_key::check(ctx, &id, &add_key),
        ServerCmd::SetupUser { id } => setup_user(ctx, &id),
        ServerCmd::Route { id, via, route: args } => match via {
            Some(via) => route_via(ctx, &id, &via),
            None => route(ctx, &id, &args),
        },
        ServerCmd::AutoStart { id, state } => auto_start(ctx, &id, state),
        ServerCmd::Install { id } => install(ctx, &id),
        ServerCmd::Uninstall { id } => uninstall(ctx, &id),
        ServerCmd::Rm { id } => remove(ctx, &id),
        ServerCmd::Adopt { profile, yes } => adopt(ctx, &profile, yes),
    }
}

pub(crate) fn server_id(raw: &str) -> Result<ServerId> {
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

fn reject_ssh_server_route(args: &ExitArgs) -> Result<()> {
    let uses_ssh = args.ssh_server.is_some()
        || args.jump.endpoint.is_some()
        || args
            .exit
            .as_deref()
            .is_some_and(crate::exit_arg::ssh::is_ssh_exit_url)
        || args.ssh_key.is_some()
        || args.ssh_passphrase_file.is_some()
        || args.ssh_host_key.is_some()
        || args.trust_host_key;
    if uses_ssh {
        anyhow::bail!(
            "a server route cannot use an SSH exit or --ssh-jump; use --via <server-id>, direct, tor, a proxy, or WireGuard"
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
    reject_ssh_server_route(route)?;
    // A route is used from this computer only.
    let route = route
        .exit_for_new_with_ctx(ctx, anclav_app::ExitFor::ThisComputer)?
        .unwrap_or(Exit::System);
    ctx.prepare_secrets();
    let new = NewServer {
        name,
        host,
        port,
        user,
        key: key.map_or(KeyChoice::Generate, KeyChoice::Own),
        route,
        via: None,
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
        }
    }
    println!(
        "  next        anclav server check {} (then --password or --with-key <file> if it does not take the key)",
        server.id
    );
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
    reject_ssh_server_route(args)?;
    let current = ctx.servers_service().get(&sid)?;
    let exit = args
        .exit_with_ctx(Some(ctx), &current.route, crate::exit_arg::ssh::ForProfile::HERE)?
        .context("give --exit, --proxy, or --wg to set the server's route")?;
    ctx.prepare_secrets();
    let server = ctx.servers_service().set_route(&sid, &exit)?;
    ctx.relink_server(&sid);
    println!(
        "updated route for {} ({}): {}",
        server.name,
        server.id,
        route_summary(&server)
    );
    println!("  next        anclav server check {}", server.id);
    Ok(())
}

fn route_via(ctx: &Ctx, id: &str, via: &str) -> Result<()> {
    let (sid, through) = (server_id(id)?, server_id(via)?);
    ctx.prepare_secrets();
    let server = ctx.servers_service().set_via(&sid, &through)?;
    ctx.relink_server(&sid);
    println!(
        "updated route for {} ({}): {}",
        server.name,
        server.id,
        route_summary(&server)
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
    let default_entry = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .default_entry;
    ctx.servers_service().remove(&sid, &default_entry)?;
    ctx.relink_server(&sid);
    let _ = ctx.server_autostart.forget_server(&sid);
    println!("removed server {sid}");
    Ok(())
}

/// The word that confirms a take-over.
const ADOPT_WORD: &str = "adopt";

fn adopt(ctx: &Ctx, raw: &str, yes: bool) -> Result<()> {
    let id = anclav_domain::ProfileId::try_from(raw)?;
    let profile = ctx.profile_service().get(&id)?;
    let Some(sid) = profile.location.server() else {
        anyhow::bail!("profile {id} is on this computer, not on a server");
    };
    let server = ctx.servers_service().get(sid)?;
    if !yes {
        println!(
            "The folder of profile {id} on server {} will belong to this install from now on; \
             another install that used it is refused there afterwards.",
            server.name
        );
        print!("Type «{ADOPT_WORD}» to take it over: ");
        std::io::Write::flush(&mut std::io::stdout())?;
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line)?;
        if line.trim() != ADOPT_WORD {
            println!("nothing was changed");
            return Ok(());
        }
    }
    ctx.prepare_secrets();
    ctx.runtime
        .server()
        .adopt(&id)
        .map_err(anyhow::Error::from_boxed)
        .context("take the profile over")?;
    println!("profile {id} on {} belongs to this install now", server.name);
    Ok(())
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
