//! The guest's TCP connections as the stack tracks them: held back while the exit
//! connects (`pending`, with the SYN), then carried (`live`, with their socket).

use std::collections::HashMap;
use std::net::Ipv4Addr;

use smoltcp::iface::SocketHandle;

use crate::conn::Conn;
use crate::frame::Flow;

/// More open connections than this and new ones are reset. Each takes up to about
/// 0.5 MiB of buffers, so this bounds the network's memory near 256 MiB.
pub const MAX_CONNS: usize = 512;

#[derive(Debug)]
pub struct Live {
    pub handle: SocketHandle,
    pub conn: Conn,
}

#[derive(Debug)]
pub struct Pending {
    pub syn: Vec<u8>,
    pub conn: Conn,
    pub dest: String,
    /// A local route's server it goes to, as the log names it; none: the exit.
    pub route: Option<String>,
}

/// What a SYN means for a flow the table may already know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syn {
    /// A retransmission for a carried connection: the stack answers it.
    Known,
    /// A retransmission while the exit is still connecting.
    Held,
    New,
}

#[derive(Debug, Default)]
pub struct Flows {
    pub live: HashMap<Flow, Live>,
    pub pending: HashMap<Flow, Pending>,
    next_id: u64,
}

impl Flows {
    pub fn syn(&self, flow: Flow) -> Syn {
        if self.live.contains_key(&flow) {
            Syn::Known
        } else if self.pending.contains_key(&flow) {
            Syn::Held
        } else {
            Syn::New
        }
    }

    pub fn full(&self) -> bool {
        self.live.len() + self.pending.len() >= MAX_CONNS
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty() && self.pending.is_empty()
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Whether a connection (carried or being opened) goes to `ip`: a fake address in
    /// use must not be given to another name.
    pub fn uses(&self, ip: Ipv4Addr) -> bool {
        self.live.keys().chain(self.pending.keys()).any(|f| f.dst == ip)
    }
}
