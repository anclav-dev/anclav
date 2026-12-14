//! The agents' request journal on the network's side (ADR 0025): connections to
//! the watched model APIs have their TLS ended here, with the machine's own
//! authority, and opened again to the real host; what passes is read as HTTP/1.1
//! and handed to a sink as records. Every other connection is never touched.

mod authority;
mod decode;
mod exchanges;
mod http;
mod learned;
mod relay;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use rustls::{ClientConfig, RootCertStore, ServerConfig};

pub use authority::{Authority, AuthorityError, Leaves};
pub use decode::decode;
pub use http::Head;
use learned::Learned;
pub(crate) use relay::carry;

use crate::exit::{Host, Target};

/// Most of a body read for the journal; the rest passes unread.
pub const BODY_READ: usize = 16 * 1024 * 1024;
/// Most bytes of bodies held at once, read and not yet let go by the journal
/// (all connections together): past it bodies are cut.
pub const BODIES_HELD: usize = 64 * 1024 * 1024;

/// Bytes of bodies an exchange holds, counted against [`BODIES_HELD`] until
/// it is dropped (by the journal, once read).
#[derive(Debug, Default)]
pub struct Held {
    bytes: usize,
    counter: Option<Arc<AtomicUsize>>,
}

impl Held {
    /// Takes up to `want` bytes of the budget `counter` counts; how many it got.
    fn take(&mut self, counter: &Arc<AtomicUsize>, want: usize) -> usize {
        let mut got = 0;
        let _ = counter.fetch_update(Ordering::AcqRel, Ordering::Acquire, |now| {
            got = want.min(BODIES_HELD.saturating_sub(now));
            Some(now + got)
        });
        self.bytes += got;
        if self.counter.is_none() {
            self.counter = Some(Arc::clone(counter));
        }
        got
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(c) = &self.counter {
            c.fetch_sub(self.bytes, Ordering::AcqRel);
        }
    }
}

/// A host the journal watches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    pub host: String,
    pub port: u16,
    /// Its TLS is opened; else it passes, counted only.
    pub open: bool,
}

/// What the journal sees: one per request read, one per connection passed.
#[derive(Debug)]
pub struct Record {
    pub host: String,
    pub at: SystemTime,
    pub duration: Duration,
    pub sent: u64,
    pub received: u64,
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    Exchange(Box<Exchange>),
    /// Passed through unread, and why.
    Passed(Passed),
    /// The tool refused the authority; this host's connections with its hello
    /// pass from now on.
    Refused,
    /// Our own TLS could not verify the host's certificate (a private
    /// endpoint's), in words: its connections pass from now on, the tool
    /// verifying it itself.
    Unverified(String),
    /// Our own TLS to the host failed otherwise (the exit), in words.
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passed {
    /// The host is watched, never opened.
    ByList,
    /// The guest has not said it trusts the authority (yet).
    NotTrusted,
    /// The client offered no HTTP/1.1, or sent no TLS hello we could read.
    Protocol,
    /// This tool refused the authority before (or so many did that the host
    /// passes whole).
    Refused,
    /// Our own TLS could not verify the host before.
    Unverified,
    /// A browser's hello (NSS, as Firefox and Camoufox): it keeps its own
    /// authorities and would refuse ours.
    Browser,
}

/// One request and its answer (if any came), bodies as they came (encoded).
#[derive(Debug, Default)]
pub struct Exchange {
    pub request: Head,
    pub request_body: Vec<u8>,
    pub request_cut: bool,
    pub response: Option<Head>,
    pub response_body: Vec<u8>,
    pub response_cut: bool,
    /// The answer reached its end.
    pub complete: bool,
    /// Its bodies' share of [`BODIES_HELD`], given back when it is dropped.
    pub held: Held,
}

/// Where the records go; called on the network's thread, so it must not block.
pub type RecordSink = Arc<dyn Fn(Record) + Send + Sync>;

/// The journal's settings for one boot of the network.
pub struct Journal {
    authority: Option<Arc<Authority>>,
    hosts: Vec<Watched>,
    trusted: Arc<AtomicBool>,
    sink: RecordSink,
    /// Tools that refused the authority, hosts passed whole.
    learned: Learned,
    /// Bytes of bodies held now, against [`BODIES_HELD`].
    held: Arc<AtomicUsize>,
    server: Option<Arc<ServerConfig>>,
    client: Arc<ClientConfig>,
}

impl std::fmt::Debug for Journal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Journal")
            .field("hosts", &self.hosts)
            .finish_non_exhaustive()
    }
}

