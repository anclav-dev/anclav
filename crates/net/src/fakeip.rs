//! The resolver's addresses: one from 198.18.0.0/15 per name, both ways.
//!
//! Addresses are handed out round-robin over the whole /15, so an address comes back
//! into use only after all the others have been handed out — long after anything
//! cached it. The table keeps a bounded number of names: when it is full, the name
//! used longest ago is forgotten (its address then leads nowhere: a connection to it
//! is reset), but never one the guest may still have cached (answered within the
//! TTL) or one with a connection open. Only when no name can be forgotten does a
//! query fail (SERVFAIL), rather than send traffic to the wrong name.

use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

/// First address of the pool; the pool is 198.18.0.0/15.
const POOL_BASE: u32 = u32::from_be_bytes([198, 18, 0, 0]);
const POOL_SIZE: u32 = 1 << 17;
/// Seconds a guest may cache an answer.
pub const TTL_S: u32 = 60;
const TTL: Duration = Duration::from_secs(TTL_S as u64);
/// Names kept at once: a few MB at most, far more than a machine looks up in a TTL.
const CAPACITY: usize = 16 * 1024;
/// Candidates looked at for a name to forget before the query fails.
const FORGET_SCAN: usize = 1024;

#[derive(Debug)]
struct Slot {
    name: String,
    used: u64,
    answered: Instant,
}

#[derive(Debug)]
pub struct FakeIps {
    by_name: HashMap<String, u32>,
    slots: HashMap<u32, Slot>,
    /// Use counter → slot index: the front is the least recently used.
    by_use: BTreeMap<u64, u32>,
    uses: u64,
    /// Where the next address is looked for; it goes round the whole pool.
    cursor: u32,
    capacity: usize,
    /// Indexes 1 ..= `last`: 198.18.0.0 and the last address look like network and
    /// broadcast addresses and are never handed out.
    last: u32,
}

impl Default for FakeIps {
    fn default() -> Self {
        Self::with_limits(CAPACITY, POOL_SIZE)
    }
}

impl FakeIps {
    fn with_limits(capacity: usize, pool: u32) -> Self {
        Self {
            by_name: HashMap::new(),
            slots: HashMap::new(),
            by_use: BTreeMap::new(),
            uses: 0,
            cursor: 1,
            last: pool.min(POOL_SIZE) - 2,
            capacity: capacity.min(usize::try_from(pool.min(POOL_SIZE) - 3).unwrap_or(usize::MAX)),
        }
    }

