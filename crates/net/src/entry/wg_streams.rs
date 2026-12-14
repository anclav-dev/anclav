//! Active and pending TCP client streams carried inside the WireGuard entry tunnel.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant as StdInstant;

use smoltcp::iface::{SocketHandle, SocketSet};
use smoltcp::socket::tcp;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{Notify, mpsc, oneshot};

use crate::exit::{ExitError, Upstream};
use crate::wg::tunnel::State as TunnelState;
use crate::why::Why;

const DUPLEX_BUFFER: usize = 64 * 1024;
const CHUNK: usize = 16 * 1024;
const CHANNEL_DEPTH: usize = 8;

pub(super) struct ProbeWait {
    pub(super) reply: oneshot::Sender<Result<(), ExitError>>,
    pub(super) deadline: StdInstant,
}

pub(super) fn tunnel_down(detail: String) -> ExitError {
    ExitError::EntryDown {
        why: Why::EntryTunnelDown,
        detail: Some(detail),
    }
}

pub(super) fn poll_probes(probes: &mut Vec<ProbeWait>, state: &TunnelState, now: StdInstant) {
    let mut kept = Vec::new();
    for p in probes.drain(..) {
        match state {
            TunnelState::Up => {
                let _ = p.reply.send(Ok(()));
            }
            TunnelState::Down { text, .. } => {
                let _ = p.reply.send(Err(tunnel_down(text.clone())));
            }
            _ if now >= p.deadline => {
                let _ = p.reply.send(Err(ExitError::entry_down(Why::EntryTimedOut)));
            }
            _ => kept.push(p),
        }
    }
    *probes = kept;
}

pub(super) struct PendingConnect {
    pub(super) reply: oneshot::Sender<Result<Upstream, ExitError>>,
    pub(super) deadline: StdInstant,
}

pub(super) struct ActiveStream {
    to_caller: Option<mpsc::Sender<Vec<u8>>>,
    from_caller: mpsc::Receiver<Vec<u8>>,
    pending_out: Vec<u8>,
    pending_at: usize,
    caller_closed: bool,
}

fn spawn_bridge(
    end: DuplexStream,
    to_driver: mpsc::Sender<Vec<u8>>,
    mut from_driver: mpsc::Receiver<Vec<u8>>,
    wake: Arc<Notify>,
) {
    tokio::spawn(async move {
        let (mut rd, mut wr) = tokio::io::split(end);
        let up = async {
            let mut buf = vec![0u8; CHUNK];
            loop {
                match rd.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if to_driver.send(buf[..n].to_vec()).await.is_err() {
                            break;
                        }
                        wake.notify_one();
                    }
                }
            }
            drop(to_driver);
            wake.notify_one();
        };
        let down = async {
            while let Some(chunk) = from_driver.recv().await {
                if wr.write_all(&chunk).await.is_err() {
                    break;
                }
            }
            let _ = wr.shutdown().await;
        };
        tokio::join!(up, down);
    });
}

pub(super) fn poll_pending(
    pending: &mut HashMap<SocketHandle, PendingConnect>,
    active: &mut HashMap<SocketHandle, ActiveStream>,
    sockets: &mut SocketSet<'static>,
    wake: &Arc<Notify>,
    down: Option<&str>,
    now: StdInstant,
) {
    let handles: Vec<SocketHandle> = pending.keys().copied().collect();
    for handle in handles {
        let state = sockets.get::<tcp::Socket>(handle).state();
        if state == tcp::State::Established {
            if let Some(p) = pending.remove(&handle) {
                let (caller_end, driver_end) = tokio::io::duplex(DUPLEX_BUFFER);
                let (to_caller, from_driver) = mpsc::channel(CHANNEL_DEPTH);
                let (to_driver, from_caller) = mpsc::channel(CHANNEL_DEPTH);
                spawn_bridge(driver_end, to_driver, from_driver, Arc::clone(wake));
                active.insert(
                    handle,
                    ActiveStream {
                        to_caller: Some(to_caller),
                        from_caller,
                        pending_out: Vec::new(),
                        pending_at: 0,
                        caller_closed: false,
                    },
                );
                let _ = p.reply.send(Ok(Upstream {
                    io: Box::new(caller_end),
                    socket: None,
                }));
            }
            continue;
        }
        let expired = pending.get(&handle).is_some_and(|p| now >= p.deadline);
        if (down.is_some() || state == tcp::State::Closed || expired)
            && let Some(p) = pending.remove(&handle)
        {
            sockets.get_mut::<tcp::Socket>(handle).abort();
            sockets.remove(handle);
            let err = if let Some(text) = down {
                ExitError::EntryDown {
                    why: Why::EntryTunnelDown,
                    detail: Some(text.to_owned()),
                }
            } else if expired {
                ExitError::down(Why::ProxyTimedOut)
            } else {
                ExitError::down(Why::ProxyUnreachable)
            };
            let _ = p.reply.send(Err(err));
        }
    }
}

