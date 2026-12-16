//! Starts the guest's network (`anclav-net`) on the host end of the NIC, with the
//! spec's exit and addresses. The one place the profile's exit becomes the
//! network's, checked by `anclav_net::Proxy::new`.

use std::os::unix::net::UnixStream;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use zeroize::Zeroizing;

use anclav_domain::{
    Credentials, Endpoint, EntryConfig, EntryRoute, Exit, ExitAddress, ExitPin, ExitSecrets, Fault, Proxy,
    ProxyKind, ProxyNames, PublicExit, SshExit, WireGuard, watched_hosts,
};
use anclav_guest_protocol::BootMode;
use anclav_net::Why;
use anclav_vmm_protocol::{NET_LOG, NetworkEntrySpec, VmSpec};

use crate::status::StatusBoard;

static LOG: OnceLock<anclav_net::LogFlush> = OnceLock::new();
static SSH_TUNNEL: OnceLock<Mutex<Option<anclav_net::SshTunnel>>> = OnceLock::new();
/// The guest is going away and libkrun ends the process with it: the log gets this
/// long to be written out.
const FLUSH_TIMEOUT: Duration = Duration::from_millis(200);

/// Writes out the connection log; called when the guest is about to power off.
pub fn flush_log() {
    if let Some(f) = LOG.get() {
        f.flush(FLUSH_TIMEOUT);
    }
}

fn ssh_tunnel_slot() -> &'static Mutex<Option<anclav_net::SshTunnel>> {
    SSH_TUNNEL.get_or_init(|| Mutex::new(None))
}

/// Stops any active host-side SSH exit tunnel and removes its PID/work files.
pub fn stop_exit() {
    if let Some(slot) = SSH_TUNNEL.get()
        && let Some(mut tunnel) = slot.lock().unwrap_or_else(PoisonError::into_inner).take()
    {
        tunnel.stop();
    }
}

/// Drop guard that ensures any started SSH exit tunnel is torn down on early VMM exit.
#[derive(Debug)]
pub struct ExitGuard;

impl Drop for ExitGuard {
    fn drop(&mut self) {
        stop_exit();
    }
}

/// Returns a guard that stops any active SSH exit tunnel when dropped.
pub const fn exit_guard() -> ExitGuard {
    ExitGuard
}

