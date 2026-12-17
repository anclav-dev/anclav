//! CLI commands for the one-way port bridge and pinned ports (ADR 0023).

use anclav_app::RuntimeStatus;
use anclav_domain::{PortStatus, ProfileId, merge_ports, shown};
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
    if !profile.location.is_local() && !profile.is_direct_host() {
        return Err(anclav_app::AppError::OnServer(pid).into());
    }
    if profile.is_direct_host() {
        ctx.prepare_secrets();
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
    for row in &merged {
        println!("{}", port_row(row));
    }
    Ok(())
}

/// One row of `anclav ports`: the process name is the machine's word, shown
/// with anything that could steer the terminal escaped.
fn port_row(row: &PortStatus) -> String {
    let proc_name = if row.process.is_empty() {
        "-".to_owned()
    } else {
        shown(&row.process)
    };
    let addr = row
        .host_port
        .map_or_else(|| "-".to_owned(), |hp| format!("127.0.0.1:{hp}"));
    let pin = if row.pinned { "pinned" } else { "-" };
    format!(":{:<5} {:<20} {:<20} {pin}", row.guest_port, proc_name, addr)
}

pub fn open(ctx: &Ctx, args: &PortArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let profile = ctx.profile_service().get(&pid)?;
    if profile.is_direct_host() {
        ctx.prepare_secrets();
    }
    let host_port = ctx.machines().port_open(&pid, args.port)?;
    println!("http://127.0.0.1:{host_port}");
    Ok(())
}

pub fn close(ctx: &Ctx, args: &PortArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let profile = ctx.profile_service().get(&pid)?;
    if profile.is_direct_host() {
        ctx.prepare_secrets();
    }
    ctx.machines().port_close(&pid, args.port)?;
    println!("closed port {}", args.port);
    Ok(())
}

pub fn pin(ctx: &Ctx, args: &PortPinArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.id.as_str())?;
    let profile = ctx.profile_service().get(&pid)?;
    if profile.is_direct_host() {
        ctx.prepare_secrets();
    }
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

#[cfg(test)]
mod tests {
    use anclav_app::{AppError, NewProfileOptions};
    use anclav_domain::{Location, ServerId, ServerMode};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn create_server_profile(ctx: &Ctx, name: &str, mode: ServerMode, seed: u64) -> ProfileId {
        let svc = ctx.profile_service();
        let mut rng = StdRng::seed_from_u64(seed);
        svc.create_in_folder_with_options(
            name,
            svc.draw(&mut rng),
            svc.new_resources(),
            // A Direct VPS server hosts its one profile only (ADR 0032): a server of its own.
            Location::Server(
                ServerId::try_from(if mode.is_direct_host() {
                    "0123456789abcdef"
                } else {
                    "fedcba9876543210"
                })
                .unwrap(),
            ),
            None,
            NewProfileOptions {
                runtime_mode: mode,
                ..NewProfileOptions::default()
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn a_process_name_from_the_machine_never_steers_the_terminal() {
        let row = PortStatus {
            guest_port: 8000,
            process: "\u{1b}]52;c;aGk=\u{7}node".to_owned(),
            host_port: Some(40_000),
            pinned: false,
            listening: true,
        };
        let line = port_row(&row);
        assert!(!line.chars().any(char::is_control), "{line:?}");
        assert!(
            line.contains("node") && line.contains("127.0.0.1:40000"),
            "{line}"
        );
    }

    #[test]
    fn ports_list_allows_direct_host_and_rejects_remote_microvm() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let vm_id = create_server_profile(&ctx, "RemoteVm", ServerMode::MicroVm, 1);
        let err = list(&ctx, vm_id.as_str()).unwrap_err();
        assert!(
            err.downcast_ref::<AppError>()
                .is_some_and(|e| matches!(e, AppError::OnServer(_))),
            "{err:#}"
        );
        assert!(!ctx.secrets_prepared());

        let direct_id = create_server_profile(&ctx, "DirectVps", ServerMode::DirectHost, 2);
        let err = list(&ctx, direct_id.as_str()).unwrap_err();
        assert!(
            !err.downcast_ref::<AppError>()
                .is_some_and(|e| matches!(e, AppError::OnServer(_))),
            "DirectHost must pass the ports list guard, got: {err:#}"
        );
        assert!(ctx.secrets_prepared());
    }

    #[test]
    fn ports_open_and_close_prepare_secrets_for_direct_host() {
        for is_open in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let ctx = Ctx::for_tests(dir.path());
            let direct_id = create_server_profile(&ctx, "DirectVps", ServerMode::DirectHost, 3);
            let args = PortArgs {
                id: direct_id.as_str().to_owned(),
                port: 8080,
            };
            let _ = if is_open {
                open(&ctx, &args)
            } else {
                close(&ctx, &args)
            };
            assert!(ctx.secrets_prepared());
        }
    }
}
