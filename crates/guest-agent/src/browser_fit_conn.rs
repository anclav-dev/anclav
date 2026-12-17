//! Minimal Unix-socket X11 transport for `browser_fit`: synchronous request
//! round-trips (buffering interleaved events with bounded memory and wall-clock
//! deadlines) and blocking event reads at 0% CPU when idle.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "used by Linux display fit watcher and tests")
)]

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

use crate::browser_fit_proto::{
    Geometry, PACKET_ERROR, PACKET_REPLY, SetupInfo, decode_geometry_reply, decode_intern_atom_reply,
    decode_query_tree_parent, decode_setup_body, decode_u32_property_reply, encode_get_geometry,
    encode_get_property, encode_intern_atom, encode_query_tree, encode_select_events, encode_setup_request,
    packet_extra_bytes, packet_seq,
};

const PROPERTY_MAX_LONGS: u32 = 1024;
const MAX_REPLY_EXTRA_BYTES: usize = 256 * 1024;
pub(crate) const MAX_PENDING_EVENTS: usize = 4096;
const IO_TIMEOUT: Duration = Duration::from_secs(5);

const CONNECT_POLL: Duration = Duration::from_millis(50);

/// Connects to the display's socket at `path`, again and again until `timeout`.
pub(crate) fn connect_with_retry(path: &Path, timeout: Duration) -> Option<UnixStream> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(stream) = UnixStream::connect(path) {
            return Some(stream);
        }
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        std::thread::sleep(CONNECT_POLL.min(deadline - now));
    }
}

/// Whether `err` is the display going away (the browser ended), not a fault.
pub(crate) fn is_eof_error(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        cause.downcast_ref::<io::Error>().is_some_and(|e| {
            matches!(
                e.kind(),
                ErrorKind::UnexpectedEof
                    | ErrorKind::BrokenPipe
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
            )
        })
    })
}

pub(crate) struct X11Conn {
    stream: UnixStream,
    seq: u16,
    pending_events: VecDeque<[u8; 32]>,
    io_timeout: Duration,
}

impl X11Conn {
    pub(crate) fn handshake(mut stream: UnixStream) -> io::Result<(Self, SetupInfo)> {
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.write_all(&encode_setup_request())?;
        stream.flush()?;

        let mut head = [0u8; 8];
        read_exact_retry(&mut stream, &mut head)?;
        let extra_len = usize::from(u16::from_le_bytes([head[6], head[7]])).saturating_mul(4);
        if extra_len > MAX_REPLY_EXTRA_BYTES {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "X11 setup response too large",
            ));
        }
        let mut body = vec![0u8; extra_len];
        read_exact_retry(&mut stream, &mut body)?;
        if head[0] != 1 {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "X11 setup rejected"));
        }
        let info = decode_setup_body(&body)
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "malformed X11 setup body"))?;
        Ok((
            Self {
                stream,
                seq: 0,
                pending_events: VecDeque::new(),
                io_timeout: IO_TIMEOUT,
            },
            info,
        ))
    }

    #[cfg(test)]
    pub(crate) fn set_io_timeout(&mut self, timeout: Duration) {
        self.io_timeout = timeout;
    }

    pub(crate) fn send_request(&mut self, bytes: &[u8]) -> io::Result<u16> {
        self.stream.write_all(bytes)?;
        self.stream.flush()?;
        self.seq = self.seq.wrapping_add(1);
        Ok(self.seq)
    }

    fn round_trip(&mut self, request: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let expected = self.send_request(request)?;
        let deadline = Instant::now() + self.io_timeout;
        loop {
            let remaining = remaining_until(deadline)?;
            let (head, extra) = self.read_packet(remaining)?;
            match head[0] {
                PACKET_REPLY if packet_seq(&head) == expected => {
                    let mut reply = Vec::with_capacity(32 + extra.len());
                    reply.extend_from_slice(&head);
                    reply.extend_from_slice(&extra);
                    return Ok(Some(reply));
                }
                PACKET_ERROR if packet_seq(&head) == expected => return Ok(None),
                PACKET_REPLY | PACKET_ERROR => {}
                _ => {
                    if self.pending_events.len() >= MAX_PENDING_EVENTS {
                        return Err(io::Error::new(
                            ErrorKind::InvalidData,
                            "X11 pending event queue overflow",
                        ));
                    }
                    self.pending_events.push_back(head);
                }
            }
        }
    }

    pub(crate) fn next_event(&mut self, timeout: Option<Duration>) -> io::Result<Option<[u8; 32]>> {
        if let Some(ev) = self.pending_events.pop_front() {
            return Ok(Some(ev));
        }
        let deadline = timeout.map(|d| Instant::now() + d);
        loop {
            let idle = match deadline {
                Some(dl) => {
                    let Some(rem) = dl.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
                        return Ok(None);
                    };
                    Some(rem)
                }
                None => None,
            };
            let Some((head, _)) = self.try_read_packet(idle)? else {
                return Ok(None);
            };
            if head[0] != PACKET_REPLY && head[0] != PACKET_ERROR {
                return Ok(Some(head));
            }
        }
    }

    /// Reads one complete packet within `timeout` (used by `round_trip`).
    fn read_packet(&mut self, timeout: Duration) -> io::Result<([u8; 32], Vec<u8>)> {
        self.stream.set_read_timeout(Some(timeout))?;
        let mut head = [0u8; 32];
        read_exact_retry(&mut self.stream, &mut head)?;
        let extra = self.read_extra(&head, Some(timeout))?;
        Ok((head, extra))
    }

    /// Reads one complete packet for `next_event`: returns `Ok(None)` ONLY when
    /// `WouldBlock`/`TimedOut` occurs before byte 0 is read. Once byte 0 is read,
    /// switches to `self.io_timeout` and propagates any mid-packet timeout as an
    /// error so X11 framing can never desynchronize.
    fn try_read_packet(&mut self, idle_timeout: Option<Duration>) -> io::Result<Option<([u8; 32], Vec<u8>)>> {
        self.stream.set_read_timeout(idle_timeout)?;
        let mut head = [0u8; 32];
        let first = loop {
            match self.stream.read(&mut head) {
                Ok(0) => {
                    return Err(io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "X11 display server closed",
                    ));
                }
                Ok(n) => break n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            }
        };
        if first < head.len() {
            self.stream.set_read_timeout(Some(self.io_timeout))?;
            read_exact_retry(&mut self.stream, &mut head[first..])?;
        }
        let extra = self.read_extra(&head, Some(self.io_timeout))?;
        Ok(Some((head, extra)))
    }

    fn read_extra(&mut self, head: &[u8; 32], timeout: Option<Duration>) -> io::Result<Vec<u8>> {
        let extra_len = packet_extra_bytes(head);
        if extra_len == 0 {
            return Ok(Vec::new());
        }
        if extra_len > MAX_REPLY_EXTRA_BYTES {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "X11 reply payload exceeds limit",
            ));
        }
        self.stream.set_read_timeout(timeout)?;
        let mut extra = vec![0u8; extra_len];
        read_exact_retry(&mut self.stream, &mut extra)?;
        Ok(extra)
    }

    pub(crate) fn intern_atom(&mut self, name: &str) -> Result<u32> {
        let req = encode_intern_atom(name, false);
        let reply = self
            .round_trip(&req)
            .with_context(|| format!("intern atom {name}"))?
            .with_context(|| format!("X11 rejected InternAtom {name}"))?;
        decode_intern_atom_reply(&reply).with_context(|| format!("decode atom {name}"))
    }

    pub(crate) fn select_events(&mut self, window: u32, mask: u32) -> io::Result<()> {
        let _ = self.send_request(&encode_select_events(window, mask))?;
        Ok(())
    }

    pub(crate) fn get_u32_property(&mut self, window: u32, property: u32) -> io::Result<Option<Vec<u32>>> {
        let req = encode_get_property(window, property, PROPERTY_MAX_LONGS);
        Ok(self
            .round_trip(&req)?
            .map(|reply| decode_u32_property_reply(&reply)))
    }

    pub(crate) fn get_geometry(&mut self, drawable: u32) -> io::Result<Option<Geometry>> {
        let req = encode_get_geometry(drawable);
        Ok(self
            .round_trip(&req)?
            .and_then(|reply| decode_geometry_reply(&reply)))
    }

    pub(crate) fn query_tree_parent(&mut self, window: u32) -> io::Result<Option<(u32, u32)>> {
        let req = encode_query_tree(window);
        Ok(self
            .round_trip(&req)?
            .and_then(|reply| decode_query_tree_parent(&reply)))
    }
}

