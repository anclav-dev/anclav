//! Synchronous adapter bridging [`anclav_domain::Exit`] + [`anclav_app::BootEntry`]
//! to [`anclav_net::reputation::check_ip_quality`] for both desktop and CLI.

use std::path::Path;

use anclav_app::BootEntry;
use anclav_domain::Exit;
pub use anclav_net::reputation::{
    GeoConsistency, IpQualityError, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType,
    ProviderId, ProviderObservation, ProviderStatus, ReputationApiKeys,
};
use anclav_net::{SshTunnelError, Why};

use crate::{ActiveExit, net_entry, net_proxy, net_wireguard, sanitize_ssh_error, start_ssh_exit};

fn ssh_tunnel_to_quality_error(err: &SshTunnelError) -> IpQualityError {
    let why = match err {
        SshTunnelError::StartupTimeout => Why::ProxyTimedOut,
        _ => Why::ProxyUnreachable,
    };
    IpQualityError::ExitUnreachable {
        why,
        detail: sanitize_ssh_error(err),
    }
}

fn net_exit_any(exit: &Exit, tor_dir: &Path) -> Result<ActiveExit, IpQualityError> {
    match exit {
        Exit::None => Err(IpQualityError::NoExit),
        Exit::System => Ok(ActiveExit::direct(anclav_net::Exit::System)),
        Exit::Http(p) => Ok(ActiveExit::direct(anclav_net::Exit::Http(net_proxy(p).map_err(
            |e| IpQualityError::ExitUnreachable {
                why: Why::ProxyUnreachable,
                detail: e.to_string(),
            },
        )?))),
        Exit::Socks5(p) => Ok(ActiveExit::direct(anclav_net::Exit::Socks5(
            net_proxy(p).map_err(|e| IpQualityError::ExitUnreachable {
                why: Why::ProxyUnreachable,
                detail: e.to_string(),
            })?,
        ))),
        Exit::WireGuard(w) => Ok(ActiveExit::direct(anclav_net::Exit::WireGuard(Box::new(
            net_wireguard(w).map_err(|e| IpQualityError::ExitUnreachable {
                why: Why::EndpointUnreachable,
                detail: e.to_string(),
            })?,
        )))),
        Exit::Tor(cfg) => Ok(ActiveExit::direct(anclav_net::Exit::Tor(
            anclav_net::TorExit::new(anclav_net::TorConfig {
                state_dir: tor_dir.join("state"),
                cache_dir: tor_dir.join("cache"),
                bridges: cfg.bridges.clone(),
            }),
        ))),
        Exit::Ssh(ssh) => start_ssh_exit(ssh).map_err(|e| ssh_tunnel_to_quality_error(&e)),
    }
}

/// Checks exit IP quality strictly through `entry -> exit` without starting any VM.
pub fn check_ip_quality(
    entry: &BootEntry,
    exit: &Exit,
    tor_dir: &Path,
    keys: &ReputationApiKeys,
) -> Result<IpQualityReport, IpQualityError> {
    if matches!(exit, Exit::None) {
        return Err(IpQualityError::NoExit);
    }
    if matches!(exit, Exit::Ssh(_)) && !matches!(entry, BootEntry::Direct) {
        return Err(IpQualityError::ExitUnreachable {
            why: Why::IncompatibleEntry,
            detail: "an entry hop cannot be combined with an SSH exit".to_owned(),
        });
    }
    let net_e = net_entry(entry).map_err(|e| IpQualityError::ExitUnreachable {
        why: Why::EntryUnreachable,
        detail: e.to_string(),
    })?;
    let active = net_exit_any(exit, tor_dir)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| IpQualityError::AllProvidersFailed {
            detail: format!("runtime: {e}"),
        })?;
    runtime.block_on(anclav_net::reputation::check_ip_quality(
        &net_e,
        &active.exit,
        keys,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{ProxyNames, SshExit};

    #[test]
    fn ssh_exit_rejects_non_direct_entry_in_ip_quality() {
        let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let private_key = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
            b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
            QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
            -----END OPENSSH PRIVATE KEY-----\n";
        let ssh = SshExit::new(
            "127.0.0.1",
            22,
            "deploy",
            host_key,
            ProxyNames::Proxy,
            private_key.into(),
            None,
        )
        .unwrap();
        let err = check_ip_quality(
            &BootEntry::Tor {
                port: 9050,
                isolation: None,
            },
            &Exit::Ssh(Box::new(ssh)),
            Path::new("/tmp"),
            &ReputationApiKeys::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            IpQualityError::ExitUnreachable {
                why: Why::IncompatibleEntry,
                ..
            }
        ));
    }

    #[test]
    fn ssh_tunnel_error_maps_timeout_and_unreachable_cleanly() {
        let timeout = ssh_tunnel_to_quality_error(&SshTunnelError::StartupTimeout);
        assert!(matches!(
            timeout,
            IpQualityError::ExitUnreachable {
                why: Why::ProxyTimedOut,
                ..
            }
        ));
        let failed = ssh_tunnel_to_quality_error(&SshTunnelError::StartupFailed(
            "Permission denied (publickey)".into(),
        ));
        assert!(matches!(
            failed,
            IpQualityError::ExitUnreachable {
                why: Why::ProxyUnreachable,
                ref detail
            } if detail.contains("Permission denied")
        ));
    }
}
