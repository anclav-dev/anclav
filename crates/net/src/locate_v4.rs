//! The exit's IPv4 address when a lookup saw only its IPv6 one (ADR 0035). The
//! guest's connections are IPv4, so the address a far end of ours must refuse (the
//! router's or the server's outside) is the IPv4 one: it is asked of Cloudflare's
//! trace by its IPv4 address, which only IPv4 reaches, and handed to the guard.

use crate::controls::LookupOutcome;
use crate::entry::EntryRuntime;
use crate::exit::Exit;
use crate::guard::Guard;
use crate::locate::{self, ECHO, PROVIDER_TIMEOUT};

/// Whether `outcome` holds no IPv4 address of the exit.
fn only_v6(outcome: &LookupOutcome) -> bool {
    outcome
        .as_ref()
        .is_ok_and(|v| !v.located.ip.is_ipv4() && v.observations.iter().all(|o| !o.ip.is_ipv4()))
}

/// Teaches `guard` the exit's IPv4 address when `outcome` found only an IPv6 one
/// and a far end of ours waits for it. A failure leaves the gate closed: the
/// next retry asks again.
pub(crate) async fn learn(exit: &Exit, entry: &EntryRuntime, outcome: &LookupOutcome, guard: &Guard) {
    if !only_v6(outcome) || !guard.awaits() {
        return;
    }
    let started_on = guard.moves_now();
    let Ok(tls) = locate::trusted() else { return };
    if let Ok(found) = locate::through_providers_via(exit, entry, &[ECHO], tls, PROVIDER_TIMEOUT).await
        && found.ip.is_ipv4()
    {
        guard.observe_from(found.ip, started_on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locate::{Located, Verified};

    fn at(ip: &str) -> Located {
        Located {
            ip: ip.parse().unwrap(),
            country: None,
            city: None,
            timezone: None,
            coords: None,
        }
    }

    #[test]
    fn only_a_lookup_without_any_ipv4_address_asks_again() {
        let v6 = Verified {
            located: at("2001:db8::1"),
            observations: vec![at("2001:db8::1")],
            cross_checked: false,
        };
        assert!(only_v6(&Ok(v6.clone())));
        let mixed = Verified {
            observations: vec![at("2001:db8::1"), at("203.0.113.9")],
            ..v6
        };
        assert!(!only_v6(&Ok(mixed)));
        assert!(!only_v6(&Ok(Verified {
            located: at("203.0.113.9"),
            observations: Vec::new(),
            cross_checked: false,
        })));
    }
}
