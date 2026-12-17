//! Opening a guest connection: its SYN is held until the exit (or a local route's
//! server) has connected; then a socket listens on exactly that destination and
//! takes the SYN.

use std::sync::Arc;

use smoltcp::socket::tcp;
use smoltcp::time::Instant;
use smoltcp::wire::{IpAddress, IpListenEndpoint};

use super::{Stack, TCP_BUFFER, TCP_TIMEOUT};
use crate::admit;
use crate::conn::{self, Fate, Opened, Via};
use crate::exit::Exit;
use crate::flows::{Live, Pending, Syn};
use crate::frame::Flow;
use crate::locate::{NotFound, Verified};
use crate::log::Entry;
use crate::pin::{ExitPin, PinGate};

impl Stack {
    pub(super) fn syn(&mut self, flow: Flow, frame: &[u8]) {
        match self.flows.syn(flow) {
            Syn::Known => return self.dev.rx.push_back(frame.to_vec()),
            Syn::Held => return,
            Syn::New => {}
        }
        let local = (&self.local, self.filter.gateway);
        let (target, route) = match admit::target(flow, &mut self.fake, &self.exit, local, self.flows.full())
        {
            Ok(t) => t,
            Err((dest, why)) => {
                self.log.record(&Entry::Refuse {
                    proto: "tcp",
                    dest: &dest,
                    why: &why,
                });
                // No socket listens there, so the stack answers with a reset.
                self.dev.rx.push_back(frame.to_vec());
                return;
            }
        };
        if route.is_none()
            && let Some(why) = self.pin.block_why()
        {
            self.log.record(&Entry::Refuse {
                proto: "tcp",
                dest: &target.to_string(),
                why: &why,
            });
            self.dev.rx.push_back(frame.to_vec());
            return;
        }
        let id = self.flows.next_id();
        let tx = self.opened_tx.clone();
        let dest = target.to_string();
        let watch = self
            .journal
            .as_ref()
            .and_then(|j| j.watch(&target, route.is_some()));
        let (via, route) = match route {
            Some(r) => (Via::Local(r.to), Some(format!("local {}", r.to))),
            None => (
                Via::Exit(
                    Arc::clone(&self.exit),
                    Arc::clone(&self.entry),
                    self.guard.clone(),
                ),
                None,
            ),
        };
        let conn = conn::open(
            id,
            via,
            target,
            move |outcome| {
                let _ = tx.send((flow, outcome));
            },
            Arc::clone(&self.wake),
            (!self.blocked.is_empty()).then(|| Arc::clone(&self.blocked)),
            watch,
        );
        let syn = frame.to_vec();
        self.flows.pending.insert(
            flow,
            Pending {
                syn,
                conn,
                dest,
                route,
            },
        );
    }

