//! Bounded-parallel reachability + exit IP/country/RTT check for batches of
//! proxies, reusing [`anclav_net::locate::through`] with a concurrency cap of
//! [`MAX_PARALLEL`] and a per-proxy timeout of [`PROXY_CHECK_TIMEOUT`].

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_app::{AdapterError, ProxyBatchCheck};
use anclav_domain::{Exit, ProxyCheck};
use tokio::sync::{Semaphore, mpsc};

use crate::{ActiveExit, ThroughExit, net_exit, start_ssh_exit};

/// Maximum number of proxies checked concurrently in one batch.
pub const MAX_PARALLEL: usize = 8;

/// Longest time allowed for a single proxy's connect + TLS + trace lookup.
pub const PROXY_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

impl ProxyBatchCheck for ThroughExit {
    fn check_many(
        &self,
        proxies: &[(String, Exit)],
        on_result: &mut dyn FnMut(String, ProxyCheck),
    ) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
        check_proxies_with(proxies, anclav_net::ECHO, PROXY_CHECK_TIMEOUT, on_result)
    }
}

/// Checks each `(key, exit)` in bounded parallel (at most [`MAX_PARALLEL`] in
/// flight), emitting each [`ProxyCheck`] via `on_result` as soon as it finishes,
/// and returns all results in input order.
pub fn check_proxies(
    proxies: &[(String, Exit)],
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
    check_proxies_with(proxies, anclav_net::ECHO, PROXY_CHECK_TIMEOUT, on_result)
}

fn check_proxies_with(
    proxies: &[(String, Exit)],
    echo: anclav_net::Echo,
    timeout: Duration,
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
    if proxies.is_empty() {
        return Ok(Vec::new());
    }
    let items: Vec<(String, Exit)> = proxies.to_vec();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let ordered = runtime.block_on(run_batch(items, echo, timeout, on_result));
    Ok(ordered)
}

async fn open_batch_exit(exit: Exit) -> Result<ActiveExit, anclav_net::Why> {
    if let Exit::Ssh(ssh) = exit {
        return tokio::task::spawn_blocking(move || start_ssh_exit(&ssh))
            .await
            .map_err(|_| anclav_net::Why::ProxyUnreachable)?
            .map_err(|e| match e {
                anclav_net::SshTunnelError::StartupTimeout => anclav_net::Why::ProxyTimedOut,
                _ => anclav_net::Why::ProxyUnreachable,
            });
    }
    net_exit(&exit).map_err(|_| anclav_net::Why::NoExit)
}

async fn run_batch(
    proxies: Vec<(String, Exit)>,
    echo: anclav_net::Echo,
    timeout: Duration,
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Vec<(String, ProxyCheck)> {
    let total = proxies.len();
    let sem = Arc::new(Semaphore::new(MAX_PARALLEL));
    let (tx, mut rx) = mpsc::unbounded_channel::<(usize, String, ProxyCheck)>();

    for (idx, (key, exit)) in proxies.into_iter().enumerate() {
        let sem = Arc::clone(&sem);
        let tx = tx.clone();
        tokio::spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            let check = match open_batch_exit(exit).await {
                Ok(active) => check_one(&active.exit, &echo, timeout).await,
                Err(why) => ProxyCheck {
                    ip: None,
                    country: None,
                    rtt_ms: 0,
                    ok: false,
                    why: Some(why.code().to_owned()),
                    checked_at: unix_now(),
                },
            };
            let _ = tx.send((idx, key, check));
        });
    }
    drop(tx);

    let mut slots: Vec<Option<(String, ProxyCheck)>> = vec![None; total];
    while let Some((idx, key, check)) = rx.recv().await {
        on_result(key.clone(), check.clone());
        slots[idx] = Some((key, check));
    }
    slots.into_iter().flatten().collect()
}

async fn check_one(exit: &anclav_net::Exit, echo: &anclav_net::Echo, timeout: Duration) -> ProxyCheck {
    let start = Instant::now();
    let res = tokio::time::timeout(timeout, anclav_net::locate::through(exit, echo)).await;
    let rtt_ms = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
    let checked_at = unix_now();
    match res {
        Ok(Ok(located)) => ProxyCheck {
            ip: Some(located.ip),
            country: located.country,
            rtt_ms,
            ok: true,
            why: None,
            checked_at,
        },
        Ok(Err(not_found)) => ProxyCheck {
            ip: None,
            country: None,
            rtt_ms,
            ok: false,
            why: Some(not_found.why.code().to_owned()),
            checked_at,
        },
        Err(_) => ProxyCheck {
            ip: None,
            country: None,
            rtt_ms,
            ok: false,
            why: Some(anclav_net::Why::TimedOut.code().to_owned()),
            checked_at,
        },
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreachable_proxies_emit_progress_and_never_leak_passwords() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let exit: Exit = format!("socks5://alice:s3cretpw@127.0.0.1:{port}")
            .parse()
            .unwrap();
        let batch = vec![("p1".to_owned(), exit.clone()), ("p2".to_owned(), exit)];
        let mut streamed = Vec::new();
        let results = ThroughExit
            .check_many(&batch, &mut |id, check| streamed.push((id, check)))
            .unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(streamed.len(), 2);
        for (_, check) in results {
            assert!(!check.ok);
            assert!(check.ip.is_none());
            assert_eq!(check.why.as_deref(), Some("proxyUnreachable"));
            assert!(!format!("{check:?}").contains("s3cretpw"));
        }
    }

    #[test]
    fn empty_batch_returns_immediately() {
        let mut called = 0;
        let results = ThroughExit.check_many(&[], &mut |_, _| called += 1).unwrap();
        assert!(results.is_empty());
        assert_eq!(called, 0);
    }
}
