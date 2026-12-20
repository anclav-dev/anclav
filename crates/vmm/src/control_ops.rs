//! Individual control-socket handlers for models, browser, network exit, and ports.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{Endpoint, ModelsAsk};
use anclav_guest_protocol::BrowserCommand;
use anclav_vmm_protocol::{ControlRequest, ControlResponse, LOCATE_WAIT, MODELS_WAIT, TOR_CIRCUIT_WAIT};

use crate::guest::AgentLink;
use crate::network::local_routes;

use super::{Machine, err, status_resp, unanswered};

/// Longest wait for a live exit-pin update on the running network loop.
const PIN_UPDATE_WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
struct RouteState {
    temp: Vec<Endpoint>,
    #[cfg(test)]
    active: Vec<anclav_net::LocalRoute>,
}

/// Coordinates `anclav_net::LocalRoutes` updates between live `Endpoints`
/// changes and overlapping temporary local-server probes (`Models`).
#[derive(Debug, Clone, Default)]
pub struct RouteTable {
    routes: anclav_net::LocalRoutes,
    state: Arc<Mutex<RouteState>>,
}

/// RAII guard keeping a temporary local endpoint route open for the duration of
/// a `Models` probe and recomputing active routes on drop.
#[derive(Debug)]
pub(super) struct TempRouteGuard<'a> {
    table: &'a RouteTable,
    link: &'a AgentLink,
    endpoint: Endpoint,
}

impl Drop for TempRouteGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.table.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = state.temp.iter().position(|e| e == &self.endpoint) {
            state.temp.swap_remove(pos);
        }
        let base = self.link.endpoints();
        self.table.apply(&base, &mut state);
    }
}

impl RouteTable {
    pub fn new(routes: anclav_net::LocalRoutes) -> Self {
        Self {
            routes,
            state: Arc::new(Mutex::new(RouteState::default())),
        }
    }

    fn apply(&self, base: &[Endpoint], state: &mut RouteState) {
        let mut combined = local_routes(base);
        for route in local_routes(&state.temp) {
            if !combined.contains(&route) {
                combined.push(route);
            }
        }
        #[cfg(test)]
        {
            state.active = combined.clone();
        }
        self.routes.set(combined);
    }

    /// Updates permanent endpoints and recomputes local routes while preserving
    /// any active temporary `Models` probe routes.
    pub(super) fn set_endpoints(&self, link: &AgentLink, endpoints: Vec<Endpoint>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.apply(&endpoints, &mut state);
        // Kept for the agent's next connection as the keys are.
        link.set_endpoints(endpoints);
    }

    /// Temporarily opens a local route for `endpoint` until the returned guard drops.
    pub(super) fn hold_temp<'a>(
        &'a self,
        link: &'a AgentLink,
        endpoint: Endpoint,
    ) -> Option<TempRouteGuard<'a>> {
        endpoint.local_route()?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.temp.push(endpoint.clone());
        let base = link.endpoints();
        self.apply(&base, &mut state);
        drop(state);
        Some(TempRouteGuard {
            table: self,
            link,
            endpoint,
        })
    }

    #[cfg(test)]
    fn active_routes(&self) -> Vec<anclav_net::LocalRoute> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .active
            .clone()
    }
}

/// An endpoint's model list, fetched by the guest. A server of this computer or its
/// network that is not among the endpoints yet (the dialog adding it asks first)
/// gets its route for this fetch only.
pub(super) fn models(machine: &Machine, ask: ModelsAsk) -> ControlResponse {
    let _temp_route = machine.routes.hold_temp(&machine.link, ask.endpoint.clone());
    match machine.link.ask_models(ask, MODELS_WAIT) {
        Ok(models) => ControlResponse::Models { models },
        Err(e) => unanswered(e),
    }
}

/// Starts, shows a page in, or stops the browser; what it says from now on
/// answers this: an earlier failure is forgotten (the app tells a start that
/// fails by it).
pub(super) fn browser(machine: &Machine, command: BrowserCommand) -> ControlResponse {
    let is_open = matches!(command, BrowserCommand::Open { .. });
    if is_open {
        machine.board.forget_browser_failure();
    }
    if machine.link.browser(command) {
        machine.board.wake_browser();
        if is_open {
            machine.idle.note_browser_open();
        }
        ControlResponse::Status {
            status: machine.board.get(),
        }
    } else {
        err("the machine is not ready")
    }
}

