//! The resolver's socket: UDP port 53 at any address the guest asks.

use std::net::Ipv4Addr;
use std::time::Instant;

use smoltcp::socket::udp;

use crate::block::Blocklist;
use crate::dns;
use crate::fakeip::FakeIps;
use crate::local::LocalRoutes;
use crate::log::{ConnLog, Entry};

/// Every query waiting on `sock` gets its answer, from the address it was sent to,
/// so a query to 8.8.8.8 is answered by "8.8.8.8". A local route's name stands for
/// `gateway`, the address its connections are taken at.
pub fn answer_all(
    sock: &mut udp::Socket<'_>,
    mut fake: Option<&mut FakeIps>,
    blocked: &Blocklist,
    (local, gateway): (&LocalRoutes, Ipv4Addr),
    allow_onion: bool,
    in_use: impl Fn(Ipv4Addr) -> bool,
    log: &ConnLog,
) {
    while let Ok((query, meta)) = sock.recv() {
        let query = query.to_vec();
        let routed = dns::queried_name(&query)
            .filter(|name| local.answers(name))
            .and_then(|_| dns::answer_with(&query, gateway));
        if let Some(reply) = routed {
            let _ = sock.send_slice(&reply, meta);
            continue;
        }
        let Some(answered) = dns::answer_for_exit(
            &query,
            fake.as_deref_mut(),
            blocked,
            Instant::now(),
            allow_onion,
            &in_use,
        ) else {
            continue;
        };
        if let Some((name, why)) = &answered.refused {
            log.record(&Entry::Refuse {
                proto: "dns",
                dest: name,
                why,
            });
        }
        // `meta` names the address the guest asked as our side.
        let _ = sock.send_slice(&answered.reply, meta);
    }
}
