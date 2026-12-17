//! Where a guest connection may end up (ADR 0035): one rule, applied by every
//! stream exit before it asks anyone to connect.
//!
//! What the guest may never reach is fixed (`policy::check_v4`, `check_v6`) and
//! holds for every exit. When the far end that turns a destination into a
//! connection is *ours* (this computer, a proxy on it or on its network, the
//! person's own SSH server), more is refused: the host's interface networks, and
//! the exit's own public address (the SSH server's, known up front; the one a
//! location lookup sees, for the system network the router's outside, which
//! answers the inside with its own services). Until that address is known (again,
//! after the host's networks changed), nothing goes out through a far end of
//! ours. A guest's name for such a far end is first looked up through that same
//! far end (`exit::lookup`) and every answer checked; a proxy client on this
//! computer or its network then gets the name (its domain rules still apply), any
//! other far end of ours the checked address. A far end elsewhere (a remote proxy,
//! Tor) gets names as they are: whatever it makes of them is on its own network,
//! not the person's.

use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::exit::lookup::{self, Answers, Resolvers};
use crate::exit::networks::{self, host_networks6};
use crate::exit::resolve;
use crate::exit::{ExitError, Proxy, Target, Upstream};
use crate::guard_screen::Ask;
pub(crate) use crate::guard_screen::Screen;

/// How long a name looked up through the far end, or where a proxy's name points,
/// is reused, so new connections cost no extra round trip.
const FRESH: Duration = Duration::from_secs(60);
/// The most names kept; when full, the stale ones go, then all.
const NAMES_KEPT: usize = 512;
/// The exit's own addresses kept: the network can change under a running machine.
const OBSERVED_KEPT: usize = 4;
/// How long a guest's connection through a far end of ours waits for the exit's
/// address (looked up as the machine starts and after the host moved) before it is refused.
const HOLD: Duration = Duration::from_secs(15);

/// A connection to `target` through the far end, for a lookup through it.
pub(crate) type Opened<'a> = Pin<Box<dyn Future<Output = Result<Upstream, ExitError>> + Send + 'a>>;
pub(crate) type Open<'a> = &'a (dyn Fn(Target) -> Opened<'a> + Send + Sync);

/// `connecting` as an [`Opened`].
pub(crate) fn opened<'a>(
    connecting: impl Future<Output = Result<Upstream, ExitError>> + Send + 'a,
) -> Opened<'a> {
    Box::pin(connecting)
}

/// Who turns a destination into a connection at the far end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Far {
    /// Someone else's network (a remote proxy, Tor).
    Elsewhere,
    /// This computer, its network, or the person's own server.
    Ours,
}

impl Far {
    /// The far end of a proxy at `peer`: ours when the address is this computer's,
    /// on one of its networks (IPv4 or IPv6) or in a range no exit may reach.
    pub(crate) fn of_peer(peer: IpAddr) -> Self {
        if resolve::is_local(peer, &resolve::host_networks()) {
            Self::Ours
        } else {
            Self::Elsewhere
        }
    }
}

/// What one machine's network has learnt for the rule: the exit's own public
/// addresses, the names looked up through the far end, where proxies' names
/// point. Cloned handles share it. `Guard::default()` is for the app's own
/// destinations (an address lookup, a reachability check), which are not the
/// guest's: names go as they are and nothing waits for a lookup.
#[derive(Debug, Clone)]
pub struct Guard {
    kept: Arc<Mutex<Kept>>,
    resolvers: Arc<Resolvers>,
    /// The guest's connections: names for a far end of ours are looked up first.
    guest: bool,
    /// How many times the host's networks changed (`networks::generation`).
    moves: fn() -> u64,
    /// Wakes the connections waiting for the exit's address when a lookup finds it.
    found: Arc<tokio::sync::Notify>,
}

impl Default for Guard {
    fn default() -> Self {
        Self {
            kept: Arc::default(),
            resolvers: Arc::default(),
            guest: false,
            moves: networks::generation,
            found: Arc::default(),
        }
    }
}

#[derive(Debug, Default)]
struct Kept {
    observed: Vec<Ipv4Addr>,
    /// The exit's address is to be found (again) before anything goes out through
    /// a far end of ours.
    awaiting: bool,
    /// Location lookups run for this machine; without them (a provisioning boot)
    /// a far end of ours never opens.
    locates: bool,
    /// A far end of ours was asked for: lookups that keep failing are worth
    /// retrying only then (a remote proxy's machine never waits on them).
    ours_used: bool,
    /// The host's networks' generation the exit's address was last found on.
    moves: u64,
    names: HashMap<String, (Answers, Instant)>,
    fars: HashMap<String, (Far, Instant)>,
}

