//! Bounded-parallel reachability + exit IP/country/RTT check for batches of
//! proxies, through the entry hop the caller resolved (ADR 0029), reusing
//! [`anclav_net::locate::through_entry`] with a concurrency cap of
//! [`MAX_PARALLEL`] and a per-proxy timeout of [`PROXY_CHECK_TIMEOUT`].

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anclav_app::{AdapterError, BootEntry, ProxyBatchCheck};
use anclav_domain::{Exit, ProxyCheck};
use tokio::sync::{Semaphore, mpsc};

use crate::{ActiveExit, ThroughExit, net_entry, net_exit, start_ssh_exit};

/// Maximum number of proxies checked concurrently in one batch.
pub const MAX_PARALLEL: usize = 8;

/// Longest time allowed for a single proxy's connect + TLS + trace lookup.
pub const PROXY_CHECK_TIMEOUT: Duration = anclav_net::locate::LOCATE_TIMEOUT;

impl ProxyBatchCheck for ThroughExit {
    fn check_many(
        &self,
        entry: &BootEntry,
        proxies: &[(String, Exit)],
        on_result: &mut dyn FnMut(String, ProxyCheck),
    ) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
        check_proxies(entry, proxies, on_result)
    }
}

/// Checks each `(key, exit)` through `entry` in bounded parallel (at most
/// [`MAX_PARALLEL`] in flight), emitting each [`ProxyCheck`] via `on_result` as
/// soon as it finishes, and returns all results in input order. Nothing reaches
/// a proxy from this computer directly while `entry` is a hop.
pub fn check_proxies(
    entry: &BootEntry,
    proxies: &[(String, Exit)],
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
    check_proxies_with(entry, proxies, (anclav_net::ECHO, PROXY_CHECK_TIMEOUT), on_result)
}

fn check_proxies_with(
    entry: &BootEntry,
    proxies: &[(String, Exit)],
    (echo, timeout): (anclav_net::Echo, Duration),
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Result<Vec<(String, ProxyCheck)>, AdapterError> {
    if proxies.is_empty() {
        return Ok(Vec::new());
    }
    let entry = Arc::new(net_entry(entry)?);
    let items: Vec<(String, Exit)> = proxies.to_vec();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let ordered = runtime.block_on(run_batch(entry, items, (echo, timeout), on_result));
    Ok(ordered)
}

async fn open_batch_exit(entry: &anclav_net::Entry, exit: Exit) -> Result<ActiveExit, anclav_net::Why> {
    if let Exit::Ssh(ssh) = exit {
        // The tunnel itself goes from this computer: never while an entry hop is on.
        if !entry.is_direct() {
            return Err(anclav_net::Why::IncompatibleEntry);
        }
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
    entry: Arc<anclav_net::Entry>,
    proxies: Vec<(String, Exit)>,
    (echo, timeout): (anclav_net::Echo, Duration),
    on_result: &mut dyn FnMut(String, ProxyCheck),
) -> Vec<(String, ProxyCheck)> {
    let total = proxies.len();
    let sem = Arc::new(Semaphore::new(MAX_PARALLEL));
    let (tx, mut rx) = mpsc::unbounded_channel::<(usize, String, ProxyCheck)>();

    for (idx, (key, exit)) in proxies.into_iter().enumerate() {
        let sem = Arc::clone(&sem);
        let tx = tx.clone();
        let entry = Arc::clone(&entry);
        tokio::spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else {
                return;
            };
            let check = match open_batch_exit(&entry, exit).await {
                Ok(active) => check_one(&entry, &active.exit, &echo, timeout).await,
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

async fn check_one(
    entry: &anclav_net::Entry,
    exit: &anclav_net::Exit,
    echo: &anclav_net::Echo,
    timeout: Duration,
) -> ProxyCheck {
    let start = Instant::now();
    let res = tokio::time::timeout(timeout, anclav_net::locate::through_entry(entry, exit, echo)).await;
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
    fn batch_allows_a_full_attempt_for_each_ip_provider() {
        use anclav_net::locate::{PROVIDER_TIMEOUT, PROVIDERS};
        let attempts = u32::try_from(PROVIDERS.len()).unwrap();
        assert!(PROXY_CHECK_TIMEOUT >= PROVIDER_TIMEOUT * attempts);
    }

    #[test]
    fn a_socks5h_check_reports_an_auth_method_refusal_before_any_ip_lookup() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut hello = [0; 3];
            socket.read_exact(&mut hello).unwrap();
            assert_eq!(hello, [5, 1, 2]);
            socket.write_all(&[5, 0xff]).unwrap();
        });
        let exit: Exit = format!("socks5h://user:pw@{addr}").parse().unwrap();
        let results = ThroughExit
            .check_many(&BootEntry::Direct, &[("id".into(), exit)], &mut |_, _| {})
            .unwrap();
        assert_eq!(results[0].1.why.as_deref(), Some("proxyAuthUnsupported"));
        server.join().unwrap();
    }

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
            .check_many(&BootEntry::Direct, &batch, &mut |id, check| {
                streamed.push((id, check));
            })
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
        let results = ThroughExit
            .check_many(&BootEntry::Direct, &[], &mut |_, _| called += 1)
            .unwrap();
        assert!(results.is_empty());
        assert_eq!(called, 0);
    }

    /// A listener that counts the connections it gets and drops them.
    fn counting() -> (u16, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = Arc::clone(&hits);
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                drop(conn);
            }
        });
        (port, hits)
    }

    #[test]
    fn a_saved_proxy_is_checked_through_the_entry_hop_never_from_this_computer() {
        use std::sync::atomic::Ordering;

        let (entry_port, entry_hits) = counting();
        let (exit_port, exit_hits) = counting();
        let entry = BootEntry::Socks5(anclav_domain::Proxy::new("127.0.0.1", entry_port, None).unwrap());
        let exit: Exit = format!("socks5://127.0.0.1:{exit_port}").parse().unwrap();
        let results = ThroughExit
            .check_many(&entry, &[("p".to_owned(), exit)], &mut |_, _| {})
            .unwrap();
        assert!(!results[0].1.ok);
        assert!(
            entry_hits.load(Ordering::SeqCst) > 0,
            "the check went to the entry hop"
        );
        assert_eq!(exit_hits.load(Ordering::SeqCst), 0, "never to the proxy directly");
    }

    #[test]
    fn an_ssh_exit_is_not_started_behind_an_entry_hop() {
        let (entry_port, _) = counting();
        let entry = BootEntry::Socks5(anclav_domain::Proxy::new("127.0.0.1", entry_port, None).unwrap());
        let (ssh_port, ssh_hits) = counting();
        let exit = crate::tests::sample_ssh_exit(ssh_port, None);
        let results = ThroughExit
            .check_many(&entry, &[("s".to_owned(), exit)], &mut |_, _| {})
            .unwrap();
        assert!(!results[0].1.ok);
        assert_eq!(results[0].1.why.as_deref(), Some("incompatibleEntry"));
        assert_eq!(ssh_hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    }
}