fn proxy(p: &Proxy) -> Result<anclav_net::Proxy> {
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

fn wireguard(w: &WireGuard) -> Result<anclav_net::WgConfig> {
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

fn ssh_exit(ssh: &SshExit, run_dir: &Path) -> Result<anclav_net::Proxy> {
    let pid_file = run_dir.join(anclav_net::SSH_EXIT_PID_FILE);
    anclav_net::reap_orphan_ssh_tunnel(&pid_file);
    let cfg = anclav_net::SshTunnelConfig {
        host: ssh.host.clone(),
        port: ssh.port,
        user: ssh.user.clone(),
        known_hosts_line: ssh.known_hosts_line(),
        private_key: Zeroizing::new(ssh.private_key.clone()),
        passphrase: ssh.passphrase.clone().map(Zeroizing::new),
    };
    let tunnel =
        anclav_net::SshTunnel::start(run_dir, &cfg, Some(&pid_file)).context("start SSH exit tunnel")?;
    let local_port = tunnel.local_port();
    let names = match ssh.names {
        ProxyNames::Proxy => anclav_net::Names::Proxy,
        ProxyNames::Host => anclav_net::Names::Host,
    };
    let proxy = anclav_net::Proxy::new("127.0.0.1", local_port, None)?.names(names);
    let prev = ssh_tunnel_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(tunnel);
    if let Some(mut old) = prev {
        old.stop();
    }
    Ok(proxy)
}

fn exit(e: &Exit, run_dir: &Path) -> Result<anclav_net::Exit> {
    Ok(match e {
        Exit::None => anclav_net::Exit::None,
        Exit::System => anclav_net::Exit::System,
        Exit::Http(p) => anclav_net::Exit::Http(proxy(p)?),
        Exit::Socks5(p) => anclav_net::Exit::Socks5(proxy(p)?),
        Exit::WireGuard(w) => anclav_net::Exit::WireGuard(Box::new(wireguard(w)?)),
        Exit::Tor(cfg) => anclav_net::Exit::Tor(anclav_net::TorExit::new(anclav_net::TorConfig {
            state_dir: run_dir.join("tor-state"),
            cache_dir: run_dir.join("tor-cache"),
            bridges: cfg.bridges.clone(),
        })),
        Exit::Ssh(ssh) => anclav_net::Exit::Socks5(ssh_exit(ssh, run_dir)?),
    })
}

fn entry(spec: &NetworkEntrySpec, secrets: ExitSecrets) -> Result<anclav_net::Entry> {
    Ok(match spec {
        NetworkEntrySpec::Direct => anclav_net::Entry::Direct,
        NetworkEntrySpec::Http(p) => {
            let route = EntryRoute::Proxy {
                scheme: ProxyKind::Http,
                proxy: p.clone(),
            };
            let EntryConfig::Http(joined) = route.join(secrets)? else {
                unreachable!("http entry route joins to Http");
            };
            anclav_net::Entry::http(proxy(&joined)?)
        }
        NetworkEntrySpec::Socks5(p) => {
            let route = EntryRoute::Proxy {
                scheme: ProxyKind::Socks5,
                proxy: p.clone(),
            };
            let EntryConfig::Socks5(joined) = route.join(secrets)? else {
                unreachable!("socks5 entry route joins to Socks5");
            };
            anclav_net::Entry::socks5(proxy(&joined)?)
        }
        NetworkEntrySpec::Tor { port, isolation } => {
            let auth = isolation.as_ref().map(|u| anclav_net::Auth {
                user: u.clone(),
                password: "1".into(),
            });
            anclav_net::Entry::tor(*port, auth)?
        }
        NetworkEntrySpec::UnixSocks5 { path } => anclav_net::Entry::UnixSocks5(path.clone()),
        NetworkEntrySpec::WireGuard(w) => {
            let EntryConfig::WireGuard(joined) = EntryRoute::WireGuard(w.clone()).join(secrets)? else {
                unreachable!("wireguard entry route joins to WireGuard");
            };
            anclav_net::Entry::WireGuard(Box::new(wireguard(&joined)?))
        }
    })
}

pub fn net_exit_pin(pin: &ExitPin) -> Result<anclav_net::ExitPin> {
    let normalized = pin.clone().normalized().context("validate exit pin")?;
    Ok(match normalized {
        ExitPin::Off => anclav_net::ExitPin::Off,
        ExitPin::Ip { expected } => anclav_net::ExitPin::Ip {
            expected: expected
                .map(|s| s.parse())
                .transpose()
                .context("parse pinned IP")?,
        },
        ExitPin::Country { expected } => anclav_net::ExitPin::Country { expected },
    })
}

pub fn config(
    spec: &VmSpec,
    run_dir: &Path,
    secrets: ExitSecrets,
    entry_secrets: ExitSecrets,
    local: anclav_net::LocalRoutes,
    journal: Option<Arc<anclav_net::Journal>>,
) -> Result<anclav_net::Config> {
    let a = spec.network.addressing;
    let whole = spec.network.exit.clone().join(secrets)?;
    let entry = entry(&spec.network.entry, entry_secrets)?;
    Ok(anclav_net::Config {
        exit: exit(&whole, run_dir)?,
        entry,
        guest_mac: spec.mac,
        guest: a.address,
        prefix_len: a.prefix_len,
        gateway: a.gateway,
        dns: a.dns,
        log: run_dir.join(NET_LOG),
        log_keep_days: spec.network.log_keep_days,
        local,
        // A provisioning boot runs nothing of the person's and powers off: no lookup.
        echo: (spec.boot == BootMode::Run).then_some(anclav_net::ECHO),
        exit_pin: if spec.boot == BootMode::Run {
            net_exit_pin(&spec.network.exit_pin)?
        } else {
            anclav_net::ExitPin::Off
        },
        pin_check_interval: None,
        journal,
        blocked: spec
            .network
            .blocked
            .iter()
            .map(|b| anclav_net::Blocked {
                name: b.name.clone(),
                why: b
                    .preset
                    .as_deref()
                    .map_or(Why::BlockedByList, |p| Why::BlockedByPreset(p.into())),
            })
            .collect(),
    })
}

/// The machine's authority for this boot and the network's side of the journal
/// (ADR 0025): a run boot's, when the profile has the journal on; with a WireGuard
/// exit no connection ends here, so there is nothing to read.
/// Also the network's whole configuration, and the authority's certificate
/// for the guest.
pub fn with_journal(
    spec: &VmSpec,
    run_dir: &Path,
    secrets: ExitSecrets,
    entry_secrets: ExitSecrets,
    local: anclav_net::LocalRoutes,
    kept: &Arc<crate::journal::Journal>,
    idle: &Arc<crate::idle::Idle>,
) -> Result<(anclav_net::Config, Option<String>)> {
    let (watch, pem) = match journal(spec, run_dir, kept, idle)? {
        Some((w, a)) => (Some(w), Some(a.certificate_pem().to_owned())),
        None => (None, None),
    };
    Ok((config(spec, run_dir, secrets, entry_secrets, local, watch)?, pem))
}

type Watching = (Arc<anclav_net::Journal>, Arc<anclav_net::Authority>);

fn journal(
    spec: &VmSpec,
    run_dir: &Path,
    kept: &Arc<crate::journal::Journal>,
    idle: &Arc<crate::idle::Idle>,
) -> Result<Option<Watching>> {
    if !spec.journal.on || spec.boot != BootMode::Run || matches!(spec.network.exit, PublicExit::WireGuard(_))
    {
        return Ok(None);
    }
    let hosts: Vec<anclav_net::Watched> = watched_hosts(&spec.endpoints)
        .into_iter()
        .map(|w| anclav_net::Watched {
            host: w.host,
            port: w.port,
            open: w.open,
        })
        .collect();
    let names: Vec<String> = hosts.iter().filter(|w| w.open).map(|w| w.host.clone()).collect();
    let authority = Arc::new(
        anclav_net::Authority::new(&names, std::time::SystemTime::now())
            .context("make the machine's authority")?,
    );
    let sink = kept
        .sink(spec.endpoints.clone(), Some(Arc::clone(idle)))
        .context("start the journal")?;
    let net = anclav_net::Journal::new(
        Some(Arc::clone(&authority)),
        hosts,
        Arc::clone(&kept.trusted),
        sink,
    )
    .context("set up the journal's TLS")?;
    #[cfg(anclav_test_build)]
    let net = test_upstream(net, run_dir)?;
    #[cfg(not(anclav_test_build))]
    let _ = run_dir;
    Ok(Some((Arc::new(net), authority)))
}

/// The VM tests' build only: the provider those tests run on this computer is
/// trusted too, its certificate in the data directory (`test-upstream-ca.pem`).
#[cfg(anclav_test_build)]
fn test_upstream(net: anclav_net::Journal, run_dir: &Path) -> Result<anclav_net::Journal> {
    let Some(home) = run_dir.parent().and_then(Path::parent) else {
        return Ok(net);
    };
    match std::fs::read_to_string(home.join("test-upstream-ca.pem")) {
        Ok(pem) => Ok(net.also_trusting(&pem)?),
        Err(_) => Ok(net),
    }
}

/// The servers of the host's side the endpoints open, each at its one address
/// and port (ADR 0016).
pub fn local_routes(endpoints: &[Endpoint]) -> Vec<anclav_net::LocalRoute> {
    endpoints
        .iter()
        .filter_map(Endpoint::local_route)
        .map(|r| anclav_net::LocalRoute {
            name: r.name,
            port: r.port,
            to: r.to.into(),
        })
        .collect()
}

/// What the control socket asks of the running network: its exit checked,
/// where it is asked again, and live exit pin updates.
#[derive(Debug, Clone, Default)]
pub struct NetAsks {
    pub exit: anclav_net::ExitCheck,
    pub locate: anclav_net::Locate,
    pub pin: anclav_net::PinControl,
    pub tor: anclav_net::TorControl,
    /// Lock-free counter of live guest NIC bytes (read + write) for idle probes.
    pub live_bytes: Arc<AtomicU64>,
}

/// A lookup's outcome as the status keeps it.
fn address(found: &anclav_net::Location) -> ExitAddress {
    match found {
        Ok(l) => ExitAddress::Found {
            ip: l.ip,
            country: l.country.clone(),
            timezone: l.timezone.clone(),
            coords: l.coords,
        },
        Err(missed) => ExitAddress::Unknown {
            why: missed.why.code().to_owned(),
            detail: Some(missed.detail.clone()),
        },
    }
}

/// Serves the network on a thread of its own for as long as the VM runs. Bad
/// settings fail here, before the VM starts. If the network stops later (an error
/// or a panic), the machine is marked failed with the reason, so the person sees
/// that its traffic has nowhere to go. Returns the ways to ask things of it.
pub fn start(
    nic: UnixStream,
    cfg: &anclav_net::Config,
    board: &Arc<StatusBoard>,
    book: &Arc<crate::activity::Book>,
) -> Result<NetAsks> {
    let mut net = anclav_net::Network::new(nic, cfg).context("set up the network")?;
    if let Some(f) = net.log_flusher() {
        let _ = LOG.set(f);
    }
    let days = Arc::clone(book);
    net.on_counted(move |counted| days.counted(counted));
    let status = Arc::clone(board);
    net.on_status(move |report| status.set_network(report));
    let located = Arc::clone(board);
    net.on_located(move |found| located.set_located(address(found)));
    let asks = NetAsks {
        exit: net.exit_check(),
        locate: net.locate(),
        pin: net.pin_control(),
        tor: net.tor_control(),
        live_bytes: net.live_bytes(),
    };
    let board = Arc::clone(board);
    std::thread::Builder::new()
        .name("net".into())
        .spawn(move || {
            let why = match catch_unwind(AssertUnwindSafe(|| net.run())) {
                Ok(Ok(())) => return,
                Ok(Err(e)) => format!("network stopped: {e}"),
                Err(_) => "network stopped: it panicked".to_owned(),
            };
            eprintln!("anclav-vmm: {why}");
            board.fail(Fault::NetworkStopped, &why);
        })
        .context("start the network thread")?;
    Ok(asks)
}
