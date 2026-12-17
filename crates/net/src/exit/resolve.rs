//! What to ask a far end for (ADR 0035), and names resolved on the host (the
//! system exit, `Names::Host`): IPv4 only, and never to the host, its networks or
//! private ranges.
//!
//! IPv4 only because a NAS, a printer or the host itself usually has a global IPv6
//! address too, which no private-range check would catch.

use std::net::{SocketAddr, SocketAddrV4};

use super::lookup::Answers;
use super::{ExitError, Host, Names, Target};
use crate::Why;
use crate::guard::Screen;
use crate::policy::{self, Refusal};

pub use super::networks::{Network, check, host_networks, is_local};

/// The allowed IPv4 addresses among `addrs`; an error when the rules took them all.
pub fn allowed(addrs: Vec<SocketAddr>, screen: &Screen) -> Result<Vec<SocketAddrV4>, ExitError> {
    let mut refusal = None;
    let ok: Vec<SocketAddrV4> = addrs
        .into_iter()
        .filter_map(|a| match a {
            SocketAddr::V4(v4) => match screen.check(*v4.ip()) {
                Some(why) => {
                    refusal = Some(why);
                    None
                }
                None => Some(v4),
            },
            SocketAddr::V6(_) => None,
        })
        .collect();
    match (ok.is_empty(), refusal) {
        (true, Some(why)) => Err(ExitError::Refused(why)),
        (true, None) => Err(ExitError::Refused(Why::NoAddress)),
        _ => Ok(ok),
    }
}

/// The host's resolver.
pub async fn lookup(name: String, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    Ok(tokio::net::lookup_host((name.as_str(), port)).await?.collect())
}

/// Where the host may connect for `target` (the system exit).
pub async fn addresses(target: &Target, screen: &Screen) -> Result<Vec<SocketAddrV4>, ExitError> {
    if let Some(why) = screen.pending() {
        return Err(ExitError::Refused(why));
    }
    let addrs: Vec<SocketAddr> = match &target.host {
        Host::Ip(ip) => vec![SocketAddr::from((*ip, target.port))],
        Host::Name(name) => {
            if policy::is_onion_name(name) {
                return Err(ExitError::Refused(Why::Policy(Refusal::OnionRequiresTor)));
            }
            lookup(name.clone(), target.port)
                .await
                .map_err(ExitError::Resolve)?
        }
    };
    allowed(addrs, screen)
}

/// What to ask a far end (a proxy, an SSH server) for, under the rule `screen`
/// (ADR 0035). A guest's address is checked (the app's own destinations pass as
/// they are). With `Names::Host` a name is looked up here
/// (`host`) and checked like the system exit's, and the far end gets the address.
/// With `Names::Proxy` a name goes as it is when the far end is elsewhere. When it
/// is ours, the name is first looked up through the far end (`through`) and any
/// refused answer refuses it; the far end then gets the checked IPv4 address, or,
/// for a proxy client on this computer or its network (`Screen::names_kept`), the
/// name itself, its IPv6 answers checked too. That proxy resolves the name again:
/// a zone that answers it differently than the public resolver is the accepted
/// residual risk of ADR 0035, taken so its domain rules keep working.
pub async fn route<H, HR, T, TR>(
    target: &Target,
    names: Names,
    screen: &Screen,
    host: H,
    through: T,
) -> Result<Target, ExitError>
where
    H: FnOnce(String, u16) -> HR,
    HR: Future<Output = std::io::Result<Vec<SocketAddr>>>,
    T: FnOnce(String, bool) -> TR,
    TR: Future<Output = Result<Answers, ExitError>>,
{
    if let Some(why) = screen.pending() {
        return Err(ExitError::Refused(why));
    }
    match (&target.host, names) {
        (Host::Name(name), _) if policy::is_onion_name(name) => {
            Err(ExitError::Refused(Why::Policy(Refusal::OnionRequiresTor)))
        }
        (Host::Ip(_), _) if !screen.guest() => Ok(target.clone()),
        (Host::Ip(ip), _) => match screen.check(*ip) {
            Some(why) => Err(ExitError::Refused(why)),
            None => Ok(target.clone()),
        },
        (Host::Name(name), Names::Host) => {
            let found = host(name.clone(), target.port)
                .await
                .map_err(ExitError::Resolve)?;
            Ok(Target {
                host: Host::Ip(*allowed(found, &screen.host_resolved())?[0].ip()),
                port: target.port,
            })
        }
        (Host::Name(_), Names::Proxy) if !screen.names_first() => Ok(target.clone()),
        (Host::Name(name), Names::Proxy) => {
            let found = through(name.clone(), screen.names_kept()).await?;
            if let Some(why) = screen.refused(&found) {
                return Err(ExitError::Refused(why));
            }
            if screen.names_kept() {
                return Ok(target.clone());
            }
            let ip = found.v4.first().ok_or(ExitError::Refused(Why::NoAddress))?;
            Ok(Target {
                host: Host::Ip(*ip),
                port: target.port,
            })
        }
    }
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;
