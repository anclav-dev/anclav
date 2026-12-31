//! Why a connection did not go out, or why the exit does not work: a stable code
//! the app words for the person in their language (the connection log's `why`,
//! the status's `exit_why`), and an English text for the log itself.

use std::fmt;
use std::sync::Arc;

use crate::policy::Refusal;

/// Which hop of a chained network path (`Entry -> Exit`) failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hop {
    Entry,
    Exit,
}

impl Hop {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Entry => "entry",
            Self::Exit => "exit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The profile has no exit: nothing leaves.
    NoExit,
    TooManyConnections,
    /// A stream asked of a packet exit (a WireGuard tunnel), which has none.
    PacketExit,
    /// Outside the tunnel's `AllowedIPs`.
    OutsideTunnel,
    /// Never reachable, whatever the exit (a local address or name).
    Policy(Refusal),
    /// A preset's telemetry host; the preset's id.
    BlockedByPreset(Arc<str>),
    /// On the profile's own block list.
    BlockedByList,
    /// The name has no (IPv4) address.
    NoAddress,
    /// The host could not resolve the name.
    ResolveFailed,
    /// The destination did not take the connection.
    Unreachable,
    TimedOut,
    ProxyUnreachable,
    ProxyTimedOut,
    ProxyLoginRefused,
    ProxyAuthUnsupported,
    ProxyWantsLogin,
    /// The proxy refused the destination, or is not a proxy of its kind.
    ProxyFailed,
    /// The entry hop could not be reached.
    EntryUnreachable,
    /// Reaching the entry hop timed out.
    EntryTimedOut,
    /// The entry proxy refused the user name or password.
    EntryLoginRefused,
    /// The entry WireGuard tunnel is down.
    EntryTunnelDown,
    /// The entry SSH tunnel is down.
    EntrySshDown,
    /// The configured entry hop cannot carry this exit kind.
    IncompatibleEntry,
    TunnelSocket,
    EndpointUnresolved,
    EndpointUnreachable,
    /// The tunnel's peer does not answer.
    NoAnswer,
    /// The service that tells the exit's address answered without one.
    EchoUnreadable,
    /// The address service's certificate did not check out: something between
    /// answered in its place.
    EchoUntrusted,
    /// An exit pin is active and awaiting initial or refreshed verification.
    ExitPinPending,
    /// The exit's own public address is not known yet, so a connection that could
    /// reach it from the inside is held back (ADR 0035).
    ExitAddressPending,
    /// The observed exit IP or country does not match the profile's exit pin.
    ExitPinMismatch,
    /// The embedded Tor client failed to bootstrap onto the Tor network.
    TorBootstrapFailed,
    /// The embedded Tor client timed out while bootstrapping.
    TorBootstrapTimedOut,
    /// A configured Tor bridge requires a pluggable transport binary that is not installed.
    TorTransportMissing,
}

impl Why {
    /// The stable code (camelCase, as the page's codes are).
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoExit => "noExit",
            Self::TooManyConnections => "tooManyConnections",
            Self::PacketExit => "packetExit",
            Self::OutsideTunnel => "outsideTunnel",
            Self::Policy(r) => r.code(),
            Self::BlockedByPreset(_) => "blockedByPreset",
            Self::BlockedByList => "blockedByList",
            Self::NoAddress => "noAddress",
            Self::ResolveFailed => "resolveFailed",
            Self::Unreachable => "unreachable",
            Self::TimedOut => "timedOut",
            Self::ProxyUnreachable => "proxyUnreachable",
            Self::ProxyTimedOut => "proxyTimedOut",
            Self::ProxyLoginRefused => "proxyLoginRefused",
            Self::ProxyAuthUnsupported => "proxyAuthUnsupported",
            Self::ProxyWantsLogin => "proxyWantsLogin",
            Self::ProxyFailed => "proxyFailed",
            Self::EntryUnreachable => "entryUnreachable",
            Self::EntryTimedOut => "entryTimedOut",
            Self::EntryLoginRefused => "entryLoginRefused",
            Self::EntryTunnelDown => "entryTunnelDown",
            Self::EntrySshDown => "entrySshDown",
            Self::IncompatibleEntry => "incompatibleEntry",
            Self::TunnelSocket => "tunnelSocket",
            Self::EndpointUnresolved => "endpointUnresolved",
            Self::EndpointUnreachable => "endpointUnreachable",
            Self::NoAnswer => "noAnswer",
            Self::EchoUnreadable => "echoUnreadable",
            Self::EchoUntrusted => "echoUntrusted",
            Self::ExitPinPending => "exitPinPending",
            Self::ExitAddressPending => "exitAddressPending",
            Self::ExitPinMismatch => "exitPinMismatch",
            Self::TorBootstrapFailed => "torBootstrapFailed",
            Self::TorBootstrapTimedOut => "torBootstrapTimedOut",
            Self::TorTransportMissing => "torTransportMissing",
        }
    }

    /// The preset a refusal comes from, if one does.
    pub fn preset(&self) -> Option<&str> {
        match self {
            Self::BlockedByPreset(id) => Some(id),
            _ => None,
        }
    }

    /// Which hop (`Entry` or `Exit`) this failure belongs to, when attributable.
    pub const fn hop(&self) -> Option<Hop> {
        match self {
            Self::EntryUnreachable
            | Self::EntryTimedOut
            | Self::EntryLoginRefused
            | Self::EntryTunnelDown
            | Self::EntrySshDown => Some(Hop::Entry),
            Self::ProxyUnreachable
            | Self::ProxyTimedOut
            | Self::ProxyLoginRefused
            | Self::ProxyAuthUnsupported
            | Self::ProxyWantsLogin
            | Self::ProxyFailed
            | Self::TunnelSocket
            | Self::EndpointUnresolved
            | Self::EndpointUnreachable
            | Self::NoAnswer
            | Self::ExitPinPending
            | Self::ExitAddressPending
            | Self::ExitPinMismatch
            | Self::TorBootstrapFailed
            | Self::TorBootstrapTimedOut
            | Self::TorTransportMissing => Some(Hop::Exit),
            _ => None,
        }
    }
}