pub(super) fn poll_active(
    active: &mut HashMap<SocketHandle, ActiveStream>,
    sockets: &mut SocketSet<'static>,
    down: Option<&str>,
) {
    let handles: Vec<SocketHandle> = active.keys().copied().collect();
    for handle in handles {
        if down.is_some() {
            sockets.get_mut::<tcp::Socket>(handle).abort();
            active.remove(&handle);
            sockets.remove(handle);
            continue;
        }
        let mut drop_it = false;
        if let Some(stream) = active.get_mut(&handle) {
            let sock = sockets.get_mut::<tcp::Socket>(handle);
            while sock.can_send() {
                if stream.pending_at < stream.pending_out.len() {
                    match sock.send_slice(&stream.pending_out[stream.pending_at..]) {
                        Ok(n) if n > 0 => stream.pending_at += n,
                        _ => break,
                    }
                } else if !stream.caller_closed {
                    match stream.from_caller.try_recv() {
                        Ok(chunk) => {
                            stream.pending_out = chunk;
                            stream.pending_at = 0;
                        }
                        Err(mpsc::error::TryRecvError::Empty) => break,
                        Err(mpsc::error::TryRecvError::Disconnected) => {
                            stream.caller_closed = true;
                            sock.close();
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
            if let Some(to_caller) = stream.to_caller.as_ref() {
                while sock.can_recv() {
                    let Ok(permit) = to_caller.try_reserve() else {
                        break;
                    };
                    let chunk = sock.recv(|b| {
                        let n = b.len().min(CHUNK);
                        (n, b[..n].to_vec())
                    });
                    if let Ok(data) = chunk {
                        if !data.is_empty() {
                            permit.send(data);
                        }
                    } else {
                        break;
                    }
                }
            }
            // Drop `to_caller` as soon as the peer has sent FIN and all buffered data
            // was delivered so half-closed peers never deadlock waiting for our FIN.
            if !sock.may_recv() && sock.recv_queue() == 0 {
                stream.to_caller = None;
            }
            if stream.to_caller.as_ref().is_some_and(mpsc::Sender::is_closed) {
                sock.abort();
                drop_it = true;
            } else if matches!(sock.state(), tcp::State::Closed | tcp::State::TimeWait) {
                drop_it = true;
            }
        }
        if drop_it {
            active.remove(&handle);
            sockets.remove(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wg::locate::IpQueues;
    use smoltcp::iface::{Config as IfaceConfig, Interface};
    use smoltcp::time::Instant;
    use smoltcp::wire::{HardwareAddress, IpAddress, IpCidr};
    use std::net::Ipv4Addr;

    fn make_pair() -> (Interface, IpQueues, Interface, IpQueues) {
        let client_ip = Ipv4Addr::new(10, 66, 0, 2);
        let peer_ip = Ipv4Addr::new(10, 66, 0, 1);
        let mk = |ip: Ipv4Addr, gw: Ipv4Addr| {
            let mut dev = IpQueues::new(1500);
            let mut iface = Interface::new(IfaceConfig::new(HardwareAddress::Ip), &mut dev, Instant::ZERO);
            iface.update_ip_addrs(|a| {
                let _ = a.push(IpCidr::new(IpAddress::Ipv4(ip), 24));
            });
            let _ = iface.routes_mut().add_default_ipv4_route(gw);
            (iface, dev)
        };
        let (ci, cd) = mk(client_ip, peer_ip);
        let (pi, pd) = mk(peer_ip, client_ip);
        (ci, cd, pi, pd)
    }

    fn exchange(
        ci: &mut Interface,
        cd: &mut IpQueues,
        cs: &mut SocketSet<'static>,
        pi: &mut Interface,
        pd: &mut IpQueues,
        ps: &mut SocketSet<'static>,
        t: Instant,
    ) {
        for _ in 0..8 {
            ci.poll(t, cd, cs);
            pd.rx.extend(cd.tx.drain(..));
            pi.poll(t, pd, ps);
            cd.rx.extend(pd.tx.drain(..));
        }
    }

    #[tokio::test]
    async fn peer_fin_closes_caller_read_half_without_deadlock_and_down_aborts() {
        let (mut ci, mut cd, mut pi, mut pd) = make_pair();
        let mut cs = SocketSet::new(Vec::new());
        let mut ps = SocketSet::new(Vec::new());
        let peer_ip = IpAddress::Ipv4(Ipv4Addr::new(10, 66, 0, 1));
        let mut server = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0u8; 4096]),
            tcp::SocketBuffer::new(vec![0u8; 4096]),
        );
        server.listen(8080).unwrap();
        let sh = ps.add(server);

        let mut client = tcp::Socket::new(
            tcp::SocketBuffer::new(vec![0u8; 4096]),
            tcp::SocketBuffer::new(vec![0u8; 4096]),
        );
        client.connect(ci.context(), (peer_ip, 8080), 50_000).unwrap();
        let ch = cs.add(client);

        let t = Instant::from_millis(10);
        exchange(&mut ci, &mut cd, &mut cs, &mut pi, &mut pd, &mut ps, t);

        let mut active = HashMap::new();
        let (to_caller, mut from_driver) = mpsc::channel(CHANNEL_DEPTH);
        let (_to_driver, from_caller) = mpsc::channel(CHANNEL_DEPTH);
        active.insert(
            ch,
            ActiveStream {
                to_caller: Some(to_caller),
                from_caller,
                pending_out: Vec::new(),
                pending_at: 0,
                caller_closed: false,
            },
        );

        // Peer sends payload then FIN while caller has NOT closed its write half yet.
        ps.get_mut::<tcp::Socket>(sh).send_slice(b"hello").unwrap();
        ps.get_mut::<tcp::Socket>(sh).close();
        exchange(&mut ci, &mut cd, &mut cs, &mut pi, &mut pd, &mut ps, t);

        poll_active(&mut active, &mut cs, None);
        assert_eq!(from_driver.recv().await.as_deref(), Some(b"hello".as_slice()));
        // Remote FIN propagated immediately: `to_caller` was dropped -> EOF on `from_driver`.
        assert!(from_driver.recv().await.is_none());
        assert!(
            active.contains_key(&ch),
            "socket stays until caller closes or down"
        );

        // Tunnel down immediately aborts and removes the active stream.
        poll_active(&mut active, &mut cs, Some("tunnel lost"));
        assert!(active.is_empty());
        assert_eq!(cs.iter().count(), 0);
    }
}
