//! Whether a connection the guest opens may go out, and where to: the host it
//! looked up (behind a fake address) or the address itself. A refusal names the
//! host too, so the log says what the guest wanted, not the address that stands
//! for it.

use std::net::Ipv4Addr;

use crate::exit::{Exit, Host, Target};
use crate::fakeip::FakeIps;
use crate::frame::Flow;
use crate::local::{LocalRoute, LocalRoutes};
use crate::policy::{self, Refusal};
use crate::why::Why;

/// `full`: the stack holds as many connections as it may. A connection to the
/// gateway at a local route's port is that route's, whatever the exit.
pub fn target(
    flow: Flow,
    fake: &mut FakeIps,
    exit: &Exit,
    (local, gateway): (&LocalRoutes, Ipv4Addr),
    full: bool,
) -> Result<(Target, Option<LocalRoute>), (String, Why)> {
    if let Some(route) = local.at(gateway, flow.dst, flow.dst_port) {
        let target = Target {
            host: Host::Name(route.name.clone()),
            port: route.port,
        };
        if full {
            return Err((target.to_string(), Why::TooManyConnections));
        }
        return Ok((target, Some(route)));
    }
    let address = || format!("{}:{}", flow.dst, flow.dst_port);
    let host = if FakeIps::contains(flow.dst) {
        let name = fake
            .name(flow.dst)
            .ok_or_else(|| (address(), Why::Policy(Refusal::UnknownFakeAddress)))?;
        Host::Name(name)
    } else if let Some(why) = policy::check_v4(flow.dst) {
        return Err((address(), Why::Policy(why)));
    } else {
        Host::Ip(flow.dst)
    };
    let target = Target {
        host,
        port: flow.dst_port,
    };
    if let Host::Name(name) = &target.host
        && policy::is_onion_name(name)
        && !matches!(exit, Exit::Tor(_))
    {
        return Err((target.to_string(), Why::Policy(Refusal::OnionRequiresTor)));
    }
    if *exit == Exit::None {
        return Err((target.to_string(), Why::NoExit));
    }
    if full {
        return Err((target.to_string(), Why::TooManyConnections));
    }
    Ok((target, None))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const GATEWAY: Ipv4Addr = Ipv4Addr::new(10, 0, 2, 2);

    fn flow(dst: Ipv4Addr, dst_port: u16) -> Flow {
        Flow {
            guest_port: 40000,
            dst,
            dst_port,
        }
    }

    #[test]
    fn a_refusal_names_the_host_the_guest_looked_up() {
        let none = LocalRoutes::default();
        let local = (&none, GATEWAY);
        let mut fake = FakeIps::default();
        let ip = fake.address("example.com", Instant::now(), |_| false).unwrap();
        assert_eq!(
            target(flow(ip, 443), &mut fake, &Exit::None, local, false).unwrap_err(),
            ("example.com:443".to_owned(), Why::NoExit)
        );
        let lan = flow(Ipv4Addr::new(192, 168, 1, 1), 443);
        assert_eq!(
            target(lan, &mut fake, &Exit::System, local, false).unwrap_err(),
            ("192.168.1.1:443".to_owned(), Why::Policy(Refusal::PrivateNetwork))
        );
        assert!(target(flow(ip, 443), &mut fake, &Exit::System, local, false).is_ok());
        assert_eq!(
            target(flow(ip, 443), &mut fake, &Exit::System, local, true)
                .unwrap_err()
                .1,
            Why::TooManyConnections
        );
    }

    #[test]
    fn only_a_routes_port_on_the_gateway_reaches_the_host_and_without_an_exit_too() {
        let routes = LocalRoutes::new(vec![LocalRoute {
            name: "ollama.models.internal".into(),
            port: 11434,
            to: "127.0.0.1:11434".parse().unwrap(),
        }]);
        let local = (&routes, GATEWAY);
        let mut fake = FakeIps::default();
        let (t, route) = target(flow(GATEWAY, 11434), &mut fake, &Exit::None, local, false).unwrap();
        assert_eq!(t.to_string(), "ollama.models.internal:11434");
        assert_eq!(route.unwrap().to.to_string(), "127.0.0.1:11434");
        // Any other port of the gateway, or the route's port elsewhere, is not it.
        for (dst, port) in [(GATEWAY, 22), (Ipv4Addr::LOCALHOST, 11434)] {
            assert!(
                target(flow(dst, port), &mut fake, &Exit::System, local, false).is_err(),
                "{dst}:{port}"
            );
        }
        routes.set(Vec::new());
        assert!(target(flow(GATEWAY, 11434), &mut fake, &Exit::System, local, false).is_err());
    }
}
