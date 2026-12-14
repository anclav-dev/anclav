//! What went through the tunnel, for the connection log: flows by protocol, guest
//! port and remote address and port, with bytes each way. Never payloads.
//!
//! Bounded and without full scans: flows wait in one queue per protocol, checked
//! from the front; queries to the guest's resolver are only counted; new flows to
//! one destination are logged up to a limit per window, the rest counted.

use std::collections::{HashMap, VecDeque};
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use super::nat::{Headers, ICMP, TCP, UDP};
use crate::log::{ConnLog, Entry};

/// A flow without packets for this long is logged as closed.
const TCP_IDLE: Duration = Duration::from_secs(2 * 60 * 60 + 4 * 60);
const UDP_IDLE: Duration = Duration::from_secs(60);
const ICMP_IDLE: Duration = Duration::from_secs(10);
/// Flows tracked at once; the oldest is logged and forgotten beyond this.
const MAX_FLOWS: usize = 4096;
/// New flows to one destination logged per window; the rest are counted.
const NEW_PER_WINDOW: u32 = 20;
/// New flows logged one by one per window, all destinations together; beyond it (or
/// beyond this many destinations) they are only counted.
const ALL_PER_WINDOW: u32 = 200;
const DESTINATIONS_PER_WINDOW: usize = 1024;
const WINDOW: Duration = Duration::from_secs(10);
const TCP_FIN: u8 = 0x01;
const TCP_RST: u8 = 0x04;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    proto: u8,
    guest_port: u16,
    remote: Ipv4Addr,
    remote_port: u16,
}

#[derive(Debug)]
struct Flow {
    id: u64,
    /// Zero when its `connect` line was not written (over the limit).
    logged: bool,
    sent: u64,
    received: u64,
    last: Instant,
    /// FINs seen, one bit per direction ([`FIN_OUT`], [`FIN_IN`]).
    fins: u8,
    reset: bool,
}

const FIN_OUT: u8 = 1;
const FIN_IN: u8 = 2;
const BOTH_FINS: u8 = FIN_OUT | FIN_IN;

/// How many new flows a destination opened in the current window.
#[derive(Debug, Default)]
struct Budget {
    logged: u32,
    suppressed: u64,
}

#[derive(Debug)]
pub struct Flows {
    map: HashMap<Key, Flow>,
    /// Per protocol class, flows with the time they were queued.
    queues: [VecDeque<(Key, Instant)>; 3],
    finished: Vec<Key>,
    budgets: HashMap<String, Budget>,
    /// New flows logged in this window, all destinations together.
    logged_in_window: u32,
    /// New flows not logged because of the window's overall limit.
    over_all: u64,
    window: Instant,
    dns_queries: u64,
    next_id: u64,
}

fn proto_name(p: u8) -> &'static str {
    match p {
        TCP => "tcp",
        UDP => "udp",
        ICMP => "icmp",
        _ => "ip",
    }
}

fn class(proto: u8) -> (usize, Duration) {
    match proto {
        TCP => (0, TCP_IDLE),
        UDP => (1, UDP_IDLE),
        _ => (2, ICMP_IDLE),
    }
}

impl Flows {
    pub fn new(now: Instant) -> Self {
        Self {
            map: HashMap::new(),
            queues: Default::default(),
            finished: Vec::new(),
            budgets: HashMap::new(),
            logged_in_window: 0,
            over_all: 0,
            window: now,
            dns_queries: 0,
            next_id: 0,
        }
    }

    /// A query to the guest's resolver: counted, not logged one by one.
    pub fn dns_query(&mut self) {
        self.dns_queries += 1;
    }

    /// A packet from the guest, as the guest addressed it.
    pub fn outbound(&mut self, h: &Headers, now: Instant, log: &ConnLog, exit: &str) {
        let Some((sport, dport)) = h.ports else { return };
        let key = Key {
            proto: h.proto,
            guest_port: sport,
            remote: h.dst,
            remote_port: dport,
        };
        if !self.map.contains_key(&key) {
            self.open(key, now, log, exit);
        }
        if let Some(f) = self.map.get_mut(&key) {
            f.sent += h.total_len as u64;
            f.last = now;
            if h.proto == TCP {
                if h.tcp_flags & TCP_FIN != 0 {
                    f.fins |= FIN_OUT;
                }
                f.reset |= h.tcp_flags & TCP_RST != 0;
            }
            if f.reset || f.fins == BOTH_FINS {
                self.finished.push(key);
            }
        }
    }

