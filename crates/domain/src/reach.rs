//! What a profile's agents need to reach through its exit, and how asking the
//! exit for each of those hosts came out (ADR 0022). The hosts come from the
//! catalogs: each installed harness's own (`Package::needs`), the API of each
//! provider it reads whose key the profile has, and the person's endpoints on
//! the internet (ADR 0016).

use crate::endpoint::{EndpointName, Reach};
use crate::harness::Harness;
use crate::profile::Profile;

/// Where the APIs and sign-in pages listen.
pub const HTTPS_PORT: u16 = 443;

/// Who needs a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeededBy {
    Harness(Harness),
    Endpoint(EndpointName),
}

/// A host the exit must let through, and who needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeededHost {
    pub host: String,
    pub port: u16,
    pub by: Vec<NeededBy>,
}

/// The hosts `profile`'s agents need, each once, in the order the harnesses and
/// endpoints come.
pub fn needed_hosts(profile: &Profile) -> Vec<NeededHost> {
    let mut found: Vec<NeededHost> = Vec::new();
    let mut add = |host: &str, port: u16, by: NeededBy| match found
        .iter_mut()
        .find(|n| n.host == host && n.port == port)
    {
        Some(n) if n.by.contains(&by) => {}
        Some(n) => n.by.push(by),
        None => found.push(NeededHost {
            host: host.to_owned(),
            port,
            by: vec![by],
        }),
    };
    for &h in profile.harnesses.keys() {
        let package = h.package();
        let keyed = package.providers.iter().filter(|p| profile.providers.contains(p));
        for host in package.needs.iter().copied().chain(keyed.map(|p| p.api_host())) {
            add(host, HTTPS_PORT, NeededBy::Harness(h));
        }
    }
    for e in &profile.endpoints {
        if e.url.reach() == Reach::Internet {
            let port = e.url.port().unwrap_or(HTTPS_PORT);
            add(e.url.host(), port, NeededBy::Endpoint(e.name.clone()));
        }
    }
    found
}

/// How the exit answered for one host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOutcome {
    /// It opened the connection.
    Open,
    /// It said no to this host (a proxy's rules, its answer).
    Refused,
    /// It tried and could not get there.
    Unreachable,
    TimedOut,
    /// The name has no address where the exit looks it up.
    NotResolved,
    /// The exit itself does not work.
    ExitDown,
}

impl HostOutcome {
    /// The code the page words.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Refused => "refused",
            Self::Unreachable => "unreachable",
            Self::TimedOut => "timedOut",
            Self::NotResolved => "notResolved",
            Self::ExitDown => "exitDown",
        }
    }
}

/// One host as the exit answered: `why`, the network's code when the exit is
/// down (`anclav_net::Why::code`); `detail`, what happened in the log's
/// English (a proxy's own answer), never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub outcome: HostOutcome,
    pub why: Option<String>,
    pub detail: Option<String>,
}

/// A needed host and its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostReach {
    pub needed: NeededHost,
    pub reached: Reached,
}

/// What asking the exit came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitReach {
    /// Every needed host, asked (none: nothing installed needs one).
    Checked(Vec<HostReach>),
    /// The profile has no exit: nothing leaves, nothing to ask.
    NoExit,
    /// A WireGuard tunnel: it carries packets to any address, with no one
    /// between to refuse a name.
    Tunnel,
    /// Embedded Tor network: routes through Tor when the machine runs.
    Tor,
    /// The machine lives on a server, whose network this computer is not.
    Elsewhere,
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
