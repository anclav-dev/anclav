//! `anclav-vmm <run-dir>`: runs one microVM described by `<run-dir>/spec.json`.
//!
//! libkrun takes the process over and exits it when the guest powers off, so every
//! VM gets its own process, which also keeps warm VMs alive across restarts of the app.
//! The process holds the run directory's lock and a lock on each writable disk for
//! its whole life: a second VMM for the same machine or disk refuses to start.

mod activity;
mod activity_probe;
mod control;
mod cpu;
#[cfg(debug_assertions)]
mod debug_console;
mod guest;
#[cfg(target_os = "macos")]
mod host_build;
#[cfg(not(target_os = "macos"))]
#[path = "host_build_stub.rs"]
mod host_build;
#[cfg(target_os = "macos")]
mod host_build_io;
mod idle;
mod journal;
mod krun;
mod network;
mod port_forward;
mod port_forward_io;
mod processes;
mod projects;
mod ssh_bridge;
mod status;

use std::fs::{self, File};
use std::io::Read;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anclav_guest_protocol::{BootMode, HOST_BUILD_PORT, HOST_PORT, PORT_FORWARD_PORT};
use anclav_vmm_protocol::{
    ACTIVITY_FILE, CONSOLE_LOG, CONTROL_SOCKET, GUEST_SOCKET, GUEST_SSH_PORT, HOST_BUILD_SOCKET, IdlePolicy,
    KernelFormat, LOCK_FILE, PID_FILE, PORT_FORWARD_SOCKET, SPEC_FILE, STATUS_FILE, SYNC_SOCKET, VIEW_SOCKET,
    VmSecrets, VmSpec, lock, read_json,
};
use anyhow::{Context, Result, bail};

use crate::krun::Krun;
use crate::status::StatusBoard;

/// Desired soft `RLIMIT_NOFILE` floor for `anclav-vmm` (macOS defaults to 256).
const TARGET_NOFILE_SOFT: u64 = 4096;

fn main() {
    anclav_vmm_protocol::disable_core_dumps();
    raise_nofile_soft_limit();
    if let Err(e) = run() {
        eprintln!("anclav-vmm: {e:#}");
        std::process::exit(1);
    }
}

/// Softly raises `RLIMIT_NOFILE` (clamped to the current hard limit) so port-forward
/// listeners, splices, sync sockets, and vsock streams do not hit macOS's 256 FD default.
fn raise_nofile_soft_limit() {
    let lim = rustix::process::getrlimit(rustix::process::Resource::Nofile);
    let desired = lim
        .maximum
        .map_or(TARGET_NOFILE_SOFT, |max| TARGET_NOFILE_SOFT.min(max));
    if lim.current.is_some_and(|cur| cur >= desired) {
        return;
    }
    let _ = rustix::process::setrlimit(
        rustix::process::Resource::Nofile,
        rustix::process::Rlimit {
            current: Some(desired),
            maximum: lim.maximum,
        },
    );
}

/// Removes what a previous VMM of this machine left; only called with the lock held,
/// so nothing alive is using it.
fn bind_fresh(path: &Path) -> Result<UnixListener> {
    let _ = fs::remove_file(path);
    UnixListener::bind(path).with_context(|| format!("bind {}", path.display()))
}