    fn open(&mut self, key: Key, now: Instant, log: &ConnLog, exit: &str) {
        if self.map.len() >= MAX_FLOWS {
            self.evict_oldest(log);
        }
        self.next_id += 1;
        let dest = format!("{}:{}", key.remote, key.remote_port);
        let room = self.logged_in_window < ALL_PER_WINDOW
            && (self.budgets.len() < DESTINATIONS_PER_WINDOW || self.budgets.contains_key(&dest));
        let logged = if room {
            let budget = self.budgets.entry(dest.clone()).or_default();
            let logged = budget.logged < NEW_PER_WINDOW;
            if logged {
                budget.logged += 1;
            } else {
                budget.suppressed += 1;
            }
            logged
        } else {
            self.over_all += 1;
            false
        };
        if logged {
            self.logged_in_window += 1;
            log.record(&Entry::Connect {
                id: self.next_id,
                proto: proto_name(key.proto),
                dest: &dest,
                exit,
            });
        }
        let flow = Flow {
            id: self.next_id,
            logged,
            sent: 0,
            received: 0,
            last: now,
            fins: 0,
            reset: false,
        };
        self.map.insert(key, flow);
        self.queues[class(key.proto).0].push_back((key, now));
    }

    /// A packet for the guest, as the guest receives it.
    pub fn inbound(&mut self, h: &Headers, now: Instant) {
        let Some((sport, dport)) = h.ports else { return };
        let key = Key {
            proto: h.proto,
            guest_port: dport,
            remote: h.src,
            remote_port: sport,
        };
        if let Some(f) = self.map.get_mut(&key) {
            f.received += h.total_len as u64;
            f.last = now;
            if h.proto == TCP {
                if h.tcp_flags & TCP_FIN != 0 {
                    f.fins |= FIN_IN;
                }
                f.reset |= h.tcp_flags & TCP_RST != 0;
            }
            if f.reset || f.fins == BOTH_FINS {
                self.finished.push(key);
            }
        }
    }

    /// Logs and forgets flows that ended or went quiet, and writes the counts.
    pub fn sweep(&mut self, now: Instant, log: &ConnLog) {
        for key in std::mem::take(&mut self.finished) {
            if let Some(f) = self.map.remove(&key) {
                Self::close(&f, log);
            }
        }
        for (i, queue) in self.queues.iter_mut().enumerate() {
            let idle = [TCP_IDLE, UDP_IDLE, ICMP_IDLE][i];
            while let Some(&(key, queued)) = queue.front() {
                if now.duration_since(queued) < idle {
                    break;
                }
                queue.pop_front();
                match self.map.get(&key) {
                    // Used since it was queued: back in line from its last packet.
                    Some(f) if now.duration_since(f.last) < idle => queue.push_back((key, f.last)),
                    Some(_) => {
                        if let Some(f) = self.map.remove(&key) {
                            Self::close(&f, log);
                        }
                    }
                    None => {}
                }
            }
        }
        if now.duration_since(self.window) >= WINDOW {
            self.window = now;
            for (dest, b) in self.budgets.drain() {
                if b.suppressed > 0 {
                    log.record(&Entry::Tally {
                        what: &format!("connections to {dest} not logged one by one"),
                        count: b.suppressed,
                    });
                }
            }
            self.logged_in_window = 0;
            if self.over_all > 0 {
                log.record(&Entry::Tally {
                    what: "connections not logged one by one (too many at once)",
                    count: std::mem::take(&mut self.over_all),
                });
            }
            if self.dns_queries > 0 {
                log.record(&Entry::Tally {
                    what: "DNS queries through the tunnel",
                    count: std::mem::take(&mut self.dns_queries),
                });
            }
        }
    }

    fn evict_oldest(&mut self, log: &ConnLog) {
        for queue in &mut self.queues {
            while let Some((key, _)) = queue.pop_front() {
                if let Some(f) = self.map.remove(&key) {
                    Self::close(&f, log);
                    return;
                }
            }
        }
    }

    fn close(f: &Flow, log: &ConnLog) {
        if f.logged {
            log.record(&Entry::Close {
                id: f.id,
                sent: f.sent,
                received: f.received,
                reset: f.reset,
            });
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.map.len()
    }
}

#[cfg(test)]
#[path = "flows_tests.rs"]
mod tests;
