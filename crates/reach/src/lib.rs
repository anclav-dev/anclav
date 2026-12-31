//! `ExitReachability` over the exits' own clients (`anclav_net::reach`, ADR
//! 0021): each host asked of the exit from this computer, as the machine's
//! network asks it for a guest connection (the VMM is a process of this
//! computer too), so a stopped machine's saved exit is asked the same way. The
//! exit's secrets come in memory from the caller and go nowhere else.

mod batch;
mod local_detect;
mod probe;
pub mod reputation;

pub use batch::{MAX_PARALLEL, PROXY_CHECK_TIMEOUT, check_proxies};
pub use local_detect::{
    DetectedLocalProxy, LOCAL_PROXY_TARGETS, detect_local_proxies, detect_local_proxies_on,
};
pub use probe::probe_proxy_protocol;
pub use reputation::{
    GeoConsistency, IpQualityError, IpQualityFlags, IpQualityReport, IpQualityVerdict, NetworkType,
    ProviderId, ProviderObservation, ProviderStatus, ReputationApiKeys, check_ip_quality,
};

use std::fs::{self, Permissions};
use std::net::Ipv4Addr;
use std::os::unix::fs::PermissionsExt as _;

use anclav_app::{AdapterError, BootEntry, ExitReachability};
use anclav_domain::{Credentials, Exit, HostOutcome, Proxy, ProxyNames, Reached, SshExit, WireGuard};
use anclav_net::{Host, SshTunnel, SshTunnelConfig, SshTunnelError, Target};
use zeroize::Zeroizing;

/// Holds an `anclav_net::Exit` alongside any ephemeral host-side `SshTunnel`
/// (and its private `0o700` `TempDir`). Field order ensures `_tunnel` stops
/// and unlinks its subdirectory before `_work_dir` removes the parent temp dir.
pub(crate) struct ActiveExit {
    pub(crate) exit: anclav_net::Exit,
    _tunnel: Option<SshTunnel>,
    _work_dir: Option<tempfile::TempDir>,
}

impl ActiveExit {
    pub(crate) const fn direct(exit: anclav_net::Exit) -> Self {
        Self {
            exit,
            _tunnel: None,
            _work_dir: None,
        }
    }
}

