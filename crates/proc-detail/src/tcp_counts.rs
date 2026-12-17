//! What a kernel's socket diagnostics answer carries for one connection:
//! its `tcp_info` counters, read by their offsets in `linux/tcp.h` where the
//! kernel's struct reaches them. Used where the kernel's diagnostics exist
//! (and in the tests).

use std::io;

use crate::diag::TcpSocket;

/// Offsets in `struct tcp_info` (`linux/tcp.h`).
const TCPI_BYTES_ACKED: usize = 120;
const TCPI_BYTES_RECEIVED: usize = 128;
const TCPI_SEGS_OUT: usize = 136;
const TCPI_SEGS_IN: usize = 140;
/// `tcpi_bytes_sent` (Linux 4.19+): every byte sent, retransmissions too.
const TCPI_BYTES_SENT: usize = 200;

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// A connection's counters from its kernel's `tcp_info`; `None` when the
/// kernel is too old to keep them. Bytes sent are the acknowledged ones on a
/// kernel before 4.19.
pub fn counters(inode: u64, info: &[u8]) -> Option<TcpSocket> {
    Some(TcpSocket {
        inode,
        sent: u64_at(info, TCPI_BYTES_SENT).or_else(|| u64_at(info, TCPI_BYTES_ACKED))?,
        received: u64_at(info, TCPI_BYTES_RECEIVED)?,
        segs_out: u64::from(u32_at(info, TCPI_SEGS_OUT)?),
        segs_in: u64::from(u32_at(info, TCPI_SEGS_IN)?),
    })
}

/// The connections of one reading, and how many had no counters (their
/// kernel is too old).
#[cfg(target_os = "linux")]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Dump {
    pub sockets: Vec<TcpSocket>,
    pub uncounted: usize,
}

/// The kernel keeps no per-connection counters: the view says so.
pub fn too_old() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "the kernel keeps no TCP byte counters",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(len: usize) -> Vec<u8> {
        let mut i = vec![0u8; len];
        let mut put = |at: usize, v: &[u8]| {
            if at + v.len() <= len {
                i[at..at + v.len()].copy_from_slice(v);
            }
        };
        put(TCPI_BYTES_ACKED, &800u64.to_ne_bytes());
        put(TCPI_BYTES_RECEIVED, &5000u64.to_ne_bytes());
        put(TCPI_SEGS_OUT, &12u32.to_ne_bytes());
        put(TCPI_SEGS_IN, &30u32.to_ne_bytes());
        put(TCPI_BYTES_SENT, &900u64.to_ne_bytes());
        i
    }

    #[test]
    fn each_kernels_tcp_info_gives_what_it_has() {
        let new = counters(1, &info(248)).unwrap();
        assert_eq!(
            (new.sent, new.received, new.segs_out, new.segs_in),
            (900, 5000, 12, 30)
        );
        assert_eq!(
            counters(1, &info(192)).unwrap().sent,
            800,
            "before 4.19: the acknowledged bytes"
        );
        assert!(counters(1, &info(104)).is_none(), "3.10: no counters at all");
    }
}
