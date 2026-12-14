//! Names resolved on the host (the system exit, and proxies on the host's own
//! networks): IPv4 only, and never to the host, its networks or private ranges.
//!
//! IPv4 only because a NAS, a printer or the host itself usually has a global IPv6
//! address too, which no private-range check would catch. The host's own networks
//! come from its interfaces, re-read now and then, since public addresses on a LAN
//! (or a public address on the host itself) are not private either.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{ExitError, Host, Names, Target};
use crate::Why;
use crate::policy::{self, Refusal};

/// How long the list of the host's networks is trusted before it is read again: a
/// second, so a network the host just joined counts at once.
const NETWORKS_FRESH: Duration = Duration::from_secs(1);

/// One IPv4 network the host is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    pub addr: Ipv4Addr,
    pub mask: Ipv4Addr,
}

impl Network {
    fn contains(self, ip: Ipv4Addr) -> bool {
        let m = u32::from(self.mask);
        u32::from(ip) & m == u32::from(self.addr) & m
    }
}

/// Shortest prefix taken as a network. VPN interfaces often report a very wide mask
/// (/8, or none at all), which would make a good part of the internet "the host's
/// network": for those the interface's own address is what counts.
const SHORTEST_PREFIX: u32 = 16;

fn sane_mask(mask: Ipv4Addr) -> Ipv4Addr {
    if u32::from(mask).leading_ones() < SHORTEST_PREFIX {
        Ipv4Addr::BROADCAST
    } else {
        mask
    }
}

static NETWORKS: Mutex<Option<(Instant, Vec<Network>)>> = Mutex::new(None);

/// The host's IPv4 networks, from its interfaces.
pub fn host_networks() -> Vec<Network> {
    let mut cache = NETWORKS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, nets)) = cache.as_ref()
        && at.elapsed() < NETWORKS_FRESH
    {
        return nets.clone();
    }
    let nets: Vec<Network> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some(Network {
                addr: v4.ip,
                mask: sane_mask(v4.netmask),
            }),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect();
    *cache = Some((Instant::now(), nets.clone()));
    nets
}

/// `None` when the host may connect to `ip` for the guest.
pub fn check(ip: Ipv4Addr, networks: &[Network]) -> Option<Refusal> {
    policy::check_v4(ip).or_else(|| {
        networks
            .iter()
            .any(|n| n.contains(ip))
            .then_some(Refusal::HostNetwork)
    })
}

/// Whether an address belongs to the host or a network it is on.
pub fn is_local(ip: IpAddr, networks: &[Network]) -> bool {
    match ip {
        IpAddr::V4(v4) => check(v4, networks).is_some(),
        IpAddr::V6(v6) => {
            v6.to_ipv4_mapped()
                .is_some_and(|v4| check(v4, networks).is_some())
                || policy::check_ip(ip).is_some()
        }
    }
}