    /// The exit (or a local route's server) has connected, or failed, for a held SYN.
    pub fn opened(&mut self, flow: Flow, outcome: Opened) {
        let Some(Pending {
            syn,
            mut conn,
            dest,
            route,
        }) = self.flows.pending.remove(&flow)
        else {
            return;
        };
        // A local route says nothing of how the exit stands.
        let by_exit = route.is_none();
        let through = route.unwrap_or_else(|| self.exit_label.clone());
        let socket = match outcome {
            Opened::Connected(socket) => socket,
            Opened::Failed {
                why,
                reason,
                exit_down,
                hop,
            } => {
                self.log.record(&Entry::Fail {
                    dest: &dest,
                    exit: &through,
                    why: &why,
                    reason: &reason,
                    hop,
                });
                if exit_down && by_exit {
                    self.exit_works.down(why, reason, hop);
                }
                self.dev.rx.push_front(syn);
                return;
            }
        };
        if by_exit {
            self.exit_works.connected();
        }
        conn.connected(socket, std::time::Instant::now());
        let mut sock = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER]),
            tcp::SocketBuffer::new(vec![0u8; TCP_BUFFER]),
        );
        // The guest's own stack already coalesces; delaying again adds latency.
        sock.set_nagle_enabled(false);
        sock.set_ack_delay(None);
        sock.set_timeout(Some(TCP_TIMEOUT.into()));
        let endpoint = IpListenEndpoint {
            addr: Some(IpAddress::Ipv4(flow.dst)),
            port: flow.dst_port,
        };
        if sock.listen(endpoint).is_err() {
            conn.end(Fate::Reset);
            self.dev.rx.push_front(syn);
            return;
        }
        let handle = self.sockets.add(sock);
        self.log.record(&Entry::Connect {
            id: conn.id,
            proto: "tcp",
            dest: &dest,
            exit: &through,
        });
        // The SYN goes first and is processed at once, so this socket takes it
        // before another listener on the same destination could.
        self.dev.rx.push_front(syn);
        self.iface.poll(Instant::now(), &mut self.dev, &mut self.sockets);
        self.flows.live.insert(flow, Live { handle, conn });
    }

    /// Evaluates verified exit observations against the active pin; pauses and
    /// aborts non-local exit connections immediately when gated.
    #[cfg(test)]
    pub fn observe_location(&mut self, verified: Verified) {
        let now = self.guard.moves_now();
        self.observe_location_from(verified, now);
    }

    /// The same for a lookup that started on the host networks' generation
    /// `started_on` (an answer from before a move opens nothing, ADR 0035).
    pub(crate) fn observe_location_from(&mut self, verified: Verified, started_on: u64) {
        // The exit's own addresses are never a guest's destination (ADR 0035).
        self.guard.observe_from(verified.located.ip, started_on);
        for seen in &verified.observations {
            self.guard.observe_from(seen.ip, started_on);
        }
        let gate = self.pin.observe_verified(verified).clone();
        self.apply_pin_gate(gate);
    }

    /// Handles a failed exit-location lookup: transient provider/network blips
    /// after an already-verified `Open` state tolerate bounded retries without
    /// resetting established streams, while `Pending`, hard failures (TLS MITM /
    /// hop failures), and sustained outages pause fail-closed.
    pub fn observe_location_failed(&mut self, not_found: &NotFound) {
        let gate = if not_found.is_transient() {
            self.pin.observe_transient_failed(not_found.why.clone())
        } else {
            self.pin.observe_failed(not_found.why.clone())
        }
        .clone();
        self.apply_pin_gate(gate);
    }

    /// Updates the exit pin live without restarting the VM.
    pub fn set_pin(&mut self, pin: ExitPin) {
        let gate = self.pin.set_pin(pin).clone();
        self.apply_pin_gate(gate);
    }

    /// Rotates the embedded Tor client's circuit isolation token when running
    /// with a Tor exit; returns `false` for all other exits. While an exit pin
    /// is active, immediately re-gates fail-closed to `Pending` and aborts
    /// non-local exit flows until the new circuit is verified.
    pub fn new_tor_circuit(&mut self) -> bool {
        let Exit::Tor(tor) = &*self.exit else {
            return false;
        };
        tor.new_circuit();
        if self.pin.is_active() {
            let gate = self.pin.require_reverify().clone();
            self.apply_pin_gate(gate);
        }
        true
    }

    fn apply_pin_gate(&mut self, gate: PinGate) {
        let paused = !gate.is_open();
        self.exit_works.set_pin_gate(gate);
        if paused {
            self.abort_exit_flows();
        }
    }

    /// Terminates pending and live non-local connections immediately when an
    /// exit pin gate pauses the network, emitting immediate RSTs for held SYNs.
    fn abort_exit_flows(&mut self) {
        let gateway = self.filter.gateway;
        let pending_flows: Vec<Flow> = self
            .flows
            .pending
            .keys()
            .copied()
            .filter(|flow| flow.dst != gateway)
            .collect();
        for flow in pending_flows {
            if let Some(pending) = self.flows.pending.remove(&flow) {
                pending.conn.end(Fate::Reset);
                self.dev.rx.push_back(pending.syn);
            }
        }
        let to_abort: Vec<Flow> = self
            .flows
            .live
            .keys()
            .copied()
            .filter(|flow| flow.dst != gateway)
            .collect();
        for flow in to_abort {
            if let Some(live) = self.flows.live.remove(&flow) {
                self.sockets.get_mut::<tcp::Socket>(live.handle).abort();
                self.flush();
                self.sockets.remove(live.handle);
                self.log.record(&Entry::Close {
                    id: live.conn.id,
                    sent: live.conn.sent,
                    received: live.conn.received,
                    reset: true,
                });
                live.conn.end(Fate::Reset);
            }
        }
    }
}