/// The machine's lock, then each writable disk's. Kept until the process ends.
fn lock_machine(run_dir: &Path, spec: &VmSpec) -> Result<Vec<File>> {
    let Some(machine) = lock::lock_for_life(&run_dir.join(LOCK_FILE)).context("lock the run directory")?
    else {
        bail!("this machine is already running (another anclav-vmm holds its lock)");
    };
    let mut held = vec![machine];
    for disk in spec.disks.iter().filter(|d| !d.read_only) {
        match lock::try_lock_existing(&disk.path).with_context(|| format!("lock {}", disk.path.display()))? {
            Some(f) => held.push(f),
            None => bail!("{} is in use by another VM", disk.path.display()),
        }
    }
    Ok(held)
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = "usage: anclav-vmm <run-dir> <spec file in it>";
    let run_dir = PathBuf::from(args.next().context(usage)?);
    // Each start writes its own spec file; only the VMM that gets the lock makes it
    // the machine's spec.json, so a start that loses never changes the running one.
    let offered = run_dir.join(args.next().context(usage)?);
    let spec: VmSpec = read_json(&offered).context("read spec")?;
    // The secrets come on stdin, never in a file.
    let secrets = read_secrets()?;
    let _locks = match lock_machine(&run_dir, &spec) {
        Ok(l) => l,
        Err(e) => {
            let _ = fs::remove_file(&offered);
            return Err(e);
        }
    };
    let _exit_guard = network::exit_guard();
    anclav_net::reap_orphan_ssh_tunnel(&run_dir.join(anclav_net::SSH_EXIT_PID_FILE));
    fs::rename(&offered, run_dir.join(SPEC_FILE)).context("keep the spec")?;
    fs::write(run_dir.join(PID_FILE), std::process::id().to_string())?;
    let board = Arc::new(StatusBoard::new(run_dir.join(STATUS_FILE)));
    status::report_panics(&board);
    // Returns only when the VM could not start; the reason goes where the host looks.
    let e = boot(&run_dir, &spec, secrets, &board);
    anclav_vmm_protocol::cleanup_entry_ssh(&run_dir);
    anclav_vmm_protocol::cleanup_host_build(&run_dir);
    #[cfg(debug_assertions)]
    anclav_vmm_protocol::cleanup_debug_console(&run_dir);
    board.fail(anclav_domain::Fault::Setup, &format!("{e:#}"));
    Err(e)
}

/// What the runtime wrote on stdin before closing it.
fn read_secrets() -> Result<VmSecrets> {
    let mut text = zeroize::Zeroizing::new(Vec::new());
    std::io::stdin()
        .take(SECRETS_MAX)
        .read_to_end(&mut text)
        .context("read the secrets")?;
    VmSecrets::parse(&text).map_err(anyhow::Error::msg)
}

/// Room for a JSON-escaped 64 KiB `SSH` exit key and its passphrase next to the
/// entry hop's and the sessions' secrets.
const SECRETS_MAX: u64 = 256 * 1024;

#[cfg(debug_assertions)]
type ConfiguredVm = (Krun, Option<debug_console::DebugConsole>);
#[cfg(not(debug_assertions))]
type ConfiguredVm = Krun;

fn boot(run_dir: &Path, spec: &VmSpec, secrets: VmSecrets, board: &Arc<StatusBoard>) -> anyhow::Error {
    match configure(run_dir, spec, secrets, board) {
        #[cfg(debug_assertions)]
        Ok((krun, _debug_console)) => krun.start(),
        #[cfg(not(debug_assertions))]
        Ok(krun) => krun.start(),
        Err(e) => e,
    }
}

fn setup_krun_machine(spec: &VmSpec) -> Result<Krun> {
    let krun = Krun::new()?;
    krun.vm_config(spec.cpus, spec.memory_mib)?;
    cpu::apply_overrides(&krun, spec)?;
    let format = match spec.kernel.format {
        KernelFormat::Raw => krun::KernelFormat::Raw,
        KernelFormat::Elf => krun::KernelFormat::Elf,
        KernelFormat::ImageGz => krun::KernelFormat::ImageGz,
        KernelFormat::ImageZstd => krun::KernelFormat::ImageZstd,
    };
    // On x86_64 libkrun (no ACPI), `reboot=k` routes guest reboot through the
    // emulated i8042 keyboard controller reset port so the VMM exits cleanly.
    let cmdline = if cfg!(target_arch = "x86_64") && !spec.kernel.cmdline.contains("reboot=") {
        format!("{} reboot=k", spec.kernel.cmdline)
    } else {
        spec.kernel.cmdline.clone()
    };
    krun.kernel(&spec.kernel.path, format, spec.kernel.initrd.as_deref(), &cmdline)?;
    for disk in &spec.disks {
        krun.raw_disk(&disk.serial, &disk.path, disk.read_only)?;
    }
    Ok(krun)
}