/// The allowed IPv4 addresses among `addrs`; an error when the rules took them all.
pub fn allowed(addrs: Vec<SocketAddr>, networks: &[Network]) -> Result<Vec<SocketAddrV4>, ExitError> {
    let mut refusal = None;
    let ok: Vec<SocketAddrV4> = addrs
        .into_iter()
        .filter_map(|a| match a {
            SocketAddr::V4(v4) => match check(*v4.ip(), networks) {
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
        (true, Some(why)) => Err(ExitError::Refused(Why::Policy(why))),
        (true, None) => Err(ExitError::Refused(Why::NoAddress)),
        _ => Ok(ok),
    }
}

/// The host's resolver.
pub async fn lookup(name: String, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    Ok(tokio::net::lookup_host((name.as_str(), port)).await?.collect())
}

/// Where the host may connect for `target`.
pub async fn addresses(target: &Target) -> Result<Vec<SocketAddrV4>, ExitError> {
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
    allowed(addrs, &host_networks())
}

/// What to ask a proxy for. With `Names::Proxy` a name goes to the proxy as it is;
/// with `Names::Host` it is looked up here (`lookup`), checked like the system
/// exit's, and the proxy gets the address. An address the guest used itself is
/// checked against the host's networks when the proxy is on one of them (`local`),
/// since such a proxy would reach them.
pub async fn route<F, R>(
    target: &Target,
    local: bool,
    names: Names,
    networks: &[Network],
    lookup: F,
) -> Result<Target, ExitError>
where
    F: FnOnce(String, u16) -> R,
    R: Future<Output = std::io::Result<Vec<SocketAddr>>>,
{
    match (&target.host, names) {
        (Host::Name(name), _) if policy::is_onion_name(name) => {
            Err(ExitError::Refused(Why::Policy(Refusal::OnionRequiresTor)))
        }
        (Host::Name(_), Names::Proxy) => Ok(target.clone()),
        (Host::Name(name), Names::Host) => {
            let found = lookup(name.clone(), target.port)
                .await
                .map_err(ExitError::Resolve)?;
            let addr = allowed(found, networks)?[0];
            Ok(Target {
                host: Host::Ip(*addr.ip()),
                port: target.port,
            })
        }
        (Host::Ip(ip), _) => match check(*ip, networks) {
            Some(why) if local => Err(ExitError::Refused(Why::Policy(why))),
            _ => Ok(target.clone()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addrs(list: &[&str]) -> Vec<SocketAddr> {
        list.iter().map(|a| a.parse().unwrap()).collect()
    }

    fn lan() -> Vec<Network> {
        vec![
            Network {
                addr: "203.0.113.7".parse().unwrap(),
                mask: "255.255.255.0".parse().unwrap(),
            },
            Network {
                addr: "127.0.0.1".parse().unwrap(),
                mask: "255.0.0.0".parse().unwrap(),
            },
        ]
    }

    #[test]
    fn a_name_that_points_at_the_host_or_its_lan_is_refused() {
        let err = allowed(addrs(&["127.0.0.1:80", "[::1]:80"]), &[]).unwrap_err();
        assert_eq!(err.to_string(), "loopback address");
        assert!(allowed(addrs(&["192.168.1.10:22"]), &[]).is_err());
        // A LAN with public addresses: the host's own network all the same.
        let err = allowed(addrs(&["203.0.113.50:443"]), &lan()).unwrap_err();
        assert_eq!(err.to_string(), Refusal::HostNetwork.as_str());
    }

    #[test]
    fn only_public_ipv4_is_kept() {
        let ok = allowed(
            addrs(&["[2606:4700::1]:443", "10.0.0.1:443", "1.1.1.1:443"]),
            &lan(),
        )
        .unwrap();
        assert_eq!(ok, ["1.1.1.1:443".parse::<SocketAddrV4>().unwrap()]);
        // A global IPv6 address may well be a machine at home: never used.
        let err = allowed(addrs(&["[2a02:810d::5]:443"]), &[]).unwrap_err();
        assert!(err.to_string().contains("no IPv4"), "{err}");
    }

    #[test]
    fn local_proxies_are_recognised() {
        assert!(is_local("127.0.0.1".parse().unwrap(), &[]));
        assert!(is_local("::1".parse().unwrap(), &[]));
        assert!(is_local("203.0.113.9".parse().unwrap(), &lan()));
        assert!(!is_local("1.1.1.1".parse().unwrap(), &lan()));
    }

    #[test]
    fn an_interface_without_a_netmask_is_only_its_own_address() {
        assert_eq!(sane_mask(Ipv4Addr::UNSPECIFIED), Ipv4Addr::BROADCAST);
        assert_eq!(
            sane_mask("255.255.0.0".parse().unwrap()).to_string(),
            "255.255.0.0"
        );
        let nets = host_networks();
        assert!(
            nets.iter()
                .all(|n| u32::from(n.mask).leading_ones() >= SHORTEST_PREFIX)
        );
    }

    #[test]
    fn the_hosts_networks_are_read_from_its_interfaces() {
        let nets = host_networks();
        assert!(nets.iter().any(|n| n.addr.is_loopback()), "{nets:?}");
    }

    fn name(n: &str) -> Target {
        Target {
            host: Host::Name(n.into()),
            port: 443,
        }
    }

    /// A resolver that answers every name with `addr` and never touches the network.
    fn answering(
        addr: &'static str,
    ) -> impl FnOnce(String, u16) -> std::future::Ready<std::io::Result<Vec<SocketAddr>>> {
        move |_, port| std::future::ready(Ok(vec![SocketAddr::new(addr.parse().unwrap(), port)]))
    }

    #[tokio::test]
    async fn by_default_the_proxy_gets_the_name_local_or_not() {
        for local in [false, true] {
            let t = route(
                &name("example.com"),
                local,
                Names::Proxy,
                &lan(),
                answering("127.0.0.1"),
            )
            .await
            .unwrap();
            assert_eq!(t, name("example.com"), "local proxy: {local}");
        }
    }

    #[tokio::test]
    async fn names_resolved_on_the_host_are_checked_there() {
        let to_loopback = route(
            &name("localtest.me"),
            true,
            Names::Host,
            &lan(),
            answering("127.0.0.1"),
        )
        .await;
        assert!(matches!(to_loopback, Err(ExitError::Refused(_))));
        let to_lan = route(
            &name("nas.example"),
            true,
            Names::Host,
            &lan(),
            answering("203.0.113.9"),
        )
        .await;
        assert!(matches!(to_lan, Err(ExitError::Refused(_))));
        let public = route(
            &name("example.com"),
            true,
            Names::Host,
            &lan(),
            answering("1.1.1.1"),
        )
        .await
        .unwrap();
        assert_eq!(public.host, Host::Ip("1.1.1.1".parse().unwrap()));
    }

    #[tokio::test]
    async fn an_address_on_the_hosts_network_is_refused_through_a_local_proxy_only() {
        let t = Target {
            host: Host::Ip("203.0.113.9".parse().unwrap()),
            port: 80,
        };
        assert!(
            route(&t, true, Names::Proxy, &lan(), answering("0.0.0.0"))
                .await
                .is_err()
        );
        assert!(
            route(&t, false, Names::Proxy, &lan(), answering("0.0.0.0"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_refused_literal_fails_before_any_lookup() {
        let t = Target {
            host: Host::Ip("127.0.0.1".parse().unwrap()),
            port: 9,
        };
        assert!(matches!(addresses(&t).await, Err(ExitError::Refused(_))));
    }
}
