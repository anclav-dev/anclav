//! The rule for one guest connection (ADR 0035), as a far end's guard gives it.

use std::net::{Ipv4Addr, Ipv6Addr};

use crate::exit::lookup::Answers;
use crate::exit::networks::{Network6, check6, host_networks6};
use crate::exit::resolve::{self, Network};
use crate::guard::Far;
use crate::policy::{self, Refusal};
use crate::why::Why;

/// What a far end is asked for when the guest names a host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    /// The name as it is (a far end elsewhere, or the app's own destinations).
    Name,
    /// The name is looked up through the far end and checked; it gets the address.
    CheckedAddress,
    /// The same, but it gets the name (a proxy client on this computer or its
    /// network, whose domain rules decide where it goes).
    CheckedName,
}

/// The rule for one connection.
#[derive(Debug, Clone)]
pub(crate) struct Screen {
    pub(crate) far: Far,
    /// A guest's connection; the app's own destinations pass as they are, but for
    /// what the host's own resolver answers.
    pub(crate) guest: bool,
    /// What the far end is asked for when the guest names a host.
    pub(crate) ask: Ask,
    /// The exit's own address is not known yet: nothing goes out.
    pub(crate) pending: bool,
    pub(crate) observed: Vec<Ipv4Addr>,
    pub(crate) networks: Vec<Network>,
    pub(crate) networks6: Vec<Network6>,
}

impl Screen {
    pub(crate) const fn elsewhere() -> Self {
        Self {
            far: Far::Elsewhere,
            guest: false,
            ask: Ask::Name,
            pending: false,
            observed: Vec::new(),
            networks: Vec::new(),
            networks6: Vec::new(),
        }
    }

    /// A far end of ours on `networks`, for tests.
    #[cfg(test)]
    pub(crate) const fn ours_on(networks: Vec<Network>, names_first: bool) -> Self {
        Self {
            far: Far::Ours,
            guest: true,
            ask: if names_first {
                Ask::CheckedAddress
            } else {
                Ask::Name
            },
            pending: false,
            observed: Vec::new(),
            networks,
            networks6: Vec::new(),
        }
    }

    /// The same rule, for a far end that keeps the guest's names once checked: a
    /// proxy client on this computer or its network (ADR 0035, rule 4). The SSH
    /// server and what is reached through an entry hop get the checked address.
    #[must_use]
    pub(crate) fn keeping_names(self) -> Self {
        let ask = if self.ask == Ask::CheckedAddress {
            Ask::CheckedName
        } else {
            self.ask
        };
        Self { ask, ..self }
    }

    /// The rule for an address this computer's own resolver gave (`Names::Host`):
    /// the host's networks are refused whatever the far end, as for the system exit.
    pub(crate) fn host_resolved(&self) -> Self {
        let elsewhere = self.far == Far::Elsewhere;
        Self {
            far: Far::Ours,
            networks: if elsewhere {
                resolve::host_networks()
            } else {
                self.networks.clone()
            },
            networks6: if elsewhere {
                host_networks6()
            } else {
                self.networks6.clone()
            },
            ..self.clone()
        }
    }

    /// Whether this is a guest's connection (else the app's own destination).
    pub(crate) const fn guest(&self) -> bool {
        self.guest
    }

    /// A name is looked up through the far end and checked before it is asked.
    pub(crate) fn names_first(&self) -> bool {
        self.ask != Ask::Name
    }

    /// Once checked, the far end gets the name itself, not the address.
    pub(crate) fn names_kept(&self) -> bool {
        self.ask == Ask::CheckedName
    }

    /// Why nothing may go out through this far end yet, if so.
    pub(crate) const fn pending(&self) -> Option<Why> {
        if self.pending {
            Some(Why::ExitAddressPending)
        } else {
            None
        }
    }

    /// `None` when the far end may connect to `ip` for the guest.
    pub(crate) fn check(&self, ip: Ipv4Addr) -> Option<Why> {
        let refused = match self.far {
            Far::Elsewhere => policy::check_v4(ip),
            Far::Ours => resolve::check(ip, &self.networks)
                .or_else(|| self.observed.contains(&ip).then_some(Refusal::HostNetwork)),
        };
        self.pending().or_else(|| refused.map(Why::Policy))
    }

    /// The same for an IPv6 address, judged by the IPv4 one it leads to as well.
    pub(crate) fn check_v6(&self, ip: Ipv6Addr) -> Option<Why> {
        let refused = match self.far {
            Far::Elsewhere => policy::check_v6(ip),
            Far::Ours => check6(ip, &self.networks, &self.networks6).or_else(|| {
                policy::embedded_v4(ip)
                    .iter()
                    .any(|v4| self.observed.contains(v4))
                    .then_some(Refusal::HostNetwork)
            }),
        };
        self.pending().or_else(|| refused.map(Why::Policy))
    }

    /// Why any of `found` may not be reached, if one may not.
    pub(crate) fn refused(&self, found: &Answers) -> Option<Why> {
        found
            .v4
            .iter()
            .find_map(|ip| self.check(*ip))
            .or_else(|| found.v6.iter().find_map(|ip| self.check_v6(*ip)))
    }
}
