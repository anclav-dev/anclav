//! Where an SSH exit's host key is probed from (ADR 0034): the place its tunnel
//! will connect from, never past an entry hop.

use anclav_app::{ProbeFrom, keyscan_on_server, ssh_exit_probe_from};
use anclav_domain::{Location, Profile, ServerHost};
use anclav_net::{ProbedHostKey, host_key_from_keyscan, probe_ssh_host_key};
use anyhow::{Context, Result};

use crate::ctx::Ctx;

/// Whose SSH exit a host key is probed for.
#[derive(Debug, Clone)]
pub(crate) enum ProbeFor {
    Profile(Box<Profile>),
    /// A profile about to be made at this location (it takes the default entry hop).
    NewAt(Location),
}

/// The host key as seen from where the exit's tunnel will connect (ADR 0034):
/// refused while the default entry hop is on (an SSH exit never runs behind one,
/// and the probe would show the server this computer's address), asked on the
/// profile's server when it goes on one. A server's own route is probed from here.
pub(crate) fn probe_where_it_leaves(
    ctx: Option<&Ctx>,
    whose: Option<&ProbeFor>,
    host: &str,
    port: u16,
) -> Result<ProbedHostKey> {
    let from = probe_origin(ctx, whose)?;
    probe_from(ctx, from, host, port)
}

/// Where the host key of `whose` exit is read (`None`: a server's own route,
/// read here); refused while its entry hop is on.
pub(super) fn probe_origin(ctx: Option<&Ctx>, whose: Option<&ProbeFor>) -> Result<ProbeFrom> {
    let Some(whose) = whose else {
        return Ok(ProbeFrom::ThisComputer);
    };
    let ctx = ctx.context("probing an SSH exit's host key needs the app's data")?;
    let default_entry = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)
        .context("read the settings")?
        .default_entry;
    Ok(match whose {
        ProbeFor::Profile(p) => ssh_exit_probe_from(Some(p), &p.location, &default_entry)?,
        ProbeFor::NewAt(at) => ssh_exit_probe_from(None, at, &default_entry)?,
    })
}

/// The host key of `host:port` read `from` there: on this computer, or with
/// `ssh-keyscan` on the profile's server.
fn probe_from(ctx: Option<&Ctx>, from: ProbeFrom, host: &str, port: u16) -> Result<ProbedHostKey> {
    match from {
        ProbeFrom::ThisComputer => {
            // A kept server with a route is never dialed from this computer.
            if let Some(ctx) = ctx {
                let all = ctx.servers_service().list()?;
                if anclav_app::routed_at(&all, host, port).is_some() {
                    anyhow::bail!(
                        "{host} is one of your servers, reached only through its route: give --ssh-server <id> to use its checked key"
                    );
                }
            }
            Ok(probe_ssh_host_key(host, port)?)
        }
        ProbeFrom::Server(id) => {
            let ctx = ctx.context("probing an SSH exit's host key needs the app's data")?;
            let host = ServerHost::try_from(host)?;
            ctx.prepare_secrets();
            let out = keyscan_on_server(&ctx.servers, &ctx.vault, &*ctx.remote, &id, &host, port)?;
            Ok(host_key_from_keyscan(&out)?)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails by panicking")]

    use anclav_app::ServerStore;
    use anclav_domain::{KeyName, PublicExit, SSH_PORT, Server, ServerId, ServerKey, ServerName, ServerUser};

    use super::*;

    #[test]
    fn a_server_with_a_route_is_never_probed_from_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let mut server = Server::new(
            ServerId::try_from("00000000000000c1").unwrap(),
            ServerName::try_from("routed").unwrap(),
            ServerHost::try_from("198.51.100.30").unwrap(),
            SSH_PORT,
            ServerUser::try_from("me").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        server.route = PublicExit::Tor(anclav_domain::TorConfig::default());
        ctx.servers.save(&server).unwrap();

        let err = probe_from(Some(&ctx), ProbeFrom::ThisComputer, "198.51.100.30", 22)
            .unwrap_err()
            .to_string();
        assert!(err.contains("--ssh-server"), "{err}");
    }

    #[test]
    fn probe_from_server_prepares_secrets_before_keyscan() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let sid = ServerId::try_from("00000000000000c2").unwrap();
        assert!(probe_from(Some(&ctx), ProbeFrom::Server(sid), "198.51.100.31", 22).is_err());
        assert!(
            ctx.secrets_prepared(),
            "ProbeFrom::Server must prepare secrets before reading server vault secrets"
        );
    }
}
