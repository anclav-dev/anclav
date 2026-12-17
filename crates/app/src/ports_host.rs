//! Ports for this host (its limits and leak-check markers) and exit reachability.

use anclav_domain::{Exit, Reached, ResourceLimits};

use crate::entry::BootEntry;
use crate::ports::PortResult;

pub trait HostInfo {
    fn limits(&self) -> ResourceLimits;
    /// The person's login name on this computer, which a drawn device's user
    /// never is (empty when unknown).
    fn login_name(&self) -> String;
}

/// What a value of the host is, for the check's report.
/// These values stay on the host: they are compared here, never sent in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostValue {
    Name,
    User,
    Home,
    Cpu,
    /// The maker's name ("Apple").
    Maker,
    /// The VM library's name ("krun").
    Hypervisor,
    Serial,
    DnsServer,
    Gateway,
    Mac,
    Ip,
}

impl HostValue {
    /// In the command line's words.
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "host name",
            Self::User => "host user",
            Self::Home => "host home",
            Self::Cpu => "host CPU",
            Self::Maker => "Apple",
            Self::Hypervisor => "libkrun",
            Self::Serial => "host serial",
            Self::DnsServer => "host DNS server",
            Self::Gateway => "host gateway",
            Self::Mac => "host MAC",
            Self::Ip => "host IP",
        }
    }
}

pub trait HostFacts {
    /// Values of this host that must never show inside a guest, each with what it is.
    fn markers(&self) -> Vec<(HostValue, String)>;
    /// The size of the host's root filesystem in bytes, if known.
    fn root_disk_bytes(&self) -> Option<u64>;
}

/// Asks an exit whether it lets connections through to hosts (ADR 0022): only
/// the exit's own handshake for each, nothing sent to the host.
pub trait ExitReachability {
    /// How each of `hosts` (name, port) came out through `entry -> exit`, in their order.
    fn reach(&self, entry: &BootEntry, exit: &Exit, hosts: &[(String, u16)]) -> PortResult<Vec<Reached>>;
}
