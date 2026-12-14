//! Errors and proxy refusal codes returned by exits.

use std::fmt;
use std::io;

use thiserror::Error;

use super::socks5;
use crate::why::{Hop, Why};

/// Why a connection could not be made. Never carries a proxy's password.
#[derive(Debug, Error)]
pub enum ExitError {
    #[error("{0}")]
    Refused(Why),
    #[error("cannot resolve the name: {0}")]
    Resolve(io::Error),
    #[error("cannot connect: {0}")]
    Connect(io::Error),
    #[error("proxy: {0}")]
    Proxy(String),
    /// The proxy took the request and said no to this destination.
    #[error("proxy: {0}")]
    Answered(ProxyAnswer),
    /// The exit itself does not work (the proxy cannot be reached, or refuses
    /// the login): no connection through it can succeed. `detail`: the
    /// system's words, for the log.
    #[error("{why}{}", detail.as_ref().map(|d| format!(": {d}")).unwrap_or_default())]
    Down { why: Why, detail: Option<String> },
    /// The entry hop itself failed or dropped; fail closed with zero direct fallback.
    #[error("{why}{}", detail.as_ref().map(|d| format!(": {d}")).unwrap_or_default())]
    EntryDown { why: Why, detail: Option<String> },
}

impl ExitError {
    /// The exit or entry hop itself failed, not this one destination.
    pub fn exit_down(&self) -> bool {
        matches!(self, Self::Down { .. } | Self::EntryDown { .. })
    }

    /// Which hop (`Entry` or `Exit`) this error belongs to, when attributable.
    pub const fn hop(&self) -> Option<Hop> {
        match self {
            Self::EntryDown { .. } => Some(Hop::Entry),
            Self::Down { .. } | Self::Proxy(_) | Self::Answered(_) => Some(Hop::Exit),
            Self::Refused(why) => why.hop(),
            Self::Resolve(_) | Self::Connect(_) => None,
        }
    }

    /// The code the app words.
    pub fn why(&self) -> Why {
        match self {
            Self::Refused(why) | Self::Down { why, .. } | Self::EntryDown { why, .. } => why.clone(),
            Self::Resolve(_) => Why::ResolveFailed,
            Self::Connect(e) if e.kind() == io::ErrorKind::TimedOut => Why::TimedOut,
            Self::Connect(_) => Why::Unreachable,
            Self::Proxy(_) | Self::Answered(_) => Why::ProxyFailed,
        }
    }

    /// The exit is down for `why`.
    pub(crate) fn down(why: Why) -> Self {
        Self::Down { why, detail: None }
    }

    /// The entry hop is down for `why`.
    pub(crate) fn entry_down(why: Why) -> Self {
        Self::EntryDown { why, detail: None }
    }
}

/// What a proxy answered to a request it refused: its own code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyAnswer {
    /// A SOCKS5 reply code (RFC 1928 §6), never 0.
    Socks5(u8),
    /// An HTTP status to `CONNECT`, never 2xx or 407.
    Http(u16),
}

impl fmt::Display for ProxyAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Socks5(code) => write!(f, "the proxy answered {code} ({})", socks5::reply_text(*code)),
            Self::Http(status) => write!(f, "the proxy answered {status}"),
        }
    }
}

impl From<io::Error> for ExitError {
    fn from(e: io::Error) -> Self {
        Self::Connect(e)
    }
}
