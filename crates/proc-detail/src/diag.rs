//! The machine's TCP connections with their counters, from the kernel's
//! socket diagnostics (`NETLINK_SOCK_DIAG`, `inet_diag` with `tcp_info`):
//! one dump per address family, the messages framed and parsed by
//! rust-netlink's packet crates. `tcp_info` grew with the kernel, so its
//! counters are read by their offsets in `linux/tcp.h`, each only when the
//! kernel's struct reaches it (bytes and segments since Linux 4.2; on an older
//! kernel the view says so). `/proc/net/tcp` has no byte counters; UDP sockets
//! have none in the kernel at all.

use std::io;

/// One TCP connection's counters and the inode that ties it to a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcpSocket {
    pub inode: u64,
    pub sent: u64,
    pub received: u64,
    pub segs_out: u64,
    pub segs_in: u64,
}

/// Where the TCP connections come from (the kernel, or a test's list).
pub trait SocketSource: Send {
    fn tcp(&mut self) -> io::Result<Vec<TcpSocket>>;

    /// No connections are asked for a while (the network view is not shown):
    /// what is held for them may go.
    fn rest(&mut self) {}
}

#[cfg(any(target_os = "linux", test))]
pub use crate::tcp_counts::too_old;
#[cfg(target_os = "linux")]
pub use crate::tcp_counts::{Dump, counters};

#[cfg(target_os = "linux")]
pub use linux::Kernel;

#[cfg(target_os = "linux")]
mod linux {
    use std::io;
    use std::os::fd::OwnedFd;
    use std::time::Duration;

    use netlink_packet_core::{NLM_F_DUMP, NLM_F_REQUEST, NetlinkHeader, NetlinkMessage, NetlinkPayload};
    use netlink_packet_sock_diag::SockDiagMessage;
    use netlink_packet_sock_diag::constants::{AF_INET, AF_INET6, IPPROTO_TCP};
    use netlink_packet_sock_diag::inet::nlas::Nla;
    use netlink_packet_sock_diag::inet::{ExtensionFlags, InetRequest, InetResponse, SocketId, StateFlags};
    use rustix::net::netlink::{self, SocketAddrNetlink};
    use rustix::net::sockopt::Timeout;
    use rustix::net::{AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType};

    use super::{Dump, SocketSource, TcpSocket, counters, too_old};

    /// An answer never takes longer than this; the sample goes on without it.
    const WAIT: Duration = Duration::from_millis(500);
    /// `struct nlmsghdr`.
    const NLMSG_HEADER: usize = 16;
    const DATAGRAM: usize = 64 * 1024;

    /// The kernel's socket diagnostics, one socket kept while the processes
    /// are watched.
    #[derive(Debug)]
    pub struct Netlink {
        fd: OwnedFd,
        seq: u32,
        buffer: Vec<u8>,
    }

