//! Where the machine is on the internet: its exit's public address and the
//! country of that address, asked through the exit the network runs with
//! (`Entry -> Exit`), never from the guest and never bypassing the exit.
//!
//! Uses Cloudflare's trace page first and falls back to independent HTTPS
//! providers (`api.country.is`, `ipinfo.io`) when Cloudflare is blocked,
//! unreachable, rate-limited, or returns an unknown country (`loc=XX`). When
//! strict verification is requested (e.g., exit pinning), cross-checks across
//! independent providers over the same `Entry -> Exit` path.

#[path = "locate_parse.rs"]
mod parse;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::crypto::CryptoProvider;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::TlsConnector;

#[cfg(test)]
pub(crate) use parse::answer;
pub use parse::{
    ECHO, ECHO_COUNTRY_IS, ECHO_IPINFO, Echo, EchoFormat, Located, Location, NotFound, PROVIDERS, Verified,
};
pub(crate) use parse::{
    answer_for, build_verified, consistent, is_hop_failure, pair_settled, record_probe, request,
    request_for_host,
};

use crate::Why;
use crate::entry::EntryRuntime;
use crate::exit::{Exit, Host, Target};

pub(crate) const TLS_PORT: u16 = 443;
/// Bounded backoff before retrying a provider that answered HTTP 429 or 5xx.
pub(crate) const TRANSIENT_RETRY_BACKOFF: Duration = Duration::from_millis(200);

/// The longest a lookup takes, the exit's connection included.
pub const LOCATE_TIMEOUT: Duration = Duration::from_secs(15);
/// Per-provider cap so fallback providers still fit inside [`LOCATE_TIMEOUT`].
pub const PROVIDER_TIMEOUT: Duration = Duration::from_secs(5);
/// Per-provider cap over Tor circuits (bootstrap happens once before this timer).
pub const TOR_PROVIDER_TIMEOUT: Duration = Duration::from_secs(20);
/// The most of the answer read: trace and JSON pages are a few hundred bytes.
pub(crate) const ANSWER_MAX: usize = 4096;

pub(crate) static TRUSTED_TLS: OnceLock<Arc<ClientConfig>> = OnceLock::new();

/// The certificates the page's is checked against: Mozilla's, compiled in.
/// Cached process-wide so repeated probes never rebuild the 140-cert root store.
pub(crate) fn trusted() -> Result<Arc<ClientConfig>, rustls::Error> {
    if let Some(cached) = TRUSTED_TLS.get() {
        return Ok(Arc::clone(cached));
    }
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let built = config(roots)?;
    let _ = TRUSTED_TLS.set(Arc::clone(&built));
    Ok(TRUSTED_TLS.get().map_or(built, Arc::clone))
}

/// The ring that boringtun brings already. rustls marks it old for its lack of
/// post-quantum key exchange, which a public page the exit sees anyway does not
/// need; aws-lc-rs would add a C library of megabytes for it (ADR 0004).
#[allow(deprecated, reason = "ring on purpose, see above")]
pub(crate) fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A signing key of `provider`'s library read from `der` where it lies: no
/// copy of the key's bytes is made on the way (the provider's own loader takes
/// an owned copy and drops it unzeroed).
pub(crate) fn ecdsa_key(
    der: &rustls::pki_types::PrivateKeyDer<'_>,
) -> Result<Arc<dyn rustls::sign::SigningKey>, rustls::Error> {
    rustls::crypto::ring::sign::any_ecdsa_type(der)
}