fn remaining_until(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::Error::new(ErrorKind::TimedOut, "X11 round-trip timed out"))
}

fn read_exact_retry(stream: &mut UnixStream, mut buf: &mut [u8]) -> io::Result<()> {
    while !buf.is_empty() {
        match stream.read(buf) {
            Ok(0) => {
                return Err(io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "X11 display server closed",
                ));
            }
            Ok(n) => buf = &mut buf[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser_fit_proto::EVENT_PROPERTY_NOTIFY;

    fn test_conn() -> (X11Conn, UnixStream) {
        let (client, server) = UnixStream::pair().expect("unix socket pair");
        let conn = X11Conn {
            stream: client,
            seq: 0,
            pending_events: VecDeque::new(),
            io_timeout: Duration::from_millis(60),
        };
        (conn, server)
    }

    #[test]
    fn next_event_distinguishes_zero_byte_idle_timeout_from_mid_packet_timeout() {
        let (mut conn, mut server) = test_conn();
        // 0 bytes available -> clean idle timeout Ok(None).
        assert_eq!(conn.next_event(Some(Duration::from_millis(20))).unwrap(), None);

        // Partial 32-byte event (5 bytes written, remainder stalled) -> MUST return Err, not Ok(None).
        server.write_all(&[EVENT_PROPERTY_NOTIFY, 0, 0, 0, 1]).unwrap();
        let err = conn.next_event(Some(Duration::from_millis(20))).unwrap_err();
        assert!(matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut));
    }

    #[test]
    fn round_trip_enforces_pending_event_cap_and_deadline() {
        let (mut conn, mut server) = test_conn();
        conn.set_io_timeout(Duration::from_millis(200));
        let feeder = std::thread::spawn(move || {
            let mut ev = [0u8; 32];
            ev[0] = EVENT_PROPERTY_NOTIFY;
            for _ in 0..=MAX_PENDING_EVENTS {
                if server.write_all(&ev).is_err() {
                    break;
                }
            }
            // Keep socket open briefly so client sees queue overflow instead of EOF.
            std::thread::sleep(Duration::from_millis(50));
        });
        let err = conn.get_geometry(0x100).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        feeder.join().unwrap();
    }
}
