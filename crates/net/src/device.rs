//! The NIC as smoltcp sees it: queues of frames the event loop fills and empties.
//! libkrun's stream backend frames each Ethernet frame with a 4-byte big-endian length.

use std::collections::VecDeque;
use std::io::{self, ErrorKind};
use std::sync::atomic::{AtomicU64, Ordering};

use smoltcp::phy::{self, DeviceCapabilities, Medium};
use smoltcp::time::Instant;
use tokio::net::UnixStream;

/// Read at most this much from the NIC before running the stack once.
pub const READ_BUDGET: usize = 1024 * 1024;
pub const READ_CHUNK: usize = 64 * 1024;
pub const FLUSH_COMPACT_AT: usize = 64 * 1024;

/// The guest's MTU (1500, like any Ethernet) plus the Ethernet header.
pub const MAX_FRAME: usize = 1514;
const LENGTH_PREFIX: usize = 4;
/// A length beyond this means the stream is out of step, not a real frame.
const LONGEST_SANE_FRAME: usize = 65_550;

#[derive(Debug, Default)]
pub struct Queues {
    pub rx: VecDeque<Vec<u8>>,
    pub tx: Vec<Vec<u8>>,
}

pub struct Rx(Vec<u8>);
pub struct Tx<'a>(&'a mut Vec<Vec<u8>>);

impl phy::RxToken for Rx {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, f: F) -> R {
        f(&self.0)
    }
}

impl phy::TxToken for Tx<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        let mut frame = vec![0u8; len];
        let r = f(&mut frame);
        self.0.push(frame);
        r
    }
}

impl phy::Device for Queues {
    type RxToken<'a> = Rx;
    type TxToken<'a> = Tx<'a>;

    fn receive(&mut self, _: Instant) -> Option<(Rx, Tx<'_>)> {
        let frame = self.rx.pop_front()?;
        Some((Rx(frame), Tx(&mut self.tx)))
    }

    fn transmit(&mut self, _: Instant) -> Option<Tx<'_>> {
        Some(Tx(&mut self.tx))
    }

    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = MAX_FRAME;
        caps
    }
}

/// Appends `frame` to `out` with its length prefix.
pub fn encode(frame: &[u8], out: &mut Vec<u8>) {
    let len = u32::try_from(frame.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(frame);
}

/// Takes every complete frame from the front of `buf`, leaving a partial one.
/// `Err` when the stream cannot be a frame stream.
pub fn decode(buf: &mut Vec<u8>, mut each: impl FnMut(&[u8])) -> Result<(), ()> {
    let mut at = 0;
    while buf.len() - at >= LENGTH_PREFIX {
        let mut len = [0u8; LENGTH_PREFIX];
        len.copy_from_slice(&buf[at..at + LENGTH_PREFIX]);
        let len = u32::from_be_bytes(len) as usize;
        if len > LONGEST_SANE_FRAME {
            return Err(());
        }
        let end = at + LENGTH_PREFIX + len;
        if buf.len() < end {
            break;
        }
        each(&buf[at + LENGTH_PREFIX..end]);
        at = end;
    }
    buf.drain(..at);
    Ok(())
}

/// Reads what is there, up to the budget. False at end of stream.
pub fn read_some(nic: &UnixStream, buf: &mut Vec<u8>, live_bytes: &AtomicU64) -> io::Result<bool> {
    while buf.len() < READ_BUDGET {
        let len = buf.len();
        buf.resize(len + READ_CHUNK, 0);
        match nic.try_read(&mut buf[len..]) {
            Ok(0) => {
                buf.truncate(len);
                return Ok(false);
            }
            Ok(n) => {
                buf.truncate(len + n);
                live_bytes.fetch_add(n as u64, Ordering::Relaxed);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                buf.truncate(len);
                break;
            }
            Err(e) => {
                buf.truncate(len);
                return Err(e);
            }
        }
    }
    Ok(true)
}

pub fn flush_with(
    out: &mut Vec<u8>,
    out_at: &mut usize,
    mut write: impl FnMut(&[u8]) -> io::Result<usize>,
) -> io::Result<()> {
    while *out_at < out.len() {
        match write(&out[*out_at..]) {
            Ok(0) => return Err(io::Error::new(ErrorKind::WriteZero, "nic write zero")),
            Ok(n) => *out_at += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) => return Err(e),
        }
    }
    if *out_at == out.len() {
        out.clear();
        *out_at = 0;
    } else if *out_at > 0 && (*out_at >= FLUSH_COMPACT_AT || (*out_at).saturating_mul(2) >= out.len()) {
        out.drain(..*out_at);
        *out_at = 0;
    }
    Ok(())
}

pub fn flush_nic(
    nic: &UnixStream,
    out: &mut Vec<u8>,
    out_at: &mut usize,
    live_bytes: &AtomicU64,
) -> io::Result<()> {
    flush_with(out, out_at, |buf| {
        let n = nic.try_write(buf)?;
        if n > 0 {
            live_bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        Ok(n)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_a_stream_cut_anywhere() {
        let frames: Vec<Vec<u8>> = vec![vec![1; 60], vec![2; 1514], vec![3; 1]];
        let mut stream = Vec::new();
        for f in &frames {
            encode(f, &mut stream);
        }
        for cut in 0..stream.len() {
            let mut got = Vec::new();
            let mut buf = stream[..cut].to_vec();
            decode(&mut buf, |f| got.push(f.to_vec())).unwrap();
            buf.extend_from_slice(&stream[cut..]);
            decode(&mut buf, |f| got.push(f.to_vec())).unwrap();
            assert_eq!(got, frames, "cut at {cut}");
            assert!(buf.is_empty());
        }
    }

    #[test]
    fn an_absurd_length_is_an_error() {
        let mut buf = u32::MAX.to_be_bytes().to_vec();
        assert!(decode(&mut buf, |_| {}).is_err());
    }
}
