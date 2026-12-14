//! CLI commands for the one-way port bridge and pinned ports (ADR 0023).

use anclav_app::RuntimeStatus;
use anclav_domain::{ProfileId, merge_ports};
use anyhow::Result;
use clap::Args;

use crate::ctx::Ctx;

#[derive(Args)]
pub struct PortArgs {
    /// Profile id.
    pub id: String,
    /// Guest TCP port (1–65535).
    pub port: u16,
}

#[derive(Args)]
pub struct PortPinArgs {
    /// Profile id.
    pub id: String,
    /// Guest TCP port (1–65535).
    pub port: u16,
    /// Remove the port from the profile's pinned list instead of pinning it.
    #[arg(long)]
    pub off: bool,
}

pub fn list(ctx: &Ctx, raw_id: &str) -> Result<()> {
    let pid = ProfileId::try_from(raw_id)?;
    let profile = ctx.profile_service().get(&pid)?;
    if !profile.location.is_local() {
        return Err(anclav_app::AppError::OnServer(pid).into());
    }
    let status = ctx.machines().status(&pid)?;
    let live = match &status {
        RuntimeStatus::Running { ports, .. } => ports.as_slice(),
        RuntimeStatus::Stopped { .. } => &[],
    };
    let merged = merge_ports(live, &profile.pinned_ports);
    if merged.is_empty() {
        println!("no servers listening");
        return Ok(());
    }
    for row in merged {
        let proc_name = if row.process.is_empty() {
            "-"
        } else {
            row.process.as_str()
        };
        let addr = row
            .host_port
            .map_or_else(|| "-".to_owned(), |hp| format!("127.0.0.1:{hp}"));
        let pin = if row.pinned { "pinned" } else { "-" };
        println!(":{:<5} {:<20} {:<20} {pin}", row.guest_port, proc_name, addr);
    }
    Ok(())
}

pub fn open(ctx: &Ctx, args: &PortArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let host_port = ctx.machines().port_open(&pid, args.port)?;
    println!("http://127.0.0.1:{host_port}");
    Ok(())
}

pub fn close(ctx: &Ctx, args: &PortArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    ctx.machines().port_close(&pid, args.port)?;
    println!("closed port {}", args.port);
    Ok(())
}

pub fn pin(ctx: &Ctx, args: &PortPinArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let pinned = !args.off;
    let profile = ctx
        .profile_service()
        .set_port_pinned(&pid, args.port, pinned, &ctx.runtime)?;
    if pinned {
        println!("pinned port {} (pinned: {:?})", args.port, profile.pinned_ports);
    } else {
        println!("unpinned port {} (pinned: {:?})", args.port, profile.pinned_ports);
    }
    Ok(())
}
