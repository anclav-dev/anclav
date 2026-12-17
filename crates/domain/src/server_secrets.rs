//! What the app keeps secret for a server (ADR 0019): the private half of a key
//! it made, and the secrets of the route to it. Only in the Keychain.

use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::secrets::{ExitSecrets, PublicExit, PublicWireGuard};
use crate::server::ServerError;

const WG_HOST_MAX: usize = 253;
const WG_MTU_RANGE: std::ops::RangeInclusive<u16> = 1280..=1500;
const WG_PREFIX_MAX: u8 = 32;

/// A private key in OpenSSH's form; never printed, and wiped from memory
/// when dropped (every clone too: one is kept as long as a server's agent runs).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PrivateKey(pub String);

impl fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrivateKey(***)")
    }
}

impl Drop for PrivateKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl ZeroizeOnDrop for PrivateKey {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSecrets {
    /// A key the app made for the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<PrivateKey>,
    /// The route's password or keys.
    #[serde(default)]
    pub route: ExitSecrets,
}

impl ServerSecrets {
    pub fn is_empty(&self) -> bool {
        self.key.is_none() && self.route.is_empty()
    }
}

/// How the app reaches a server: directly (`System`), through the app's own Tor
/// client, an HTTP or SOCKS5 proxy, or a WireGuard tunnel so the server sees the
/// route's address, never this computer's. `None` reaches nothing; `Saved` must
/// be resolved first; another server to go through is `Server::via`.
pub fn check_route(route: &PublicExit) -> Result<(), ServerError> {
    match route {
        PublicExit::System | PublicExit::Http(_) | PublicExit::Socks5(_) | PublicExit::Tor(_) => Ok(()),
        PublicExit::WireGuard(w) => check_wireguard(w),
        PublicExit::None | PublicExit::Saved { .. } | PublicExit::Ssh(_) => Err(ServerError::Route),
    }
}

fn check_wireguard(w: &PublicWireGuard) -> Result<(), ServerError> {
    let host = &w.endpoint.host;
    let host_ok = !host.is_empty()
        && host.len() <= WG_HOST_MAX
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
    let endpoint_ok = host_ok && w.endpoint.port != 0;
    let allowed_ok = !w.allowed_ips.is_empty() && w.allowed_ips.iter().all(|n| n.prefix <= WG_PREFIX_MAX);
    let address_ok = w.address.prefix <= WG_PREFIX_MAX;
    let mtu_ok = w.mtu.is_none_or(|m| WG_MTU_RANGE.contains(&m));
    if endpoint_ok && allowed_ok && address_ok && mtu_ok {
        Ok(())
    } else {
        Err(ServerError::Route)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Exit;
    use crate::proxy_library::ProxyId;
    use crate::wireguard::WireGuard;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";
    const PUBLIC: &str = "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=";

    fn sample_wg() -> PublicWireGuard {
        let conf = format!(
            "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n\
             [Peer]\nPublicKey = {PUBLIC}\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
        );
        let PublicExit::WireGuard(wg) =
            Exit::WireGuard(Box::new(WireGuard::from_conf(&conf).unwrap())).public()
        else {
            unreachable!("WireGuard exit splits to PublicExit::WireGuard")
        };
        *wg
    }

    #[test]
    fn a_private_key_and_its_clones_are_wiped_when_dropped() {
        fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
        let key = PrivateKey("-----BEGIN OPENSSH PRIVATE KEY-----".into());
        wiped_on_drop(&key);
        wiped_on_drop(&key.clone());
        assert_eq!(format!("{key:?}"), "PrivateKey(***)");
    }

    #[test]
    fn a_private_key_never_shows() {
        let kept = ServerSecrets {
            key: Some(PrivateKey("-----BEGIN OPENSSH PRIVATE KEY-----".into())),
            ..ServerSecrets::default()
        };
        assert!(!format!("{kept:?}").contains("BEGIN"));
        assert!(!kept.is_empty() && ServerSecrets::default().is_empty());
        assert!(check_route(&PublicExit::System).is_ok());
        assert_eq!(check_route(&PublicExit::None), Err(ServerError::Route));
        let saved = PublicExit::Saved {
            id: ProxyId::try_from("abcdef012345").unwrap(),
        };
        assert_eq!(check_route(&saved), Err(ServerError::Route));
        let tor = PublicExit::Tor(crate::tor::TorConfig::new(Vec::new()).unwrap());
        assert_eq!(check_route(&tor), Ok(()), "the app's own Tor client");
    }

    #[test]
    fn wireguard_route_is_accepted_when_valid_and_refused_when_malformed() {
        let valid = sample_wg();
        assert!(check_route(&PublicExit::WireGuard(Box::new(valid.clone()))).is_ok());

        let mut no_allowed = valid.clone();
        no_allowed.allowed_ips.clear();
        assert_eq!(
            check_route(&PublicExit::WireGuard(Box::new(no_allowed))),
            Err(ServerError::Route)
        );

        let mut bad_port = valid.clone();
        bad_port.endpoint.port = 0;
        assert_eq!(
            check_route(&PublicExit::WireGuard(Box::new(bad_port))),
            Err(ServerError::Route)
        );

        let mut bad_mtu = valid.clone();
        bad_mtu.mtu = Some(9000);
        assert_eq!(
            check_route(&PublicExit::WireGuard(Box::new(bad_mtu))),
            Err(ServerError::Route)
        );

        let mut bad_prefix = valid.clone();
        bad_prefix.address.prefix = 33;
        assert_eq!(
            check_route(&PublicExit::WireGuard(Box::new(bad_prefix))),
            Err(ServerError::Route)
        );

        let overlong = "a".repeat(WG_HOST_MAX + 1);
        for bad_host in ["", "vpn.example.com evil", "vpn\n.example.com", overlong.as_str()] {
            let mut bad = valid.clone();
            bad.endpoint.host = bad_host.to_owned();
            assert_eq!(
                check_route(&PublicExit::WireGuard(Box::new(bad))),
                Err(ServerError::Route),
                "{bad_host:?}"
            );
        }
    }
}
