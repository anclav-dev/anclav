//! Individual control-socket handlers for models, browser, network exit, and ports.

use std::time::Duration;

use anclav_domain::ModelsAsk;
use anclav_guest_protocol::BrowserCommand;
use anclav_vmm_protocol::{ControlRequest, ControlResponse, LOCATE_WAIT, MODELS_WAIT, TOR_CIRCUIT_WAIT};

use crate::network::local_routes;

use super::{Machine, err, status_resp, unanswered};

/// Longest wait for a live exit-pin update on the running network loop.
const PIN_UPDATE_WAIT: Duration = Duration::from_secs(5);

/// An endpoint's model list, fetched by the guest. A server of this computer or its
/// network that is not among the endpoints yet (the dialog adding it asks first)
/// gets its route for this fetch only.
pub(super) fn models(machine: &Machine, ask: ModelsAsk) -> ControlResponse {
    let link = &machine.link;
    let opened = ask.endpoint.local_route().is_some() && !link.endpoints().contains(&ask.endpoint);
    if opened {
        let mut with = vec![ask.endpoint.clone()];
        with.extend(link.endpoints());
        machine.routes.set(local_routes(&with));
    }
    let answer = link.ask_models(ask, MODELS_WAIT);
    if opened {
        machine.routes.set(local_routes(&link.endpoints()));
    }
    match answer {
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
