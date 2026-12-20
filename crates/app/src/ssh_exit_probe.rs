//! Where an SSH exit's host key is asked for before the person confirms it
//! (ADR 0034): from where the tunnel itself will connect, never from this
//! computer's own address when the tunnel would not leave from there.

use anclav_domain::{EntryError, EntryRoute, Location, PROBE_LIMIT, Profile, Server, ServerHost, ServerId};

use crate::entry::effective_entry_route;
use crate::error::{AppError, StepExt};
use crate::ports::{RemoteHost, ServerStore, ServerVault};

/// Where to ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeFrom {
    /// The profile is on this computer: its tunnel leaves from here.
    ThisComputer,
    /// The profile is on this server: its tunnel leaves from there.
    Server(ServerId),
}

/// Where the SSH exit of `profile` (or of a new profile at `location`, which takes
/// the default entry hop when local) is probed from. An SSH exit never runs behind
/// an entry hop, so when the effective one is not off the probe is refused with the
/// error a start would give: asking from this computer would show the exit's server
/// the address the hop is there to hide.
pub fn ssh_exit_probe_from(
    profile: Option<&Profile>,
    location: &Location,
    default_entry: &EntryRoute,
) -> Result<ProbeFrom, AppError> {
    let route = profile.map_or_else(
        || {
            if location.is_local() {
                default_entry.clone()
            } else {
                EntryRoute::Off
            }
        },
        |p| effective_entry_route(p, default_entry),
    );
    if !route.is_off() {
        return Err(AppError::Entry {
            id: profile.map(|p| p.id.clone()),
            source: EntryError::IncompatibleWithSshExit,
        });
    }
    Ok(match profile.map_or(location, |p| &p.location) {
        Location::Local => ProbeFrom::ThisComputer,
        Location::Server(id) => ProbeFrom::Server(id.clone()),
    })
}

/// `ssh-keyscan`'s output for `host:port`, run on `server` (its own `ssh-keyscan`,
/// over the app's connection to it).
pub fn keyscan_on_server(
    servers: &impl ServerStore,
    vault: &impl ServerVault,
    remote: &impl RemoteHost,
    server: &ServerId,
    host: &ServerHost,
    port: u16,
) -> Result<String, AppError> {
    let found: Server = servers
        .list()
        .step("list servers")?
        .into_iter()
        .find(|s| &s.id == server)
        .ok_or_else(|| {
            AppError::at(
                "find the profile's server",
                "the server is not there any more".into(),
            )
        })?;
    let secrets = vault.get(server).step("read the server's secrets")?;
    remote.connect(&found, &secrets).step("connect to the server")?;
    // `host` is a checked host name or address: nothing in it reads as an option
    // or a shell word.
    let command = format!(
        "ssh-keyscan -T 10 -p {port} -t ed25519,ecdsa,rsa -- {}",
        host.as_str()
    );
    let ran = remote
        .exec(&found, &command, &[], PROBE_LIMIT)
        .step("probe the host key from the server")?;
    Ok(String::from_utf8_lossy(&ran.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::EntryOverride;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use crate::fakes::{FakeHost, FakeStore, FakeVault};
    use crate::profiles::ProfileService;

    fn hop() -> EntryRoute {
        EntryRoute::Tor { port: 9050 }
    }

    #[test]
    fn a_probe_behind_an_entry_hop_is_refused_as_a_start_would_be() {
        let refused = ssh_exit_probe_from(None, &Location::Local, &hop()).unwrap_err();
        assert!(
            matches!(
                refused,
                AppError::Entry {
                    source: EntryError::IncompatibleWithSshExit,
                    ..
                }
            ),
            "{refused:?}"
        );
        let (store, vault) = (FakeStore::default(), FakeVault::default());
        let mut p = ProfileService::new(&store, &FakeHost, &vault)
            .create("Work", &mut StdRng::seed_from_u64(3))
            .unwrap();
        // Its own hop off: probed from here although the default has one.
        p.entry = EntryOverride::Off;
        assert_eq!(
            ssh_exit_probe_from(Some(&p), &Location::Local, &hop()).unwrap(),
            ProbeFrom::ThisComputer
        );
        p.entry = EntryOverride::Inherit;
        assert!(ssh_exit_probe_from(Some(&p), &Location::Local, &hop()).is_err());
    }

    #[test]
    fn a_profile_on_a_server_is_probed_from_that_server() {
        let server = ServerId::try_from("0123456789abcdef").unwrap();
        let at = Location::Server(server.clone());
        assert_eq!(
            ssh_exit_probe_from(None, &at, &EntryRoute::Off).unwrap(),
            ProbeFrom::Server(server)
        );
        assert_eq!(
            ssh_exit_probe_from(None, &Location::Local, &EntryRoute::Off).unwrap(),
            ProbeFrom::ThisComputer
        );
    }

    #[test]
    fn a_new_profile_on_a_server_ignores_local_default_entry_when_probing() {
        let server = ServerId::try_from("0123456789abcdef").unwrap();
        let at = Location::Server(server.clone());
        assert_eq!(
            ssh_exit_probe_from(None, &at, &hop()).unwrap(),
            ProbeFrom::Server(server)
        );
        let refused = ssh_exit_probe_from(None, &Location::Local, &hop()).unwrap_err();
        assert!(
            matches!(
                refused,
                AppError::Entry {
                    id: None,
                    source: EntryError::IncompatibleWithSshExit,
                }
            ),
            "{refused:?}"
        );
    }
}