pub(super) fn set_exit_pin(machine: &Machine, pin: &anclav_domain::ExitPin) -> ControlResponse {
    match crate::network::net_exit_pin(pin) {
        Ok(net_pin) => {
            machine.net.pin.set(net_pin, PIN_UPDATE_WAIT);
            status_resp(&machine.board)
        }
        Err(e) => err(e.to_string()),
    }
}

pub(super) fn handle_ports(machine: &Machine, req: ControlRequest) -> ControlResponse {
    match req {
        ControlRequest::PortOpen { guest_port } => match machine.ports.open(guest_port) {
            Ok(host_port) => ControlResponse::PortOpened {
                guest_port,
                host_port,
            },
            Err(message) => ControlResponse::Error { message },
        },
        ControlRequest::PortClose { guest_port } => {
            machine.ports.close(guest_port);
            status_resp(&machine.board)
        }
        ControlRequest::PinnedPorts { ports } => {
            machine.ports.set_pinned(ports);
            status_resp(&machine.board)
        }
        _ => err("not a port request"),
    }
}

pub(super) fn exit_address(machine: &Machine, again: bool) -> ControlResponse {
    // Asked again: a new lookup (or the one that runs). Otherwise the
    // one made at start, waited for while it runs.
    let wait = if again {
        // Not answered in time: what is known stands.
        machine.net.locate.run(LOCATE_WAIT);
        Duration::ZERO
    } else {
        LOCATE_WAIT
    };
    ControlResponse::ExitAddress {
        address: machine.board.located(wait),
    }
}

pub(super) fn new_tor_circuit(machine: &Machine) -> ControlResponse {
    match machine.net.tor.new_circuit(TOR_CIRCUIT_WAIT) {
        Some(true) => ControlResponse::Ok,
        Some(false) => err("this machine is not using a Tor exit"),
        None => err("the network did not answer"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests fail by panicking")]
mod tests {
    use anclav_domain::{EndpointKind, EndpointName, EndpointUrl};

    use super::*;

    fn local_ep(name: &str, port: u16) -> Endpoint {
        Endpoint::new(
            EndpointName::try_from(name.to_owned()).unwrap(),
            EndpointKind::Local,
            EndpointUrl::try_from(format!("http://127.0.0.1:{port}/v1")).unwrap(),
            vec![],
        )
        .unwrap()
    }

    fn internet_ep(name: &str) -> Endpoint {
        Endpoint::new(
            EndpointName::try_from(name.to_owned()).unwrap(),
            EndpointKind::OpenAi,
            EndpointUrl::try_from("https://api.example.com/v1".to_owned()).unwrap(),
            vec![],
        )
        .unwrap()
    }

    fn ports(table: &RouteTable) -> Vec<u16> {
        let mut p: Vec<u16> = table.active_routes().into_iter().map(|r| r.port).collect();
        p.sort_unstable();
        p
    }

    #[test]
    fn overlapping_temp_probes_and_endpoints_update_preserve_active_routes() {
        let perm_a = local_ep("perm-a", 8081);
        let perm_b = local_ep("perm-b", 8082);
        let probe_1 = local_ep("local-one", 11434);
        let probe_2 = local_ep("local-two", 1234);

        let link = AgentLink::new(vec![], vec![perm_a], vec![]);
        let table = RouteTable::default();

        // Internet endpoint needs no temporary local route.
        assert!(table.hold_temp(&link, internet_ep("cloud")).is_none());

        // Start two overlapping probes on distinct local ports, plus a second probe on probe_1.
        let first_probe = table.hold_temp(&link, probe_1.clone()).unwrap();
        assert_eq!(ports(&table), vec![8081, 11434]);

        let other_probe = table.hold_temp(&link, probe_2).unwrap();
        assert_eq!(ports(&table), vec![1234, 8081, 11434]);

        let repeat_probe = table.hold_temp(&link, probe_1).unwrap();
        assert_eq!(ports(&table), vec![1234, 8081, 11434]);

        // Concurrent ControlRequest::Endpoints replaces perm_a with perm_b while probes are active.
        table.set_endpoints(&link, vec![perm_b]);
        assert_eq!(ports(&table), vec![1234, 8082, 11434]);

        // Dropping one of the two probe_1 guards keeps port 11434 open for repeat_probe.
        drop(first_probe);
        assert_eq!(ports(&table), vec![1234, 8082, 11434]);

        // Dropping other_probe closes port 1234 while keeping perm_b and repeat_probe.
        drop(other_probe);
        assert_eq!(ports(&table), vec![8082, 11434]);

        // Dropping the last probe_1 guard restores only permanent endpoints.
        drop(repeat_probe);
        assert_eq!(ports(&table), vec![8082]);
    }
}