fn setup_vsock_ports(
    krun: &Krun,
    run_dir: &Path,
    spec: &VmSpec,
) -> Result<(
    UnixListener,
    Option<(UnixListener, anclav_vmm_protocol::HostBuildSpec)>,
)> {
    krun.vsock_without_tsi()?;
    let guest_listener = bind_fresh(&run_dir.join(GUEST_SOCKET))?;
    krun.vsock_port(HOST_PORT, &run_dir.join(GUEST_SOCKET), false)?;
    let ssh_raw = run_dir.join(ssh_bridge::SSH_RAW_SOCKET);
    let _ = fs::remove_file(&ssh_raw);
    krun.vsock_port(GUEST_SSH_PORT, &ssh_raw, true)?;
    let _ = fs::remove_file(run_dir.join(SYNC_SOCKET));
    krun.vsock_port(anclav_sync::SYNC_PORT, &run_dir.join(SYNC_SOCKET), true)?;
    let _ = fs::remove_file(run_dir.join(VIEW_SOCKET));
    krun.vsock_port(anclav_guest_protocol::VIEW_PORT, &run_dir.join(VIEW_SOCKET), true)?;
    let _ = fs::remove_file(run_dir.join(PORT_FORWARD_SOCKET));
    krun.vsock_port(PORT_FORWARD_PORT, &run_dir.join(PORT_FORWARD_SOCKET), true)?;
    // Opt-in host build bridge (`vsock:7003`, ADR 0030): OFF by default and never on provisioning boots.
    anclav_vmm_protocol::cleanup_host_build(run_dir);
    let host_build_listener = if spec.boot == BootMode::Run
        && let Some(hb_spec) = spec
            .host_build
            .as_ref()
            .filter(|h| h.effective_mode().is_enabled())
    {
        let hb_path = run_dir.join(HOST_BUILD_SOCKET);
        let listener = host_build::bind_socket(&hb_path)?;
        krun.vsock_port(HOST_BUILD_PORT, &hb_path, false)?;
        Some((listener, hb_spec.clone()))
    } else {
        None
    };
    Ok((guest_listener, host_build_listener))
}

#[cfg(debug_assertions)]
fn setup_console(krun: &Krun, run_dir: &Path) -> Result<Option<debug_console::DebugConsole>> {
    let console_log = run_dir.join(CONSOLE_LOG);
    if let Ok(meta) = fs::symlink_metadata(&console_log)
        && meta.file_type().is_file()
    {
        // Clear stale prior-boot console output before libkrun opens console.log and the tailer starts.
        let _ = fs::remove_file(&console_log);
    }
    krun.console_to(&console_log)?;
    if !debug_console::is_enabled() {
        return Ok(None);
    }
    match debug_console::DebugConsole::start(run_dir) {
        Ok(c) => Ok(Some(c)),
        Err(e) => {
            eprintln!("anclav-vmm: debug console socket disabled: {e:#}");
            Ok(None)
        }
    }
}

#[cfg(not(debug_assertions))]
fn setup_console(krun: &Krun, run_dir: &Path) -> Result<()> {
    krun.console_to(&run_dir.join(CONSOLE_LOG))
}

fn spawn_control_threads(
    control_listener: UnixListener,
    machine: control::Machine,
    probe: Option<activity_probe::ActivityProbe>,
    shutdown: Option<Arc<File>>,
    host_build_listener: Option<(UnixListener, anclav_vmm_protocol::HostBuildSpec)>,
    host_build_projects: Option<host_build::ProjectAllowlist>,
) -> Result<()> {
    let sync_projects = Arc::clone(&machine.projects);
    let idle = Arc::clone(&machine.idle);
    let host_build_idle = Arc::clone(&machine.idle);
    let unused = control::Unused {
        machine: machine.clone(),
        shutdown: shutdown.as_ref().map(Arc::clone),
    };
    std::thread::Builder::new()
        .name("idle".into())
        .spawn(move || idle.run_with_probe(&unused, probe))?;
    std::thread::Builder::new()
        .name("control".into())
        .spawn(move || control::serve(&control_listener, &machine, shutdown.as_ref()))?;
    if let (Some((hb_listener, hb_spec)), Some(allowlist)) = (host_build_listener, host_build_projects) {
        std::thread::Builder::new()
            .name("host-build".into())
            .spawn(move || {
                host_build::serve(&hb_listener, hb_spec, &allowlist, sync_projects, &host_build_idle);
            })?;
    }
    Ok(())
}