/// How one watched connection is carried.
#[derive(Debug, Clone)]
pub(crate) struct Watch {
    journal: Arc<Journal>,
    host: String,
    /// A local route's server: plain HTTP, read as it passes.
    plain: bool,
    open: bool,
}

impl Journal {
    /// `authority`: none to only count the watched hosts. `trusted` turns true
    /// once the guest trusts the authority; nothing is opened before.
    pub fn new(
        authority: Option<Arc<Authority>>,
        hosts: Vec<Watched>,
        trusted: Arc<AtomicBool>,
        sink: RecordSink,
    ) -> Result<Self, rustls::Error> {
        let provider = crate::locate::provider();
        let server = match &authority {
            Some(a) => {
                let mut s = ServerConfig::builder_with_provider(Arc::clone(&provider))
                    .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])?
                    .with_no_client_auth()
                    .with_cert_resolver(Arc::new(Leaves(Arc::clone(a))));
                s.alpn_protocols = vec![b"http/1.1".to_vec()];
                Some(Arc::new(s))
            }
            None => None,
        };
        let client = client(RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        })?;
        Ok(Self {
            authority,
            hosts,
            trusted,
            sink,
            learned: Learned::default(),
            held: Arc::new(AtomicUsize::new(0)),
            server,
            client,
        })
    }

    /// Roots the upstream side trusts instead of Mozilla's (a test's own server).
    pub fn trusting(mut self, roots: RootCertStore) -> Result<Self, rustls::Error> {
        self.client = client(roots)?;
        Ok(self)
    }

    /// Mozilla's roots and the certificates of `pem` (the VM tests' provider).
    pub fn also_trusting(self, pem: &str) -> Result<Self, rustls::Error> {
        use rustls::pki_types::CertificateDer;
        use rustls::pki_types::pem::PemObject;
        let mut roots = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let cert = cert.map_err(|e| rustls::Error::General(e.to_string()))?;
            roots.add(cert)?;
        }
        self.trusting(roots)
    }

    /// How a connection to `target` is carried, if the journal watches it.
    /// `local`: it goes to a local route's server (plain HTTP).
    pub(crate) fn watch(self: &Arc<Self>, target: &Target, local: bool) -> Option<Watch> {
        let Host::Name(name) = &target.host else {
            return None;
        };
        let host = name.to_ascii_lowercase();
        if local {
            return Some(Watch {
                journal: Arc::clone(self),
                host,
                plain: true,
                open: true,
            });
        }
        let w = self
            .hosts
            .iter()
            .find(|w| w.host == host && w.port == target.port)?;
        Some(Watch {
            journal: Arc::clone(self),
            host,
            plain: false,
            open: w.open,
        })
    }

    fn emit(&self, r: Record) {
        (self.sink)(r);
    }

    fn trusted(&self) -> bool {
        self.authority.is_some() && self.trusted.load(Ordering::Acquire)
    }
}

/// Our own TLS to the real host: its certificate checked against `roots`,
/// HTTP/1.1 asked for, as the guest's side was offered.
fn client(roots: RootCertStore) -> Result<Arc<ClientConfig>, rustls::Error> {
    let mut c = ClientConfig::builder_with_provider(crate::locate::provider())
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(c))
}