impl Guard {
    /// The guard of a machine's network, for its guest's connections. `awaits`:
    /// a location lookup will run, and far ends of ours wait for its answer.
    pub(crate) fn guest(awaits: bool) -> Self {
        let guard = Self {
            guest: true,
            ..Self::default()
        };
        let moves = (guard.moves)();
        let mut kept = guard.kept();
        kept.awaiting = awaits;
        kept.locates = awaits;
        kept.moves = moves;
        drop(kept);
        guard
    }

    /// The guard of a machine with `exit` behind `entry`: a stream exit whose
    /// address a lookup will find (`located`) waits for it before its far ends of
    /// ours carry anything. A machine that runs no lookup (a provisioning boot,
    /// which has no exit at all) does not wait. The SSH servers' addresses (the
    /// exit's, an SSH-server entry's) are refused up front.
    pub(crate) fn for_machine(exit: &crate::Exit, entry: &crate::Entry, located: bool) -> Self {
        use crate::Exit;
        let streams = matches!(
            exit,
            Exit::System | Exit::Http(_) | Exit::Socks5(_) | Exit::Ssh(_)
        );
        let guard = Self::guest(streams && located);
        {
            let mut kept = guard.kept();
            // Known up front to have a far end of ours; a proxy's is found when used.
            kept.ours_used = match exit {
                Exit::Ssh(_) => true,
                Exit::System => matches!(entry, crate::Entry::Direct | crate::Entry::UnixSocks5 { .. }),
                _ => false,
            };
        }
        if let Exit::Ssh(ssh) = exit {
            guard.seed(ssh.server());
        }
        guard.seed(entry.server());
        guard
    }

    /// The same with the host's networks' changes counted by `moves`, for tests.
    #[cfg(test)]
    pub(crate) fn guest_moving(awaits: bool, moves: fn() -> u64) -> Self {
        let guard = Self {
            moves,
            ..Self::guest(awaits)
        };
        guard.kept().moves = moves();
        guard
    }