fn configure(
    run_dir: &Path,
    spec: &VmSpec,
    secrets: VmSecrets,
    board: &Arc<StatusBoard>,
) -> Result<ConfiguredVm> {
    let krun = setup_krun_machine(spec)?;
    let (guest_listener, host_build_listener) = setup_vsock_ports(&krun, run_dir, spec)?;
    let ssh_counters = ssh_bridge::start(run_dir)?;
    let runs = spec.boot == BootMode::Run;

    // Every frame of the guest's eth0 reaches our userspace network, which sends its
    // connections out through the profile's exit and nowhere else.
    let (nic_vm, nic_host) = UnixStream::pair()?;
    krun.nic(nic_vm.into(), spec.mac)?;
    // A provisioning boot runs nothing of the person's: no way to their servers.
    let routes = anclav_net::LocalRoutes::new(if runs {
        network::local_routes(&spec.endpoints)
    } else {
        vec![]
    });
    let book = Arc::new(activity::Book::open(
        run_dir.join(ACTIVITY_FILE),
        jiff::tz::TimeZone::system(),
    ));
    let writes = Arc::clone(&book);
    std::thread::Builder::new()
        .name("activity".into())
        .spawn(move || writes.run())?;
    // A provisioning boot powers off by itself: nothing to time.
    let idle = Arc::new(idle::Idle::new(if runs {
        spec.idle
    } else {
        IdlePolicy::default()
    }));
    // The request journal (ADR 0025): the guest gets the authority's certificate only.
    let journal = journal::Journal::of(run_dir, spec, &secrets.sessions);
    let (cfg, pem) = network::with_journal(
        spec,
        run_dir,
        secrets.exit,
        secrets.entry,
        routes.clone(),
        &journal,
        &idle,
    )?;
    let net = network::start(nic_host, &cfg, board, &book)?;
    #[cfg(debug_assertions)]
    let debug_console = setup_console(&krun, run_dir)?;
    #[cfg(not(debug_assertions))]
    setup_console(&krun, run_dir)?;
    krun.return_free_memory()?;
    let shutdown = krun.shutdown_fd()?.map(|fd| Arc::new(File::from(fd)));

    let control_listener = bind_fresh(&run_dir.join(CONTROL_SOCKET))?;
    let link = Arc::new(guest::AgentLink::new(secrets.sessions, spec.endpoints.clone()));
    let (b, l, guest_spec) = (Arc::clone(board), Arc::clone(&link), spec.clone());
    let pinned_ports = if runs { spec.pinned_ports.as_slice() } else { &[] };
    let ports =
        port_forward::PortManager::new(run_dir.join(PORT_FORWARD_SOCKET), Arc::clone(board), pinned_ports);
    let probe = runs.then(|| {
        activity_probe::ActivityProbe::new(Arc::clone(&net.live_bytes), ssh_counters, ports.live_bytes())
    });
    let used = guest::Use {
        idle: Arc::clone(&idle),
        book: Arc::clone(&book),
        trusted: Arc::clone(&journal.trusted),
        ports: Arc::clone(&ports),
    };
    std::thread::Builder::new().name("guest".into()).spawn(move || {
        guest::serve(&guest_listener, &b, &l, &used, &move |secrets, endpoints| {
            guest::configure(&guest_spec, secrets, endpoints, pem.clone())
        });
    })?;
    let projects = projects::Projects::new(
        run_dir.to_owned(),
        spec.host_markers.clone(),
        Arc::clone(board),
        Arc::clone(&idle),
    );
    if runs {
        projects.start_when_ready(spec.projects.clone())?;
    }
    let host_build_projects = host_build_listener
        .as_ref()
        .map(|(_, hb_spec)| host_build::new_project_allowlist(hb_spec.projects.clone()));
    let machine = control::Machine {
        run_dir: run_dir.to_owned(),
        board: Arc::clone(board),
        link,
        projects,
        net,
        idle,
        routes,
        book,
        journal,
        host_build_projects: host_build_projects.clone(),
        ports,
    };
    spawn_control_threads(
        control_listener,
        machine,
        probe,
        shutdown,
        host_build_listener,
        host_build_projects,
    )?;
    #[cfg(debug_assertions)]
    {
        Ok((krun, debug_console))
    }
    #[cfg(not(debug_assertions))]
    Ok(krun)
}