    #[cfg(test)]
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_limits(capacity, POOL_SIZE)
    }

    pub fn contains(ip: Ipv4Addr) -> bool {
        u32::from(ip).wrapping_sub(POOL_BASE) < POOL_SIZE
    }

    fn ip(index: u32) -> Ipv4Addr {
        Ipv4Addr::from(POOL_BASE + index)
    }

    fn touch(&mut self, index: u32, answered: Option<Instant>) {
        let Some(slot) = self.slots.get_mut(&index) else {
            return;
        };
        self.by_use.remove(&slot.used);
        self.uses += 1;
        slot.used = self.uses;
        if let Some(at) = answered {
            slot.answered = at;
        }
        self.by_use.insert(self.uses, index);
    }

    /// The address for `name`. `None` when the table is full and no name can be
    /// forgotten safely; `in_use` says which addresses have connections.
    pub fn address(
        &mut self,
        name: &str,
        now: Instant,
        in_use: impl Fn(Ipv4Addr) -> bool,
    ) -> Option<Ipv4Addr> {
        if let Some(&i) = self.by_name.get(name) {
            self.touch(i, Some(now));
            return Some(Self::ip(i));
        }
        if self.slots.len() >= self.capacity {
            self.forget_one(now, &in_use)?;
        }
        let index = self.next_free();
        self.uses += 1;
        self.slots.insert(
            index,
            Slot {
                name: name.to_owned(),
                used: self.uses,
                answered: now,
            },
        );
        self.by_use.insert(self.uses, index);
        self.by_name.insert(name.to_owned(), index);
        Some(Self::ip(index))
    }

    /// The next address no name holds, from the cursor on; one exists, since the
    /// table holds fewer names than the pool has addresses.
    fn next_free(&mut self) -> u32 {
        loop {
            let i = self.cursor;
            self.cursor = if i >= self.last { 1 } else { i + 1 };
            if !self.slots.contains_key(&i) {
                return i;
            }
        }
    }

    fn forget_one(&mut self, now: Instant, in_use: &impl Fn(Ipv4Addr) -> bool) -> Option<()> {
        let (used, index) = self
            .by_use
            .iter()
            .take(FORGET_SCAN)
            .map(|(&u, &i)| (u, i))
            .find(|(_, i)| {
                let slot = &self.slots[i];
                now.duration_since(slot.answered) >= TTL && !in_use(Self::ip(*i))
            })?;
        self.by_use.remove(&used);
        if let Some(slot) = self.slots.remove(&index) {
            self.by_name.remove(&slot.name);
        }
        Some(())
    }

    /// The name behind `ip`; a connection to it counts as a use.
    pub fn name(&mut self, ip: Ipv4Addr) -> Option<String> {
        let i = u32::from(ip).wrapping_sub(POOL_BASE);
        let name = self.slots.get(&i)?.name.clone();
        self.touch(i, None);
        Some(name)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE_IN_USE: fn(Ipv4Addr) -> bool = |_| false;

    #[test]
    fn a_name_keeps_its_address() {
        let mut f = FakeIps::default();
        let now = Instant::now();
        let a = f.address("example.com", now, NONE_IN_USE).unwrap();
        assert_eq!(a, Ipv4Addr::new(198, 18, 0, 1));
        assert_eq!(f.address("example.com", now, NONE_IN_USE), Some(a));
        assert_ne!(f.address("github.com", now, NONE_IN_USE), Some(a));
        assert_eq!(f.name(a).as_deref(), Some("example.com"));
        assert!(FakeIps::contains(Ipv4Addr::new(198, 19, 255, 255)));
        assert!(!FakeIps::contains(Ipv4Addr::new(198, 20, 0, 0)));
    }

    #[test]
    fn a_forgotten_name_leaves_its_address_unknown_and_unused() {
        let mut f = FakeIps::with_capacity(2);
        let t0 = Instant::now();
        let a = f.address("a.example", t0, NONE_IN_USE).unwrap();
        let b = f.address("b.example", t0, NONE_IN_USE).unwrap();
        // Within the TTL the guest may still have both cached: nothing to forget.
        assert_eq!(f.address("c.example", t0 + TTL / 2, NONE_IN_USE), None);
        // `a` is looked up again, so `b` is the one used longest ago.
        f.address("a.example", t0 + TTL, NONE_IN_USE).unwrap();
        let c = f.address("c.example", t0 + TTL * 2, NONE_IN_USE).unwrap();
        assert!(c != a && c != b, "a new address, not the forgotten one");
        assert_eq!(f.name(b), None, "b's address now leads nowhere");
        assert_eq!(f.name(a).as_deref(), Some("a.example"));
        assert_eq!(f.len(), 2);
    }

    #[test]
    fn a_name_with_a_live_connection_is_never_forgotten() {
        let mut f = FakeIps::with_capacity(1);
        let t0 = Instant::now();
        let a = f.address("a.example", t0, NONE_IN_USE).unwrap();
        let busy = move |ip: Ipv4Addr| ip == a;
        assert_eq!(f.address("b.example", t0 + TTL * 2, busy), None);
        assert!(f.address("b.example", t0 + TTL * 2, NONE_IN_USE).is_some());
    }

    #[test]
    fn addresses_come_back_only_after_a_full_round() {
        // A pool of six addresses: indexes 1 to 4 are handed out.
        let mut f = FakeIps::with_limits(2, 6);
        let mut t = Instant::now();
        let mut seen = Vec::new();
        for i in 0..6 {
            t += TTL * 2;
            seen.push(f.address(&format!("n{i}.example"), t, NONE_IN_USE).unwrap());
        }
        let first: Vec<u8> = seen.iter().map(|ip| ip.octets()[3]).collect();
        assert_eq!(first, [1, 2, 3, 4, 1, 2]);
    }
}