/// Formats an [`SshTunnelError`] concisely without leaking control bytes or key material.
pub(crate) fn sanitize_ssh_error(err: &SshTunnelError) -> String {
    let raw = err.to_string();
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .take(300)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() || trimmed.contains("PRIVATE KEY") {
        "SSH tunnel failed to start".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Starts an ephemeral host-side `SshTunnel` in a private `0o700` `TempDir`
/// and wraps its private `SOCKS5` socket as an `anclav_net::Exit::Ssh`.
pub(crate) fn start_ssh_exit(ssh: &SshExit) -> Result<ActiveExit, SshTunnelError> {
    if ssh.server.is_some() {
        return Err(SshTunnelError::InvalidConfig(
            "SSH exit to a kept server cannot be dialed directly from this host".to_owned(),
        ));
    }
    let tmp = tempfile::Builder::new().prefix("anclav-ssh-reach-").tempdir()?;
    fs::set_permissions(tmp.path(), Permissions::from_mode(0o700))?;
    let cfg = SshTunnelConfig {
        jump: ssh.jump.clone(),
        host: ssh.host.clone(),
        port: ssh.port,
        user: ssh.user.clone(),
        known_hosts_line: ssh.known_hosts_line(),
        private_key: Zeroizing::new(ssh.private_key.clone()),
        passphrase: ssh.passphrase.clone().map(Zeroizing::new),
        // An exit to a kept server is checked through its running machine,
        // never here (ADR 0034): this one goes to its server directly.
        route: None,
    };
    let tunnel = SshTunnel::start(tmp.path(), &cfg, None)?;
    let names = match ssh.names {
        ProxyNames::Proxy => anclav_net::Names::Proxy,
        ProxyNames::Host => anclav_net::Names::Host,
    };
    Ok(ActiveExit {
        exit: anclav_net::Exit::Ssh(anclav_net::SshSocks::new(tunnel.socket().to_owned(), names)),
        _tunnel: Some(tunnel),
        _work_dir: Some(tmp),
    })
}

/// Asks through a fresh runtime of its own per check: a check is rare (a save,
/// a start, the person's ask) and holds nothing between.
#[derive(Debug, Default, Clone, Copy)]
pub struct ThroughExit;

impl ExitReachability for ThroughExit {
    fn reach(
        &self,
        entry: &BootEntry,
        exit: &Exit,
        hosts: &[(String, u16)],
    ) -> Result<Vec<Reached>, AdapterError> {
        if matches!(exit, Exit::Ssh(_)) && !matches!(entry, BootEntry::Direct) {
            return Err("an entry hop cannot be combined with an SSH exit".into());
        }
        let entry = net_entry(entry)?;
        let active = net_exit(exit)?;
        let targets: Vec<Target> = hosts
            .iter()
            .map(|(host, port)| Target {
                host: host
                    .parse::<Ipv4Addr>()
                    .map_or_else(|_| Host::Name(host.clone()), Host::Ip),
                port: *port,
            })
            .collect();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let found = runtime.block_on(anclav_net::reach_via(&entry, &active.exit, &targets));
        Ok(found.into_iter().map(reached).collect())
    }
}

/// Converts an app `BootEntry` into the network's fail-closed `Entry` (ADR 0029).
pub(crate) fn net_entry(entry: &BootEntry) -> Result<anclav_net::Entry, AdapterError> {
    Ok(match entry {
        BootEntry::Direct => anclav_net::Entry::Direct,
        BootEntry::Http(p) => anclav_net::Entry::http(net_proxy(p)?),
        BootEntry::Socks5(p) => anclav_net::Entry::socks5(net_proxy(p)?),
        BootEntry::Tor { port, isolation } => {
            let auth = isolation.as_ref().map(|u| anclav_net::Auth {
                user: u.clone(),
                password: "1".into(),
            });
            anclav_net::Entry::tor(*port, auth)?
        }
        BootEntry::UnixSocks5 { socket, server } => anclav_net::Entry::UnixSocks5 {
            socket: socket.clone(),
            server: server.clone(),
        },
        BootEntry::WireGuard(w) => anclav_net::Entry::WireGuard(Box::new(net_wireguard(w)?)),
    })
}

pub(crate) fn net_wireguard(w: &WireGuard) -> Result<anclav_net::WgConfig, AdapterError> {
    let keys = anclav_net::WgKeys {
        private_key: w.private_key.bytes(),
        peer_public_key: w.peer_public_key.bytes(),
        preshared_key: w.preshared_key.as_ref().map(anclav_domain::WgKey::bytes),
    };
    Ok(anclav_net::WgConfig::new(
        keys,
        w.address.addr,
        w.dns_or_default(),
        w.mtu(),
        (w.endpoint.host.clone(), w.endpoint.port),
        w.allowed_ips.iter().map(|n| (n.addr, n.prefix)).collect(),
        w.keepalive_s,
    )?)
}

/// The exit as the network's (the same rule as the VMM's): only those that
/// carry streams; the use case asks no other.
pub(crate) fn net_exit(exit: &Exit) -> Result<ActiveExit, AdapterError> {
    Ok(match exit {
        Exit::System => ActiveExit::direct(anclav_net::Exit::System),
        Exit::Http(p) => ActiveExit::direct(anclav_net::Exit::Http(net_proxy(p)?)),
        Exit::Socks5(p) => ActiveExit::direct(anclav_net::Exit::Socks5(net_proxy(p)?)),
        Exit::Ssh(ssh) => start_ssh_exit(ssh).map_err(|e| sanitize_ssh_error(&e))?,
        Exit::None | Exit::WireGuard(_) | Exit::Tor(_) => {
            return Err("not an exit that carries streams".into());
        }
    })
}

pub(crate) fn net_proxy(p: &Proxy) -> Result<anclav_net::Proxy, AdapterError> {
    let auth = p.auth().map(|Credentials { user, password }| anclav_net::Auth {
        user: user.clone(),
        password: password.clone(),
    });
    let names = match p.names() {
        ProxyNames::Proxy => anclav_net::Names::Proxy,
        ProxyNames::Host => anclav_net::Names::Host,
    };
    Ok(anclav_net::Proxy::new(p.host(), p.port(), auth)?.names(names))
}

fn reached(found: anclav_net::Reached) -> Reached {
    let (outcome, why, detail) = match found {
        anclav_net::Reached::Open => (HostOutcome::Open, None, None),
        anclav_net::Reached::Refused(d) => (HostOutcome::Refused, None, Some(d)),
        anclav_net::Reached::Unreachable(d) => (HostOutcome::Unreachable, None, Some(d)),
        anclav_net::Reached::TimedOut => (HostOutcome::TimedOut, None, None),
        anclav_net::Reached::NotResolved(d) => (HostOutcome::NotResolved, None, Some(d)),
        anclav_net::Reached::ExitDown(why, d) => {
            (HostOutcome::ExitDown, Some(why.code().to_owned()), Some(d))
        }
    };
    Reached { outcome, why, detail }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_that_is_not_there_is_the_exit_down_for_every_host() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let exit: Exit = format!("socks5://u:s3cret@127.0.0.1:{port}").parse().unwrap();
        let hosts = [("api.anthropic.com".to_owned(), 443), ("1.1.1.1".to_owned(), 443)];
        let found = ThroughExit.reach(&BootEntry::Direct, &exit, &hosts).unwrap();
        assert_eq!(found.len(), 2);
        for f in found {
            assert_eq!(f.outcome, HostOutcome::ExitDown);
            assert_eq!(f.why.as_deref(), Some("proxyUnreachable"));
            assert!(!f.detail.unwrap_or_default().contains("s3cret"));
        }
    }

    #[test]
    fn dead_entry_hop_fails_closed_without_touching_live_exit() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let dead_entry = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_port = dead_entry.local_addr().unwrap().port();
        drop(dead_entry);

        let live_exit = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let exit_port = live_exit.local_addr().unwrap().port();
        live_exit.set_nonblocking(true).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (h, s) = (Arc::clone(&hits), Arc::clone(&stop));
        let watcher = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                if live_exit.accept().is_ok() {
                    h.fetch_add(1, Ordering::SeqCst);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });

        let entry = BootEntry::Socks5(Proxy::new("127.0.0.1", dead_port, None).unwrap());
        let exit: Exit = format!("socks5://127.0.0.1:{exit_port}").parse().unwrap();
        let hosts = [("api.anthropic.com".to_owned(), 443)];
        let found = ThroughExit.reach(&entry, &exit, &hosts).unwrap();
        stop.store(true, Ordering::Relaxed);
        let _ = watcher.join();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].outcome, HostOutcome::ExitDown);
        assert_eq!(found[0].why.as_deref(), Some("entryUnreachable"));
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "live exit must never be contacted directly when entry is down"
        );
    }

    #[test]
    fn no_exit_is_not_asked_here() {
        assert!(ThroughExit.reach(&BootEntry::Direct, &Exit::None, &[]).is_err());
    }

    pub(crate) fn sample_ssh_exit(port: u16, passphrase: Option<&str>) -> Exit {
        let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let private_key = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
            b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
            QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
            -----END OPENSSH PRIVATE KEY-----\n";
        let ssh = SshExit::new(
            "127.0.0.1",
            port,
            "deploy",
            host_key,
            ProxyNames::Proxy,
            private_key.into(),
            passphrase.map(str::to_owned),
        )
        .unwrap();
        Exit::Ssh(Box::new(ssh))
    }

    #[test]
    fn ssh_exit_rejects_non_direct_entry_hop() {
        let exit = sample_ssh_exit(22, None);
        let entry = BootEntry::Tor {
            port: 9050,
            isolation: None,
        };
        let err = ThroughExit
            .reach(&entry, &exit, &[("api.anthropic.com".to_owned(), 443)])
            .unwrap_err();
        assert!(err.to_string().contains("entry hop"), "{err}");
    }

    #[test]
    fn ssh_exit_unreachable_maps_error_without_leaking_secrets() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        let exit = sample_ssh_exit(port, Some("super-secret-passphrase-123"));
        let err = ThroughExit
            .reach(
                &BootEntry::Direct,
                &exit,
                &[("api.anthropic.com".to_owned(), 443)],
            )
            .unwrap_err();
        let msg = err.to_string();
        assert!(!msg.is_empty());
        assert!(!msg.contains("super-secret-passphrase-123"), "{msg}");
        assert!(!msg.contains("PRIVATE KEY"), "{msg}");
    }

    #[test]
    fn sanitize_ssh_error_strips_control_chars_and_redacts_key_material() {
        let clean = sanitize_ssh_error(&SshTunnelError::StartupFailed("auth\x1b[31m failed\n".into()));
        assert!(!clean.contains('\x1b'));
        assert!(clean.contains("auth"), "{clean}");
        let redacted = sanitize_ssh_error(&SshTunnelError::StartupFailed(
            "-----BEGIN OPENSSH PRIVATE KEY-----".into(),
        ));
        assert_eq!(redacted, "SSH tunnel failed to start");
    }

    #[test]
    fn start_ssh_exit_refuses_kept_server_exit() {
        let Exit::Ssh(mut ssh) = sample_ssh_exit(22, None) else {
            unreachable!();
        };
        ssh.server = Some(anclav_domain::ServerId::try_from("0123456789abcdef").unwrap());
        let Err(err) = start_ssh_exit(&ssh) else {
            unreachable!();
        };
        assert!(
            matches!(err, SshTunnelError::InvalidConfig(ref msg) if msg.contains("kept server")),
            "{err:?}"
        );
        let reach_err = ThroughExit
            .reach(
                &BootEntry::Direct,
                &Exit::Ssh(ssh),
                &[("api.anthropic.com".to_owned(), 443)],
            )
            .unwrap_err();
        assert!(reach_err.to_string().contains("kept server"), "{reach_err}");
    }
}