    #[cfg(test)]
    pub(crate) fn guest_with(resolvers: Resolvers) -> Self {
        Self {
            resolvers: Arc::new(resolvers),
            ..Self::guest(false)
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps an IPv4 address of the exit; whether it was one (an IPv6 address
    /// refuses nothing the guest can ask for: its connections are IPv4).
    fn keep(kept: &mut Kept, ip: IpAddr) -> bool {
        let IpAddr::V4(v4) = ip else { return false };
        if !kept.observed.contains(&v4) {
            if kept.observed.len() == OBSERVED_KEPT {
                kept.observed.remove(0);
            }
            kept.observed.push(v4);
        }
        true
    }

    /// The host moved to other networks since the exit's address was found: it is
    /// to be found again before a far end of ours carries anything.
    fn rearm_if_moved(&self, kept: &mut Kept) {
        let now = (self.moves)();
        if now != kept.moves {
            kept.moves = now;
            if kept.locates {
                kept.awaiting = true;
            }
        }
    }

    /// A location lookup is still to find the exit's address, and a far end of
    /// ours waits for it: the network retries until one does.
    pub(crate) fn awaits(&self) -> bool {
        let mut kept = self.kept();
        self.rearm_if_moved(&mut kept);
        kept.awaiting && kept.locates && kept.ours_used
    }

    /// Addresses of the exit known up front (the SSH servers'), refused from the start.
    pub(crate) fn seed(&self, addrs: &[IpAddr]) {
        let mut kept = self.kept();
        for ip in addrs {
            Self::keep(&mut kept, *ip);
        }
    }

    /// The exit's public address, as a location lookup through it saw it. Only an
    /// IPv4 address opens the gate: an IPv6 one leaves the outside IPv4 address
    /// (the one the guest's connections can be sent to) unknown. For tests: the
    /// network's lookups note the generation they started on (`observe_from`).
    #[cfg(test)]
    pub(crate) fn observe(&self, ip: IpAddr) {
        self.observe_from(ip, self.moves_now());
    }

    /// The host's networks' generation now: a lookup notes it as it starts.
    pub(crate) fn moves_now(&self) -> u64 {
        (self.moves)()
    }

    /// The same for a lookup that started on networks' generation `started_on`.
    /// An answer from before a move is kept (it only refuses more) but opens
    /// nothing: it is the old network's address.
    pub(crate) fn observe_from(&self, ip: IpAddr, started_on: u64) {
        let mut kept = self.kept();
        self.rearm_if_moved(&mut kept);
        if Self::keep(&mut kept, ip) && started_on == kept.moves {
            kept.awaiting = false;
            self.found.notify_waiters();
        }
    }

    /// [`Guard::screen`] once the exit's address is known: a connection through a
    /// far end of ours waits for the lookup under way (at most [`HOLD`]) instead of
    /// being refused just because the machine has only now started or moved.
    pub(crate) async fn screen_known(&self, far: Far) -> Screen {
        // On the heap: every connection's future carries this wait, few use it.
        Box::pin(async move {
            let until = tokio::time::Instant::now() + HOLD;
            loop {
                let mut found = std::pin::pin!(self.found.notified());
                found.as_mut().enable();
                let screen = self.screen(far);
                if screen.pending().is_none() {
                    return screen;
                }
                if tokio::time::timeout_at(until, found).await.is_err() {
                    return self.screen(far);
                }
            }
        })
        .await
    }

    /// The rule for one connection whose far end is `far`.
    pub(crate) fn screen(&self, far: Far) -> Screen {
        match far {
            Far::Elsewhere => Screen {
                guest: self.guest,
                ..Screen::elsewhere()
            },
            Far::Ours => {
                let mut kept = self.kept();
                self.rearm_if_moved(&mut kept);
                kept.ours_used = true;
                Screen {
                    far,
                    guest: self.guest,
                    ask: if self.guest {
                        Ask::CheckedAddress
                    } else {
                        Ask::Name
                    },
                    pending: self.guest && kept.awaiting,
                    observed: kept.observed.clone(),
                    networks: resolve::host_networks(),
                    networks6: host_networks6(),
                }
            }
        }
    }

    /// Where `proxy`'s far end is: ours when the connection ended at `peer` of
    /// ours, or when any address its name points to is ours (the host's resolver,
    /// which connecting uses anyway; an unknown answer counts as ours).
    pub(crate) async fn far_of(&self, proxy: &Proxy, peer: Option<IpAddr>) -> Far {
        if let Some(far) = proxy.known_far() {
            return far;
        }
        if peer.is_some_and(|p| Far::of_peer(p) == Far::Ours) {
            return Far::Ours;
        }
        if let Ok(ip) = proxy.host().parse::<IpAddr>() {
            return Far::of_peer(ip);
        }
        let key = format!("{}:{}", proxy.host(), proxy.port());
        let now = Instant::now();
        if let Some((far, at)) = self.kept().fars.get(&key)
            && now.duration_since(*at) < FRESH
        {
            return *far;
        }
        let far = match tokio::net::lookup_host((proxy.host(), proxy.port())).await {
            Ok(mut addrs) => {
                if addrs.any(|a| Far::of_peer(a.ip()) == Far::Ours) {
                    Far::Ours
                } else {
                    Far::Elsewhere
                }
            }
            Err(_) => Far::Ours,
        };
        let mut kept = self.kept();
        if kept.fars.len() >= NAMES_KEPT {
            kept.fars.clear();
        }
        kept.fars.insert(key, (far, now));
        far
    }

    /// Where an exit proxy given by name behind an entry hop is: its name is
    /// resolved by the entry's far end, so it is looked up through the entry
    /// (`open`) and ours when any answer is private, local, on this computer's
    /// networks or the entry server's own (`entry_server`); a failed lookup counts
    /// as ours. An address, or the app's own destinations, keep `Elsewhere`.
    pub(crate) async fn far_named(&self, proxy: &Proxy, open: Open<'_>, entry_server: &[IpAddr]) -> Far {
        if !self.guest || proxy.host().parse::<IpAddr>().is_ok() {
            return Far::Elsewhere;
        }
        let Ok(found) = self.lookup(proxy.host().to_owned(), open, true).await else {
            return Far::Ours;
        };
        let networks = resolve::host_networks();
        let ours = |ip: IpAddr| {
            crate::policy::check_ip(ip).is_some()
                || resolve::is_local(ip, &networks)
                || entry_server.contains(&ip)
        };
        let any = found.v4.iter().map(|ip| IpAddr::V4(*ip));
        if any.chain(found.v6.iter().map(|ip| IpAddr::V6(*ip))).any(ours) {
            Far::Ours
        } else {
            Far::Elsewhere
        }
    }

    /// `name`'s addresses (IPv6 too with `v6`), looked up through the far end
    /// (`open`) unless looked up lately. The answer is the resolver's, unchecked:
    /// the caller checks it.
    pub(crate) async fn lookup(&self, name: String, open: Open<'_>, v6: bool) -> Result<Answers, ExitError> {
        let now = Instant::now();
        if let Some((found, at)) = self.kept().names.get(&name)
            && now.duration_since(*at) < FRESH
            && (found.with_v6 || !v6)
        {
            return Ok(found.clone());
        }
        // Boxed: a lookup over TLS is large, and rare next to the connections it serves.
        let found = Box::pin(lookup::through(&name, &self.resolvers, open, v6)).await?;
        let mut kept = self.kept();
        if kept.names.len() >= NAMES_KEPT {
            kept.names.retain(|_, (_, at)| now.duration_since(*at) < FRESH);
            if kept.names.len() >= NAMES_KEPT {
                kept.names.clear();
            }
        }
        kept.names.insert(name, (found.clone(), now));
        Ok(found)
    }
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