/// The log's English.
impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Policy(r) => r.as_str(),
            Self::BlockedByPreset(id) => return write!(f, "blocked by preset {id}"),
            Self::NoExit => "the profile has no exit",
            Self::TooManyConnections => "too many connections",
            Self::PacketExit => "a packet exit carries no streams",
            Self::OutsideTunnel => "outside the tunnel's AllowedIPs",
            Self::BlockedByList => "blocked by the profile's list",
            Self::NoAddress => "the name has no IPv4 address",
            Self::ResolveFailed => "cannot resolve the name",
            Self::Unreachable => "cannot connect",
            Self::TimedOut => "timed out",
            Self::ProxyUnreachable => "cannot reach the proxy",
            Self::ProxyTimedOut => "cannot reach the proxy: timed out",
            Self::ProxyLoginRefused => "the proxy refused the user name or password",
            Self::ProxyAuthUnsupported => "the proxy did not accept password authentication",
            Self::ProxyWantsLogin => "the proxy wants a user name and password",
            Self::ProxyFailed => "the proxy failed",
            Self::EntryUnreachable => "cannot reach the entry hop",
            Self::EntryTimedOut => "cannot reach the entry hop: timed out",
            Self::EntryLoginRefused => "the entry proxy refused the user name or password",
            Self::EntryTunnelDown => "the entry WireGuard tunnel is down",
            Self::EntrySshDown => "the entry SSH tunnel is down",
            Self::IncompatibleEntry => "the entry hop cannot carry this exit",
            Self::TunnelSocket => "cannot open a UDP socket",
            Self::EndpointUnresolved => "the endpoint's name does not resolve",
            Self::EndpointUnreachable => "cannot reach the endpoint",
            Self::NoAnswer => "no answer from the endpoint",
            Self::EchoUnreadable => "the address service gave no address",
            Self::EchoUntrusted => "the address service's certificate did not check out",
            Self::ExitPinPending => "verifying pinned exit",
            Self::ExitAddressPending => "the exit's own address is not known yet",
            Self::ExitPinMismatch => "exit changed",
            Self::TorBootstrapFailed => "cannot connect to the Tor network",
            Self::TorBootstrapTimedOut => "connecting to the Tor network timed out",
            Self::TorTransportMissing => "a Tor bridge transport helper is not installed",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable_and_the_log_reads_english() {
        assert_eq!(Why::NoExit.code(), "noExit");
        assert_eq!(Why::Policy(Refusal::PrivateNetwork).code(), "privateNetwork");
        let preset = Why::BlockedByPreset("claude-code".into());
        assert_eq!(
            (preset.code(), preset.preset()),
            ("blockedByPreset", Some("claude-code"))
        );
        assert_eq!(preset.to_string(), "blocked by preset claude-code");
        assert_eq!(Why::ProxyUnreachable.to_string(), "cannot reach the proxy");
    }
}
