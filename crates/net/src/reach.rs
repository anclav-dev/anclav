//! Whether an exit lets connections through to given hosts: the hosts a
//! profile's agents need (ADR 0022). Each is asked the way a guest connection
//! is, through [`Exit::connect`] with the same names, credentials and rules,
//! and closed as soon as the exit opened it: nothing is sent to the host
//! itself. A proxy is asked for `CONNECT host:443` or a SOCKS5 CONNECT by
//! name, and its answer is all that is read.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::Why;
use crate::entry::{Entry, EntryRuntime};
use crate::exit::{Exit, ExitError, ProxyAnswer, Target};

/// How long one host may take, the exit's own connection included.
pub const REACH_TIMEOUT: Duration = Duration::from_secs(5);
/// How long one host may take over a Tor circuit.
const TOR_REACH_TIMEOUT: Duration = Duration::from_secs(20);
/// Hosts asked at the same time: a proxy that limits connections per client
/// is not flooded, and a dozen hosts still take a few seconds.
const AT_ONCE: usize = 4;

/// How one host came out. The strings are the log's English, never a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reached {
    /// The exit opened the connection.
    Open,
    /// The exit said no to this host: a proxy's answer, or a rule of ours.
    Refused(String),
    /// The exit tried and could not get there.
    Unreachable(String),
    TimedOut,
    /// The name has no address where the exit looks it up.
    NotResolved(String),
    /// The exit itself does not work: every host fails alike.
    ExitDown(Why, String),
}

/// Asks `exit` for each of `targets`, a few at a time; the outcomes in the
/// same order. A proxy that cannot be reached is found once, not per host.
pub async fn reach(exit: &Exit, targets: &[Target]) -> Vec<Reached> {
    reach_via(&Entry::Direct, exit, targets).await
}

/// As [`reach`], routing through `entry -> exit` when `entry` is not `Direct`.
pub async fn reach_via(entry: &Entry, exit: &Exit, targets: &[Target]) -> Vec<Reached> {
    let entry = Arc::new(EntryRuntime::new(entry));
    let is_tor = matches!(exit, Exit::Tor(_));
    let probe_limit = if is_tor {
        crate::tor::TOR_BOOTSTRAP_TIMEOUT
    } else {
        REACH_TIMEOUT
    };
    let host_limit = if is_tor { TOR_REACH_TIMEOUT } else { REACH_TIMEOUT };
    let probed = tokio::time::timeout(probe_limit, exit.probe_via(&entry))
        .await
        .unwrap_or_else(|_| {
            Some(Err(ExitError::down(if is_tor {
                Why::TorBootstrapTimedOut
            } else {
                Why::ProxyTimedOut
            })))
        });
    if let Some(Err(e)) = probed {
        let down = Reached::ExitDown(e.why(), e.to_string());
        return vec![down; targets.len()];
    }
    let exit = Arc::new(exit.clone());
    let gate = Arc::new(Semaphore::new(AT_ONCE));
    let mut asks = JoinSet::new();
    for (i, target) in targets.iter().cloned().enumerate() {
        let (exit, entry, gate) = (Arc::clone(&exit), Arc::clone(&entry), Arc::clone(&gate));
        asks.spawn(async move {
            let _turn = gate.acquire_owned().await;
            (i, one(&exit, &entry, &target, host_limit).await)
        });
    }
    let mut found = vec![Reached::TimedOut; targets.len()];
    while let Some(done) = asks.join_next().await {
        if let Ok((i, reached)) = done {
            found[i] = reached;
        }
    }
    found
}

async fn one(exit: &Exit, entry: &EntryRuntime, target: &Target, timeout: Duration) -> Reached {
    match tokio::time::timeout(timeout, exit.connect_via(entry, target)).await {
        // Dropped here: the connection ends before a byte of ours reaches the host.
        Ok(Ok(_upstream)) => Reached::Open,
        Ok(Err(e)) => classify(e),
        Err(_) => Reached::TimedOut,
    }
}

/// SOCKS5 has no code for a name the proxy cannot resolve; most proxies
/// answer it as «host unreachable» (4), which is told as unreachable.
fn classify(e: ExitError) -> Reached {
    match e {
        ExitError::Down { .. } | ExitError::EntryDown { .. } | ExitError::Proxy(_) => {
            Reached::ExitDown(e.why(), e.to_string())
        }
        ExitError::Answered(answer) => match answer {
            ProxyAnswer::Socks5(SOCKS_NETWORK_UNREACHABLE | SOCKS_HOST_UNREACHABLE)
            | ProxyAnswer::Http(HTTP_BAD_GATEWAY | HTTP_UNAVAILABLE) => {
                Reached::Unreachable(answer.to_string())
            }
            ProxyAnswer::Socks5(SOCKS_TTL_EXPIRED) | ProxyAnswer::Http(HTTP_GATEWAY_TIMEOUT) => {
                Reached::TimedOut
            }
            _ => Reached::Refused(answer.to_string()),
        },
        ExitError::Resolve(e) => Reached::NotResolved(e.to_string()),
        ExitError::Refused(Why::NoAddress | Why::ResolveFailed) => Reached::NotResolved(e.to_string()),
        ExitError::Refused(why) => Reached::Refused(why.to_string()),
        ExitError::Connect(e) if e.kind() == std::io::ErrorKind::TimedOut => Reached::TimedOut,
        ExitError::Connect(e) => Reached::Unreachable(e.to_string()),
    }
}

const SOCKS_NETWORK_UNREACHABLE: u8 = 3;
const SOCKS_HOST_UNREACHABLE: u8 = 4;
const SOCKS_TTL_EXPIRED: u8 = 6;
const HTTP_BAD_GATEWAY: u16 = 502;
const HTTP_UNAVAILABLE: u16 = 503;
const HTTP_GATEWAY_TIMEOUT: u16 = 504;

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
