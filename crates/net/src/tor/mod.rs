//! Embedded Tor network exit (`arti-client`): fail-closed, per-profile isolated
//! Tor client with `.onion` v3 support, optional pluggable-transport bridges,
//! and live circuit rotation (`new_circuit`) via `IsolationToken`.

mod bridges;

use std::fmt;
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::{Arc, Once, RwLock};
use std::time::Duration;

use arti_client::{ErrorKind as ArtiErrorKind, HasKind, IsolationToken, StreamPrefs, TorClient};
use tokio::sync::OnceCell;
use tor_rtcompat::PreferredRuntime;

use crate::exit::{ExitError, Host, Target, Upstream};
use crate::policy::{self, Refusal};
use crate::why::Why;

pub use bridges::TorError;

/// Maximum time allowed for initial Tor directory consensus & guard bootstrap.
pub const TOR_BOOTSTRAP_TIMEOUT: Duration = Duration::from_secs(90);
/// Maximum time allowed to open one TCP stream over an established Tor client.
pub const TOR_CONNECT_TIMEOUT: Duration = Duration::from_secs(45);

static RUSTLS_PROVIDER: Once = Once::new();

/// Ensures rustls has the `ring` crypto provider installed once per process,
/// which `tor-rtcompat`'s rustls TLS backend requires before creating a client.
#[allow(deprecated, reason = "ring on purpose; matches locate.rs ADR 0004")]
fn ensure_rustls_provider() {
    RUSTLS_PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Per-profile embedded Tor exit configuration.
/// `state_dir` and `cache_dir` MUST be unique to one profile (never shared).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorConfig {
    pub state_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bridges: Vec<String>,
}

struct TorInner {
    cfg: TorConfig,
    client: OnceCell<Arc<TorClient<PreferredRuntime>>>,
    isolation: RwLock<IsolationToken>,
}

/// Handle to a profile's isolated embedded Tor client. Cheaply cloneable; all
/// clones share the same bootstrapped `TorClient` and live `IsolationToken`.
#[derive(Clone)]
pub struct TorExit {
    inner: Arc<TorInner>,
}

impl fmt::Debug for TorExit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TorExit")
            .field("state_dir", &self.inner.cfg.state_dir)
            .field("bridges", &self.inner.cfg.bridges.len())
            .finish_non_exhaustive()
    }
}

impl PartialEq for TorExit {
    fn eq(&self, other: &Self) -> bool {
        self.inner.cfg == other.inner.cfg
    }
}

impl Eq for TorExit {}

impl TorExit {
    /// Creates an unbootstrapped Tor exit handle for one profile.
    pub fn new(cfg: TorConfig) -> Self {
        Self {
            inner: Arc::new(TorInner {
                cfg,
                client: OnceCell::new(),
                isolation: RwLock::new(IsolationToken::new()),
            }),
        }
    }

    pub fn label(&self) -> String {
        if self.inner.cfg.bridges.is_empty() {
            "tor".to_owned()
        } else {
            let n = self.inner.cfg.bridges.len();
            let noun = if n == 1 { "bridge" } else { "bridges" };
            format!("tor ({n} {noun})")
        }
    }

    /// Rotates the active circuit isolation token immediately so all new TCP
    /// connections and exit-address checks use a fresh Tor exit circuit and IP.
    pub fn new_circuit(&self) {
        let mut guard = self
            .inner
            .isolation
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = IsolationToken::new();
    }

    /// Returns the bootstrapped `TorClient`, bootstrapping once on demand.
    /// Concurrent callers share the same bootstrap future; failures leave the
    /// cell empty so a subsequent probe or connection can retry.
    pub(crate) async fn ensure_bootstrapped(&self) -> Result<Arc<TorClient<PreferredRuntime>>, ExitError> {
        self.inner
            .client
            .get_or_try_init(|| async {
                ensure_rustls_provider();
                let tor_cfg = bridges::build_client_config(
                    &self.inner.cfg.state_dir,
                    &self.inner.cfg.cache_dir,
                    &self.inner.cfg.bridges,
                )
                .map_err(map_tor_error)?;
                let client =
                    tokio::time::timeout(TOR_BOOTSTRAP_TIMEOUT, TorClient::create_bootstrapped(tor_cfg))
                        .await
                        .map_err(|_| ExitError::Down {
                            why: Why::TorBootstrapTimedOut,
                            detail: Some(format!("no consensus in {TOR_BOOTSTRAP_TIMEOUT:?}")),
                        })?
                        .map_err(|e| ExitError::Down {
                            why: Why::TorBootstrapFailed,
                            detail: Some(e.to_string()),
                        })?;
                Ok(client)
            })
            .await
            .map(Arc::clone)
    }

