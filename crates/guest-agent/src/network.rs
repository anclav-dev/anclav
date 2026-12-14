//! The guest's network as any small VM has it: a static address on eth0, a default
//! route, a resolver, and no IPv6 (the host offers none, and a half-working IPv6 only
//! slows programs down).

use std::path::Path;

use anclav_domain::GuestAddressing;
use anyhow::Result;

use crate::system::{cmd, write_if_changed};

const NETWORK_FILE: &str = "/etc/systemd/network/10-eth0.network";
const RESOLV_CONF: &str = "/etc/resolv.conf";
const NO_IPV6_FILE: &str = "/etc/sysctl.d/99-disable-ipv6.conf";
const NO_IPV6: &str = "net.ipv6.conf.all.disable_ipv6 = 1\n\
                       net.ipv6.conf.default.disable_ipv6 = 1\n\
                       net.ipv6.conf.lo.disable_ipv6 = 1\n";

/// The MTU comes from the exit: a tunnel leaves less room per packet.
fn network_file(a: &GuestAddressing) -> String {
    format!(
        "[Match]\nName=eth0\n\n[Link]\nMTUBytes={}\n\n[Network]\nAddress={}/{}\nGateway={}\nDNS={}\n\
         LinkLocalAddressing=no\nIPv6AcceptRA=no\n",
        a.mtu, a.address, a.prefix_len, a.gateway, a.dns
    )
}

/// Writes the configuration; true when anything changed. A provisioning boot is
/// followed by a fresh boot that reads it; see [`apply_now`] for a running guest.
pub fn apply(a: &GuestAddressing) -> Result<bool> {
    if let Some(dir) = Path::new(NETWORK_FILE).parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut changed = write_if_changed(Path::new(NETWORK_FILE), &network_file(a))?;
    changed |= write_if_changed(Path::new(RESOLV_CONF), &format!("nameserver {}\n", a.dns))?;
    changed |= write_if_changed(Path::new(NO_IPV6_FILE), NO_IPV6)?;
    Ok(changed)
}

/// On every normal boot too, so a machine provisioned before (or with other
/// addresses) gets the network the host offers. Runs early in boot: networkd
/// started later reads the files itself; one already running is restarted.
pub fn apply_now(a: &GuestAddressing) -> Result<()> {
    if apply(a)? {
        cmd("sysctl", &["-q", "-p", NO_IPV6_FILE])?;
        cmd(
            "systemctl",
            &["--no-block", "try-restart", "systemd-networkd.service"],
        )?;
    }
    Ok(())
}