pub(crate) fn config(roots: RootCertStore) -> Result<Arc<ClientConfig>, rustls::Error> {
    let config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

async fn ensure_exit_ready(
    exit: &Exit,
    entry: &EntryRuntime,
    per_timeout: Duration,
) -> Result<Duration, NotFound> {
    if let Exit::Tor(tor) = exit {
        if !entry.is_direct() {
            return Err(Why::IncompatibleEntry.into());
        }
        tor.ensure_bootstrapped().await.map_err(|e| NotFound {
            why: e.why(),
            detail: e.to_string(),
        })?;
        return Ok(per_timeout.max(TOR_PROVIDER_TIMEOUT));
    }
    Ok(per_timeout)
}

/// Asks through a stream exit (the system's, a proxy). When `echo` is [`ECHO`],
/// automatically falls back to independent HTTPS providers on provider errors.
pub async fn through(exit: &Exit, echo: &Echo) -> Location {
    through_via(exit, &EntryRuntime::Direct, echo).await
}

/// Asks through `entry -> exit`, as the profile's own connections would go: a check
/// of an exit never shows it this computer's address while an entry hop is on.
pub async fn through_entry(entry: &crate::Entry, exit: &Exit, echo: &Echo) -> Location {
    through_via(exit, &EntryRuntime::new(entry), echo).await
}

/// Asks through a stream exit (the system's, a proxy), optionally via an entry hop.
pub(crate) async fn through_via(exit: &Exit, entry: &EntryRuntime, echo: &Echo) -> Location {
    let tls = match trusted() {
        Ok(tls) => tls,
        Err(e) => {
            return Err(NotFound {
                why: Why::EchoUntrusted,
                detail: format!("TLS: {e}"),
            });
        }
    };
    let providers = if *echo == ECHO {
        PROVIDERS
    } else {
        std::slice::from_ref(echo)
    };
    through_providers_via(exit, entry, providers, tls, PROVIDER_TIMEOUT).await
}

/// Multi-provider cross-check through a stream exit, strictly via `entry -> exit`.
pub async fn verify(exit: &Exit, providers: &[Echo]) -> Result<Verified, NotFound> {
    verify_default_via(exit, &EntryRuntime::Direct, providers).await
}

pub(crate) async fn verify_default_via(
    exit: &Exit,
    entry: &EntryRuntime,
    providers: &[Echo],
) -> Result<Verified, NotFound> {
    let tls = trusted().map_err(|e| NotFound {
        why: Why::EchoUntrusted,
        detail: format!("TLS: {e}"),
    })?;
    verify_via(exit, entry, providers, tls, PROVIDER_TIMEOUT).await
}

/// Resilient sequential fallback across `providers` through `entry -> exit`.
/// Stops immediately on hop failures; enriches missing country from fallbacks.
pub(crate) async fn through_providers_via(
    exit: &Exit,
    entry: &EntryRuntime,
    providers: &[Echo],
    tls: Arc<ClientConfig>,
    per_timeout: Duration,
) -> Location {
    if matches!(exit, Exit::None) {
        return Err(Why::NoExit.into());
    }
    let per_timeout = ensure_exit_ready(exit, entry, per_timeout).await?;
    let mut partial: Option<Located> = None;
    let mut first_err: Option<NotFound> = None;
    let mut retry: Vec<&Echo> = Vec::new();
    for pass in 0..2 {
        let batch: Vec<&Echo> = if pass == 0 {
            providers.iter().collect()
        } else {
            if retry.is_empty() {
                break;
            }
            tokio::time::sleep(TRANSIENT_RETRY_BACKOFF).await;
            std::mem::take(&mut retry)
        };
        for provider in batch {
            match ask_via_timeout(exit, entry, provider, Arc::clone(&tls), per_timeout).await {
                Ok(loc) if loc.country.is_some() => {
                    if let Some(prev) = partial {
                        return Ok(if consistent(&prev, &loc) {
                            prev.merge_meta(loc)
                        } else {
                            prev
                        });
                    }
                    return Ok(loc);
                }
                Ok(loc) => {
                    if partial.is_none() {
                        partial = Some(loc);
                    }
                }
                Err(nf) => {
                    if is_hop_failure(&nf.why) {
                        return partial.ok_or(nf);
                    }
                    if pass == 0 && nf.is_transient_http() {
                        retry.push(provider);
                    }
                    if first_err.is_none() {
                        first_err = Some(nf);
                    }
                }
            }
        }
    }
    if let Some(loc) = partial {
        return Ok(loc);
    }
    Err(first_err.unwrap_or_else(|| Why::Unreachable.into()))
}

/// Cross-checks up to two independent providers concurrently (consulting a third
/// on IP/country disagreement, missing country, or a provider error, and retrying
/// transient HTTP 429/5xx providers once with bounded backoff), strictly through `entry -> exit`.
pub(crate) async fn verify_via(
    exit: &Exit,
    entry: &EntryRuntime,
    providers: &[Echo],
    tls: Arc<ClientConfig>,
    per_timeout: Duration,
) -> Result<Verified, NotFound> {
    if matches!(exit, Exit::None) {
        return Err(Why::NoExit.into());
    }
    let per_timeout = ensure_exit_ready(exit, entry, per_timeout).await?;
    let mut observations: Vec<Located> = Vec::new();
    let mut first_err: Option<NotFound> = None;
    let mut hop_err: Option<NotFound> = None;
    let mut retry: Vec<&Echo> = Vec::new();

    let rest = match providers {
        [first, second, tail @ ..] => {
            let (r0, r1) = tokio::join!(
                ask_via_timeout(exit, entry, first, Arc::clone(&tls), per_timeout),
                ask_via_timeout(exit, entry, second, Arc::clone(&tls), per_timeout),
            );
            record_probe(
                first,
                r0,
                &mut observations,
                &mut first_err,
                &mut hop_err,
                Some(&mut retry),
            );
            record_probe(
                second,
                r1,
                &mut observations,
                &mut first_err,
                &mut hop_err,
                Some(&mut retry),
            );
            if let Some(nf) = hop_err {
                return if observations.is_empty() {
                    Err(nf)
                } else {
                    Ok(build_verified(observations))
                };
            }
            if pair_settled(&observations) {
                return Ok(build_verified(observations));
            }
            tail
        }
        other => other,
    };

    for provider in rest {
        let res = ask_via_timeout(exit, entry, provider, Arc::clone(&tls), per_timeout).await;
        record_probe(
            provider,
            res,
            &mut observations,
            &mut first_err,
            &mut hop_err,
            Some(&mut retry),
        );
        if let Some(nf) = hop_err {
            return if observations.is_empty() {
                Err(nf)
            } else {
                Ok(build_verified(observations))
            };
        }
        if pair_settled(&observations) || observations.len() >= 3 {
            break;
        }
    }
    if !pair_settled(&observations)
        && (observations.len() < 2 || observations.iter().all(|o| o.country.is_none()))
        && !retry.is_empty()
    {
        tokio::time::sleep(TRANSIENT_RETRY_BACKOFF).await;
        for provider in retry {
            let res = ask_via_timeout(exit, entry, provider, Arc::clone(&tls), per_timeout).await;
            record_probe(
                provider,
                res,
                &mut observations,
                &mut first_err,
                &mut hop_err,
                None,
            );
            if hop_err.is_some() || pair_settled(&observations) || observations.len() >= 3 {
                break;
            }
        }
    }
    if observations.is_empty() {
        return Err(hop_err.or(first_err).unwrap_or_else(|| Why::Unreachable.into()));
    }
    Ok(build_verified(observations))
}

#[cfg(test)]
pub(crate) async fn ask(exit: &Exit, echo: &Echo, tls: Arc<ClientConfig>) -> Location {
    ask_via_timeout(exit, &EntryRuntime::Direct, echo, tls, LOCATE_TIMEOUT).await
}

pub(crate) async fn ask_via_timeout(
    exit: &Exit,
    entry: &EntryRuntime,
    echo: &Echo,
    tls: Arc<ClientConfig>,
    timeout: Duration,
) -> Location {
    let ask = async {
        let target = Target {
            host: Host::Name(echo.host.into()),
            port: TLS_PORT,
        };
        let up = exit.connect_via(entry, &target).await.map_err(|e| NotFound {
            why: e.why(),
            detail: format!("{} to {target}: {e}", exit.label()),
        })?;
        let name = ServerName::try_from(echo.host)
            .map_err(|e| NotFound {
                why: Why::EchoUntrusted,
                detail: format!("{}: {e}", echo.host),
            })?
            .to_owned();
        let mut page = TlsConnector::from(tls)
            .connect(name, up.io)
            .await
            .map_err(|e| NotFound {
                // rustls tells a certificate or protocol it refuses as invalid
                // data; anything else is the connection going away.
                why: if e.kind() == std::io::ErrorKind::InvalidData {
                    Why::EchoUntrusted
                } else {
                    Why::Unreachable
                },
                detail: format!("TLS with {target} through {}: {e}", exit.label()),
            })?;
        let lost = |e: std::io::Error| NotFound {
            why: Why::Unreachable,
            detail: format!("{target} through {}: {e}", exit.label()),
        };
        page.write_all(&request(echo)).await.map_err(lost)?;
        page.flush().await.map_err(lost)?;
        let mut bytes = Vec::new();
        match page.take(ANSWER_MAX as u64).read_to_end(&mut bytes).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && !bytes.is_empty() => {}
            Err(e) => return Err(lost(e)),
        }
        answer_for(&bytes, echo.format)
    };
    match exit {
        Exit::None => Err(Why::NoExit.into()),
        _ => tokio::time::timeout(timeout, ask).await.unwrap_or_else(|_| {
            Err(NotFound {
                why: Why::TimedOut,
                detail: format!("no answer through {} in {timeout:?}", exit.label()),
            })
        }),
    }
}

#[cfg(test)]
#[path = "locate_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "locate_multi_tests.rs"]
mod multi_tests;

#[cfg(test)]
#[path = "locate_resilience_tests.rs"]
mod resilience_tests;