    /// Probes the Tor exit by ensuring the embedded client is bootstrapped.
    pub(crate) async fn probe(&self) -> Result<(), ExitError> {
        let _ = self.ensure_bootstrapped().await?;
        Ok(())
    }

    /// Connects to `target` strictly over the profile's isolated Tor client.
    /// Hostnames (including `.onion` v3) are passed directly to Arti so DNS
    /// resolution happens 100% inside Tor and never touches the host resolver.
    pub(crate) async fn connect(&self, target: &Target) -> Result<Upstream, ExitError> {
        let host_str = match &target.host {
            Host::Ip(ip) => {
                if let Some(why) = policy::check_v4(*ip) {
                    return Err(ExitError::Refused(Why::Policy(why)));
                }
                ip.to_string()
            }
            Host::Name(name) => {
                if policy::is_onion_name(name) {
                    if !policy::is_valid_onion_v3(name) {
                        return Err(ExitError::Refused(Why::Policy(Refusal::BadName)));
                    }
                } else if let Some(why) = policy::check_name_for_exit(name, true) {
                    return Err(ExitError::Refused(Why::Policy(why)));
                }
                name.clone()
            }
        };

        let client = self.ensure_bootstrapped().await?;
        let token = *self
            .inner
            .isolation
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut prefs = StreamPrefs::new();
        prefs.set_isolation(token);

        let stream = tokio::time::timeout(
            TOR_CONNECT_TIMEOUT,
            client.connect_with_prefs((host_str.as_str(), target.port), &prefs),
        )
        .await
        .map_err(|_| ExitError::Connect(io::Error::new(ErrorKind::TimedOut, "Tor stream timed out")))?
        .map_err(|e| map_arti_connect_error(&e))?;

        Ok(Upstream {
            io: Box::new(stream),
            socket: None,
        })
    }
}

fn map_tor_error(err: TorError) -> ExitError {
    match err {
        TorError::MissingTransport { .. } => ExitError::Down {
            why: Why::TorTransportMissing,
            detail: Some(err.to_string()),
        },
        TorError::BootstrapTimedOut => ExitError::Down {
            why: Why::TorBootstrapTimedOut,
            detail: Some(err.to_string()),
        },
        other => ExitError::Down {
            why: Why::TorBootstrapFailed,
            detail: Some(other.to_string()),
        },
    }
}

fn map_arti_connect_error(err: &arti_client::Error) -> ExitError {
    let detail = err.to_string();
    match err.kind() {
        ArtiErrorKind::RemoteHostNotFound => ExitError::Resolve(io::Error::new(ErrorKind::NotFound, detail)),
        ArtiErrorKind::RemoteConnectionRefused | ArtiErrorKind::ExitPolicyRejected => {
            ExitError::Connect(io::Error::new(ErrorKind::ConnectionRefused, detail))
        }
        ArtiErrorKind::RemoteNetworkTimeout | ArtiErrorKind::TorNetworkTimeout => {
            ExitError::Connect(io::Error::new(ErrorKind::TimedOut, detail))
        }
        ArtiErrorKind::BootstrapRequired
        | ArtiErrorKind::TorAccessFailed
        | ArtiErrorKind::LocalNetworkError
        | ArtiErrorKind::ClockSkew => ExitError::Down {
            why: Why::TorBootstrapFailed,
            detail: Some(detail),
        },
        _ => ExitError::Connect(io::Error::other(detail)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn new_circuit_rotates_isolation_token_across_clones() {
        let tmp = tempfile::tempdir().unwrap();
        let tor = TorExit::new(TorConfig {
            state_dir: tmp.path().join("state"),
            cache_dir: tmp.path().join("cache"),
            bridges: Vec::new(),
        });
        let clone = tor.clone();
        let before = *tor.inner.isolation.read().unwrap();
        clone.new_circuit();
        let after = *tor.inner.isolation.read().unwrap();
        assert_ne!(before, after);
        assert_eq!(tor.label(), "tor");
    }

    #[tokio::test]
    async fn private_ip_and_invalid_onion_are_refused_before_bootstrapping() {
        let tmp = tempfile::tempdir().unwrap();
        let tor = TorExit::new(TorConfig {
            state_dir: tmp.path().join("state"),
            cache_dir: tmp.path().join("cache"),
            bridges: Vec::new(),
        });
        let private = Target {
            host: Host::Ip(Ipv4Addr::LOCALHOST),
            port: 80,
        };
        assert!(matches!(
            tor.connect(&private).await,
            Err(ExitError::Refused(Why::Policy(Refusal::Loopback)))
        ));
        let bad_onion = Target {
            host: Host::Name("invalid.onion".into()),
            port: 80,
        };
        assert!(matches!(
            tor.connect(&bad_onion).await,
            Err(ExitError::Refused(Why::Policy(Refusal::BadName)))
        ));
    }
}
