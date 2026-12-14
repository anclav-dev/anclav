//! Synchronous adapter bridging [`anclav_domain::Exit`] + [`anclav_app::BootEntry`]
//! to [`anclav_net::reputation::check_ip_quality`] for both desktop and CLI.

use std::path::Path;

use anclav_app::BootEntry;
use anclav_domain::Exit;
use anclav_net::Why;
pub use anclav_net::reputation::{
    GeoConsistency, IpQualityError, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType,
    ProviderId, ProviderObservation, ProviderStatus, ReputationApiKeys,
};

use crate::{net_entry, net_proxy, net_wireguard};

fn net_exit_any(exit: &Exit, tor_dir: &Path) -> Result<anclav_net::Exit, IpQualityError> {
    match exit {
        Exit::None => Err(IpQualityError::NoExit),
        Exit::System => Ok(anclav_net::Exit::System),
        Exit::Http(p) => Ok(anclav_net::Exit::Http(net_proxy(p).map_err(|e| {
            IpQualityError::ExitUnreachable {
                why: Why::ProxyUnreachable,
                detail: e.to_string(),
            }
        })?)),
        Exit::Socks5(p) => Ok(anclav_net::Exit::Socks5(net_proxy(p).map_err(|e| {
            IpQualityError::ExitUnreachable {
                why: Why::ProxyUnreachable,
                detail: e.to_string(),
            }
        })?)),
        Exit::WireGuard(w) => Ok(anclav_net::Exit::WireGuard(Box::new(net_wireguard(w).map_err(
            |e| IpQualityError::ExitUnreachable {
                why: Why::EndpointUnreachable,
                detail: e.to_string(),
            },
        )?))),
        Exit::Tor(cfg) => Ok(anclav_net::Exit::Tor(anclav_net::TorExit::new(
            anclav_net::TorConfig {
                state_dir: tor_dir.join("state"),
                cache_dir: tor_dir.join("cache"),
                bridges: cfg.bridges.clone(),
            },
        ))),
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
    let net_e = net_entry(entry).map_err(|e| IpQualityError::ExitUnreachable {
        why: Why::EntryUnreachable,
        detail: e.to_string(),
    })?;
    let net_x = net_exit_any(exit, tor_dir)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| IpQualityError::AllProvidersFailed {
            detail: format!("runtime: {e}"),
        })?;
    runtime.block_on(anclav_net::reputation::check_ip_quality(&net_e, &net_x, keys))
}