    fn bad(e: impl std::fmt::Display) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, e.to_string())
    }

    /// The dump request for the TCP sockets of `family`, with their
    /// `tcp_info`; listening sockets carry no traffic and are left out.
    pub(super) fn request(family: u8, seq: u32) -> Vec<u8> {
        let mut header = NetlinkHeader::default();
        header.flags = NLM_F_REQUEST | NLM_F_DUMP;
        header.sequence_number = seq;
        let socket_id = if family == AF_INET6 {
            SocketId::new_v6()
        } else {
            SocketId::new_v4()
        };
        let ask = SockDiagMessage::InetRequest(InetRequest {
            family,
            protocol: IPPROTO_TCP,
            extensions: ExtensionFlags::INFO,
            states: StateFlags::all().difference(StateFlags::LISTEN),
            socket_id,
        });
        let mut message = NetlinkMessage::new(header, NetlinkPayload::from(ask));
        message.finalize();
        let mut bytes = vec![0; message.buffer_len()];
        message.serialize(&mut bytes);
        bytes
    }

    /// What one answer message adds: a socket with its counters, or one
    /// the kernel keeps none for. One without an inode (in `TIME_WAIT`, no
    /// process holds it) is left out.
    pub(super) fn socket(answer: &InetResponse, into: &mut Dump) {
        let inode = u64::from(answer.header.inode);
        if inode == 0 {
            return;
        }
        let tcp = answer.nlas.iter().find_map(|nla| match nla {
            Nla::TcpInfo(bytes) => Some(bytes.as_slice()),
            _ => None,
        });
        match tcp.and_then(|bytes| counters(inode, bytes)) {
            Some(s) => into.sockets.push(s),
            None => into.uncounted += 1,
        }
    }

    /// The sockets of one datagram of the answer to request `seq`, and
    /// whether that dump ended. A message that does not decode is stepped
    /// over by its length; one of another request (the tail of an earlier,
    /// cut dump) is left out.
    pub(super) fn parse(datagram: &[u8], seq: u32, into: &mut Dump) -> io::Result<bool> {
        let mut at = 0;
        while let Some(len) = datagram
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_ne_bytes)
        {
            let len = usize::try_from(len).map_err(bad)?;
            if len < NLMSG_HEADER || len > datagram.len().saturating_sub(at) {
                break;
            }
            if let Ok(message) = NetlinkMessage::<SockDiagMessage>::deserialize(&datagram[at..at + len])
                && message.header.sequence_number == seq
            {
                match message.payload {
                    NetlinkPayload::InnerMessage(SockDiagMessage::InetResponse(answer)) => {
                        socket(&answer, into);
                    }
                    NetlinkPayload::Done(_) => return Ok(true),
                    NetlinkPayload::Error(e) => return Err(bad(e)),
                    _ => {}
                }
            }
            at = at.saturating_add(len.next_multiple_of(4));
        }
        Ok(false)
    }

    impl Netlink {
        pub fn open() -> io::Result<Self> {
            let fd = rustix::net::socket_with(
                AddressFamily::NETLINK,
                SocketType::DGRAM,
                SocketFlags::CLOEXEC,
                Some(netlink::SOCK_DIAG),
            )?;
            rustix::net::sockopt::set_socket_timeout(&fd, Timeout::Recv, Some(WAIT))?;
            Ok(Self {
                fd,
                seq: 0,
                buffer: vec![0; DATAGRAM],
            })
        }

        fn dump(&mut self, family: u8, into: &mut Dump) -> io::Result<()> {
            self.seq = self.seq.wrapping_add(1);
            let kernel = SocketAddrNetlink::new(0, 0);
            rustix::net::sendto(&self.fd, &request(family, self.seq), SendFlags::empty(), &kernel)?;
            loop {
                let (_, got) = rustix::net::recv(&self.fd, &mut self.buffer[..], RecvFlags::empty())?;
                let got = got.min(self.buffer.len());
                if parse(&self.buffer[..got], self.seq, into)? {
                    return Ok(());
                }
            }
        }
    }

    /// The kernel's diagnostics with their socket open only while asked:
    /// opened at the first ask, closed when the asking rests.
    #[derive(Debug, Default)]
    pub struct Kernel(Option<Netlink>);

    impl SocketSource for Kernel {
        /// A reading that failed leaves no half-read answer behind: the
        /// socket goes and the next reading opens a new one.
        fn tcp(&mut self) -> io::Result<Vec<TcpSocket>> {
            let mut open = match self.0.take() {
                Some(n) => n,
                None => Netlink::open()?,
            };
            let read = open.tcp()?;
            self.0 = Some(open);
            Ok(read)
        }

        fn rest(&mut self) {
            self.0 = None;
        }
    }

    impl SocketSource for Netlink {
        fn tcp(&mut self) -> io::Result<Vec<TcpSocket>> {
            let mut all = Dump::default();
            self.dump(AF_INET, &mut all)?;
            // A machine without IPv6 answers its dump with an error: its IPv4 stands.
            let _ = self.dump(AF_INET6, &mut all);
            if all.sockets.is_empty() && all.uncounted > 0 {
                return Err(too_old());
            }
            Ok(all.sockets)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_request_asks_a_dump_of_tcp_sockets_with_their_counters() {
            let r = request(AF_INET6, 7);
            let word = |at: usize| u32::from_ne_bytes(r[at..at + 4].try_into().unwrap());
            let half = |at: usize| u16::from_ne_bytes(r[at..at + 2].try_into().unwrap());
            // nlmsghdr, then inet_diag_req_v2: family, protocol, extensions, pad, states.
            assert_eq!(usize::try_from(word(0)).unwrap(), r.len());
            assert_eq!(half(4), 20, "SOCK_DIAG_BY_FAMILY");
            assert_eq!(half(6), NLM_F_REQUEST | NLM_F_DUMP);
            assert_eq!(word(8), 7);
            assert_eq!(&r[16..19], &[AF_INET6, IPPROTO_TCP, ExtensionFlags::INFO.bits()]);
            let states = StateFlags::from_bits_truncate(word(20));
            assert!(!states.contains(StateFlags::LISTEN) && states.contains(StateFlags::ESTABLISHED));
        }

        /// One answer message of request `seq`: a socket with `info` as its
        /// `tcp_info`, as the kernel lays it out.
        fn answer(seq: u32, inode: u32, info: &[u8]) -> Vec<u8> {
            let mut body = vec![0u8; 72];
            body[0] = AF_INET;
            body[68..72].copy_from_slice(&inode.to_ne_bytes());
            body.extend_from_slice(&u16::try_from(info.len() + 4).unwrap().to_ne_bytes());
            body.extend_from_slice(&2u16.to_ne_bytes());
            body.extend_from_slice(info);
            body.resize(body.len().next_multiple_of(4), 0);
            framed(20, seq, &body)
        }

        fn framed(kind: u16, seq: u32, body: &[u8]) -> Vec<u8> {
            let mut m = Vec::new();
            m.extend_from_slice(&u32::try_from(NLMSG_HEADER + body.len()).unwrap().to_ne_bytes());
            m.extend_from_slice(&kind.to_ne_bytes());
            m.extend_from_slice(&0u16.to_ne_bytes());
            m.extend_from_slice(&seq.to_ne_bytes());
            m.extend_from_slice(&0u32.to_ne_bytes());
            m.extend_from_slice(body);
            m
        }

        fn info(len: usize, received: u64) -> Vec<u8> {
            let mut i = vec![0u8; len];
            if len >= 136 {
                i[128..136].copy_from_slice(&received.to_ne_bytes());
            }
            i
        }

        #[test]
        fn a_stale_or_broken_message_is_stepped_over_and_an_old_kernels_socket_is_counted_apart() {
            let mut d = answer(6, 40, &info(232, 999)); // the tail of an earlier, cut dump
            d.extend(answer(7, 41, &info(232, 5)));
            let mut broken = answer(7, 42, &info(232, 1));
            broken[16 + 72..16 + 74].copy_from_slice(&u16::MAX.to_ne_bytes()); // an attribute longer than its message
            d.extend(broken);
            d.extend(answer(7, 43, &info(104, 0))); // Linux 3.10: no byte counters
            d.extend(framed(3, 7, &[0; 4]));
            let mut dump = Dump::default();
            assert!(parse(&d, 7, &mut dump).unwrap(), "the dump ended");
            assert_eq!(
                dump.sockets
                    .iter()
                    .map(|s| (s.inode, s.received))
                    .collect::<Vec<_>>(),
                [(41, 5)]
            );
            assert_eq!(dump.uncounted, 1);
        }

        /// The kernel's own answer about a connection made here: its counters
        /// grow with what went through it.
        #[test]
        fn a_real_connection_is_found_with_its_counters() {
            use std::io::{Read, Write};
            use std::os::unix::fs::MetadataExt;
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (mut server, _) = listener.accept().unwrap();
            client.write_all(&[7; 5000]).unwrap();
            let mut got = vec![0; 5000];
            server.read_exact(&mut got).unwrap();
            let Ok(mut diag) = Netlink::open() else {
                return; // no socket diagnostics where this runs (a container without them)
            };
            let fd = std::path::Path::new("/proc/self/fd");
            let inode_of = |s: &std::net::TcpStream| {
                use std::os::fd::AsRawFd;
                std::fs::metadata(fd.join(s.as_raw_fd().to_string()))
                    .unwrap()
                    .ino()
            };
            let all = diag.tcp().unwrap();
            let mine = all.iter().find(|s| s.inode == inode_of(&client)).unwrap();
            assert!(mine.sent >= 5000 && mine.segs_out >= 1, "{mine:?}");
            let theirs = all.iter().find(|s| s.inode == inode_of(&server)).unwrap();
            assert!(theirs.received >= 5000, "{theirs:?}");
        }
    }
}
