//! Each process's TCP traffic from the machine's connections. A connection
//! belongs to the process that holds its socket, found through the
//! processes' descriptors; several holders: the one that started last (the
//! worker that uses it, not the parent or init that handed it on). A new
//! connection's holder is looked for again over its first readings, since
//! the worker may come only after the accept; after that, only when its
//! holder ended. A holder that took a connection over from one that ended is
//! counted from then on, not for the connection's past. A connection that
//! closed while watched keeps counting for its process, up to its last
//! reading (what passed in its last second is not seen). Connections that
//! closed before the watch began, and those that open and close within one
//! second, are not seen.

use std::collections::{HashMap, HashSet};

use anclav_domain::NetUse;

use crate::ProcRef;
use crate::diag::TcpSocket;

/// A process, as a pid with the moment it started.
type Key = (u32, u64);

/// Readings over which a new connection's holder is looked for again.
const PROVISIONAL_READINGS: u32 = 3;

/// One live connection as it is counted.
#[derive(Debug, Clone, Copy, Default)]
struct Placed {
    /// Its holder; `None`: no process we can look into holds it.
    owner: Option<Key>,
    /// Its counters when its holder took it over (zero for its first one).
    base: NetUse,
    /// Its counters at the last reading.
    last: NetUse,
    /// Readings it has been seen in.
    seen: u32,
}

#[derive(Debug, Default)]
pub struct NetTracker {
    live: HashMap<u64, Placed>,
    /// What the connections that closed while watched had carried, by process.
    closed: HashMap<Key, NetUse>,
}

fn counted(s: &TcpSocket) -> NetUse {
    NetUse {
        sent: s.sent,
        received: s.received,
        packets_out: s.segs_out,
        packets_in: s.segs_in,
    }
}

fn minus(a: NetUse, b: NetUse) -> NetUse {
    NetUse {
        sent: a.sent.saturating_sub(b.sent),
        received: a.received.saturating_sub(b.received),
        packets_out: a.packets_out.saturating_sub(b.packets_out),
        packets_in: a.packets_in.saturating_sub(b.packets_in),
    }
}

impl NetTracker {
    /// Each process's traffic now. `sockets_of` gives the socket inodes a
    /// process holds (`None` when it may not be looked into); it is asked
    /// only while some connection is young or has lost its holder.
    pub fn update(
        &mut self,
        sockets: &[TcpSocket],
        procs: &[ProcRef],
        mut sockets_of: impl FnMut(u32) -> Option<Vec<u64>>,
    ) -> HashMap<Key, NetUse> {
        let alive: HashSet<Key> = procs.iter().map(|p| (p.pid, p.started)).collect();
        let now: HashMap<u64, NetUse> = sockets.iter().map(|s| (s.inode, counted(s))).collect();
        self.close_gone(&now, &alive);
        let mut look: Vec<u64> = Vec::new();
        for (inode, counters) in &now {
            let p = self.live.entry(*inode).or_default();
            p.seen = p.seen.saturating_add(1);
            let lost = p.owner.is_some_and(|key| !alive.contains(&key));
            if lost {
                // Its next holder counts from here on, not the connection's past.
                p.owner = None;
                p.base = p.last;
            }
            if p.seen <= PROVISIONAL_READINGS || lost {
                look.push(*inode);
            }
            p.last = *counters;
        }
        if !look.is_empty() {
            let found = holders(&look, procs, &mut sockets_of);
            for inode in look {
                if let Some(p) = self.live.get_mut(&inode) {
                    p.owner = found.get(&inode).copied().or(p.owner);
                }
            }
        }
        let mut totals = self.closed.clone();
        for p in self.live.values() {
            if let Some(key) = p.owner {
                let total = totals.entry(key).or_default();
                *total = total.plus(minus(p.last, p.base));
            }
        }
        totals
    }

    /// Connections gone since the last reading keep counting for their
    /// process; processes that ended are forgotten.
    fn close_gone(&mut self, now: &HashMap<u64, NetUse>, alive: &HashSet<Key>) {
        let gone: Vec<u64> = self
            .live
            .keys()
            .filter(|i| !now.contains_key(i))
            .copied()
            .collect();
        for inode in gone {
            if let Some(Placed {
                owner: Some(key),
                base,
                last,
                ..
            }) = self.live.remove(&inode)
            {
                let total = self.closed.entry(key).or_default();
                *total = total.plus(minus(last, base));
            }
        }
        self.closed.retain(|key, _| alive.contains(key));
    }
}

/// Who holds each of `inodes`: the process that started last among those
/// holding it. Every process is looked at, not only those of the
/// connection's user: the worker may have changed its user since.
fn holders(
    inodes: &[u64],
    procs: &[ProcRef],
    sockets_of: &mut impl FnMut(u32) -> Option<Vec<u64>>,
) -> HashMap<u64, Key> {
    let wanted: HashSet<u64> = inodes.iter().copied().collect();
    let mut found: HashMap<u64, Key> = HashMap::new();
    for p in procs {
        for inode in sockets_of(p.pid).unwrap_or_default() {
            if !wanted.contains(&inode) {
                continue;
            }
            let newer = found
                .get(&inode)
                .is_none_or(|had| (p.started, p.pid) > (had.1, had.0));
            if newer {
                found.insert(inode, (p.pid, p.started));
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "net_tests.rs"]
mod tests;
