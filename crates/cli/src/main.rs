//! `anclav`: the developer command line for profiles and their machines.
#![allow(clippy::print_stdout, reason = "a command line prints its results")]

mod bench;
mod browser;
mod browser_addons;
mod browser_set;
mod browser_update;
mod bug_report;
mod bundle;
#[cfg(debug_assertions)]
mod console_cmd;
mod ctx;
mod doctor;
mod endpoints;
mod entry;
mod events;
mod exit_arg;
mod files;
mod folder;
mod harness_cache;
mod harnesses;
mod host_build;
mod images;
mod journal;
mod mcp;
mod native_host;
mod native_host_install;
mod new_cmd;
mod ports;
mod presets_arg;
mod probe;
mod processes;
mod project;
mod proxy_cmd;
mod proxy_lib;
mod reach;
mod ready;
mod run_cmd;
mod safe_file;
mod secret_input;
mod secrets;
mod server;
mod server_fmt;
mod set;
mod show;
mod snapshot;
mod ssh;
mod start;
mod template;
mod uninstall;

use std::path::PathBuf;
use std::process::ExitCode;

use anclav_app::ServerAutoStartStore;
use anclav_domain::ProfileId;
use anyhow::Result;
use clap::{Parser, Subcommand};

use crate::ctx::Ctx;
use crate::show::show;

#[derive(Parser)]
#[command(name = "anclav", about = "Private machines for AI coding agents", version)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) cmd: Cmd,
}

#[derive(Subcommand)]
pub(crate) enum Cmd {
    /// Import a built guest image (the out directory of image/builder) and make it current.
    ImageImport { dir: PathBuf },
    /// Download the published guest image when it is newer than the current one,
    /// check it against its signed manifest and import it (from this computer).
    ImageUpdate(images::UpdateArgs),
    /// Where the guest image is downloaded from: show it, set it, or go back to
    /// the address built into anclav.
    ImageSource(images::SourceArgs),
    /// Make a profile with a freshly drawn device. Without --exit nothing leaves it
    /// until one is set.
    New(Box<new_cmd::NewArgs>),
    /// List profiles and whether their machines run.
    List,
    /// List the CPU models a profile can present.
    Cpus,
    /// Show a profile's device, exit and presets.
    Show { id: String },
    /// Give a profile another name; its id, machine and ssh entry stay.
    Rename { id: String, name: String },
    /// Change a profile's device, exit or presets; applied on the next start.
    Set(Box<set::SetArgs>),
    /// Encrypt an existing stopped local profile's disk in place (AES-256).
    Encrypt { id: String },
    /// Manage APFS Copy-on-Write disk snapshots for local profiles.
    #[command(subcommand)]
    Snapshot(snapshot::SnapshotCmd),
    /// Clone a stopped local profile (copy-on-write disk clone) with a fresh device and SSH identity.
    Clone {
        /// Source profile id.
        id: String,
        /// Optional display name for the clone (defaults to "<source> copy").
        name: Option<String>,
    },
    /// Delete a profile with its disk and keys.
    Rm {
        id: String,
        /// Delete even if a project's last sync did not finish.
        #[arg(long)]
        force: bool,
    },
    /// Start a profile's machine (provisions a changed device first).
    Start { id: String },
    /// Stop a profile's machine.
    Stop { id: String },
    /// Spin up a disposable Debian 13 VM synced to a host directory, auto-deleted on exit.
    Run(run_cmd::RunArgs),
    /// Attach read-only to a running local VM's debug console socket (debug builds only).
    #[cfg(debug_assertions)]
    Console { id: String },
    /// Immediately stop all running local machines and lock all encrypted disks.
    #[command(name = "lock-all")]
    LockAll,
    /// Rotate a running Tor profile's exit circuit for a fresh exit IP.
    #[command(name = "new-circuit")]
    NewCircuit { id: String },
    /// Open a shell (or run a command) in a profile's machine.
    Ssh {
        id: String,
        #[arg(trailing_var_arg = true)]
        command: Vec<String>,
    },
    /// ssh `ProxyCommand`: connect stdin/stdout to a machine's ssh socket (its
    /// path, so the command works whatever `ANCLAV_HOME` the caller has).
    #[command(hide = true)]
    Proxy {
        socket: PathBuf,
        /// Profile id: when the ssh socket is absent or refused, wake a stopped
        /// local machine (non-interactively) or reconnect a remote server and
        /// restore its forwards before retrying.
        #[arg(long)]
        profile: Option<String>,
    },
    /// Open, show a page in, or close the profile's browser in its running
    /// machine; its cookies and data (`browser cookies …`).
    Browser(browser::BrowserArgs),
    /// Install or remove the profile's browser, or change its settings.
    BrowserSet(browser_set::BrowserSetArgs),
    /// Check for or download upstream Camoufox browser updates.
    #[command(subcommand, name = "browser-update")]
    BrowserUpdate(browser_update::BrowserUpdateCmd),
    /// Manage per-profile browser extensions (ADR 0013).
    #[command(name = "browser-addons")]
    BrowserAddons(browser_addons::BrowserAddonsArgs),
    /// Run the host-side MCP server over stdio (opt-in in Settings).
    Mcp,
    /// Native Messaging host for the browser session-transfer extension.
    NativeHost(native_host::NativeHostArgs),
    /// The machine's files as its user: list, copy in and out, change.
    #[command(subcommand)]
    Files(files::FilesCmd),
    /// Show what the machine can learn about its device and flag any host value.
    Probe { id: String },
    /// Host folders kept in sync with the machine's ~/work.
    #[command(subcommand)]
    Project(project::ProjectCmd),
    /// Run offline sandboxed macOS host builds for a profile's synced projects (ADR 0030).
    #[command(subcommand)]
    HostBuild(host_build::HostBuildCmd),
    /// What runs in the machine, and ending a process of it.
    #[command(subcommand)]
    Process(processes::ProcessCmd),
    /// List listening, forwarded, and pinned servers in a local machine (ADR 0023).
    Ports { id: String },
    /// Open a one-way `127.0.0.1` bridge to a listening port in a local machine.
    #[command(name = "port-open")]
    PortOpen(ports::PortArgs),
    /// Close an active `127.0.0.1` bridge for a port in a local machine.
    #[command(name = "port-close")]
    PortClose(ports::PortArgs),
    /// Pin or unpin a port on a local profile so it auto-forwards whenever it listens.
    #[command(name = "port-pin")]
    PortPin(ports::PortPinArgs),
    /// Coding agents' command lines in the machine, installed checked and pinned.
    #[command(subcommand)]
    Harness(harnesses::HarnessCmd),
    /// Manage the host-side SHA-256-verified harness binary cache.
    #[command(subcommand, name = "harness-cache")]
    HarnessCache(harness_cache::HarnessCacheCmd),
    /// Model providers' API keys for the machine's sessions (kept in the secret store).
    #[command(subcommand)]
    Provider(harnesses::ProviderCmd),
    /// Where the profiles' secrets are kept: the Keychain, 1Password or Bitwarden.
    #[command(subcommand)]
    Secrets(secrets::SecretsCmd),
    /// The agents' requests to the model APIs (ADR 0025).
    Journal(journal::JournalArgs),
    /// Run system health checks, check git/hooks, and clean up orphan secret store items.
    Doctor(doctor::DoctorArgs),
    /// Print a strictly sanitized diagnostic bundle for bug reports.
    #[command(name = "bug-report")]
    BugReport(bug_report::BugReportArgs),
    /// Manage remote Linux KVM servers (ADR 0019).
    #[command(subcommand)]
    Server(server::ServerCmd),
    /// Manage the shared proxy library and bind saved proxies to profiles.
    #[command(subcommand, name = "proxy-lib")]
    ProxyLib(proxy_lib::ProxyLibCmd),
    /// Manage profile folders and profile-to-folder assignments.
    #[command(subcommand)]
    Folder(folder::FolderCmd),
    /// Inspect and configure fail-closed entry hops (ADR 0029).
    #[command(subcommand)]
    Entry(entry::EntryCmd),
    /// Check whether a profile's exit lets its agents' endpoints through (ADR 0022).
    Reach { id: String },
    /// Run a combined isolation and network reachability ready check for a profile.
    Ready(ready::ReadyArgs),
    /// Show recent machine lifecycle and security events for a profile (ADR 0026).
    Events(events::EventsArgs),
    /// Manage saved profile templates.
    #[command(subcommand)]
    Template(template::TemplateCmd),
    /// Export a profile into an encrypted `.anclav` bundle file.
    Export(bundle::ExportArgs),
    /// Import a profile from an encrypted `.anclav` bundle file.
    Import(bundle::ImportArgs),
    /// Decrypt and inspect the manifest of a `.anclav` bundle without importing.
    #[command(name = "inspect-bundle")]
    InspectBundle(bundle::InspectBundleArgs),
    /// List everything anclav wrote on this computer and remove it (asks first).
    Uninstall(uninstall::UninstallArgs),
    /// Time cold starts and warm commands.
    Bench {
        id: String,
        #[arg(long, default_value_t = 5)]
        cold: usize,
        #[arg(long, default_value_t = 20)]
        warm: usize,
    },
}

fn id(s: &str) -> Result<ProfileId> {
    Ok(ProfileId::try_from(s)?)
}

fn main() -> ExitCode {
    match try_main() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("Error: {err:?}");
            ExitCode::FAILURE
        }
    }
}

fn try_main() -> Result<ExitCode> {
    anclav_vmm_protocol::disable_core_dumps();
    let cli = Cli::parse();
    // ssh's ProxyCommand: a pipe to the socket, nothing of the data directory on the fast path.
    if let Cmd::Proxy { socket, profile } = &cli.cmd {
        if let Err(err) = proxy_cmd::run(socket, profile.as_deref()) {
            eprintln!("{err}");
            return Ok(ExitCode::FAILURE);
        }
        return Ok(ExitCode::SUCCESS);
    }
    // Nothing of a data directory is made before it is known to be Anclav's.
    if let Cmd::Uninstall(args) = &cli.cmd {
        uninstall::run(args)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Cmd::NativeHost(native_host::NativeHostArgs { cmd: Some(cmd), .. }) = &cli.cmd {
        native_host::run_manage(cmd)?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut ctx = Ctx::new()?;
    let mut exit_code = ExitCode::SUCCESS;
    match cli.cmd {
        Cmd::ImageImport { dir } => images::import(&ctx, &dir)?,
        Cmd::ImageUpdate(args) => images::update(&ctx, &args)?,
        Cmd::ImageSource(args) => images::set_source(&ctx, &args)?,
        Cmd::New(args) => new_cmd::run(&ctx, &args)?,
        Cmd::Cpus => set::list_cpus(),
        Cmd::List => show::list(&ctx)?,
        Cmd::Show { id: i } => show(&ctx.profile_service().get(&id(&i)?)?),
        Cmd::Rename { id: i, name } => {
            show(&ctx.profile_service().rename(&id(&i)?, &name)?);
            ctx.refresh_ssh_config_if_enabled();
        }
        Cmd::Set(a) => {
            set::run(&ctx, *a)?;
            ctx.refresh_ssh_config_if_enabled();
        }
        Cmd::Encrypt { id: i } => show::show_encrypted(&ctx.encrypt_profile(&id(&i)?)?),
        Cmd::Snapshot(cmd) => snapshot::run(&ctx, cmd)?,
        Cmd::Clone { id: i, name } => {
            show(&ctx.clone_profile(&id(&i)?, name.as_deref())?);
            ctx.refresh_ssh_config_if_enabled();
        }
        Cmd::Rm { id: i, force } => remove_profile(&ctx, &i, force)?,
        Cmd::Start { id: i } => start::run(&ctx, &id(&i)?)?,
        Cmd::Stop { id: i } => ctx.stop(&id(&i)?)?,
        Cmd::Run(args) => exit_code = run_cmd::run(&ctx, &args)?,
        #[cfg(debug_assertions)]
        Cmd::Console { id: i } => console_cmd::run(&ctx, &id(&i)?)?,
        Cmd::LockAll => exit_code = run_lock_all(&ctx)?,
        Cmd::NewCircuit { id: i } => rotate_circuit(&ctx, &i)?,
        Cmd::Ssh { id: i, command } => ssh::exec(&ctx, &ctx.profile_service().get(&id(&i)?)?, &command)?,
        Cmd::Project(cmd) => project::run(&ctx, cmd)?,
        Cmd::HostBuild(cmd) => host_build::run(&ctx, cmd)?,
        Cmd::Harness(cmd) => harnesses::run_harness(&ctx, cmd)?,
        Cmd::HarnessCache(cmd) => harness_cache::run(&ctx, cmd)?,
        Cmd::Process(cmd) => processes::run(&ctx, cmd)?,
        Cmd::Ports { id: i } => ports::list(&ctx, &i)?,
        Cmd::PortOpen(args) => ports::open(&ctx, &args)?,
        Cmd::PortClose(args) => ports::close(&ctx, &args)?,
        Cmd::PortPin(args) => ports::pin(&ctx, &args)?,
        Cmd::Provider(cmd) => harnesses::run_provider(&mut ctx, cmd)?,
        Cmd::Proxy { .. } | Cmd::Uninstall(_) => {}
        Cmd::Secrets(cmd) => secrets::run(&ctx, cmd)?,
        Cmd::Journal(a) => journal::run(&ctx, &a)?,
        Cmd::Doctor(args) => {
            if !doctor::run(&mut ctx, &args)? {
                exit_code = ExitCode::FAILURE;
            }
        }
        Cmd::BugReport(args) => bug_report::run(&ctx, &args)?,
        Cmd::Browser(a) => browser::run(&ctx, a)?,
        Cmd::Files(cmd) => files::run(&ctx, cmd)?,
        Cmd::BrowserSet(a) => browser_set::run(&ctx, a)?,
        Cmd::BrowserUpdate(cmd) => browser_update::run(&ctx, cmd)?,
        Cmd::BrowserAddons(args) => browser_addons::run(&ctx, args)?,
        Cmd::Mcp => mcp::serve_stdio(&ctx)?,
        Cmd::NativeHost(_) => native_host::serve_stdio(&ctx)?,
        Cmd::Server(cmd) => server::run(&ctx, cmd)?,
        Cmd::ProxyLib(cmd) => proxy_lib::run(&ctx, cmd)?,
        Cmd::Folder(cmd) => folder::run(&ctx, cmd)?,
        Cmd::Entry(cmd) => entry::run(&ctx, cmd)?,
        Cmd::Reach { id: i } => reach::run(&ctx, &i)?,
        Cmd::Ready(args) => {
            if !ready::run(&ctx, &args)? {
                exit_code = ExitCode::FAILURE;
            }
        }
        Cmd::Events(a) => events::run(&ctx, &a)?,
        Cmd::Template(cmd) => template::run(&ctx, cmd)?,
        Cmd::Export(args) => bundle::export(&ctx, &args)?,
        Cmd::Import(args) => {
            bundle::import(&ctx, &args)?;
            ctx.refresh_ssh_config_if_enabled();
        }
        Cmd::InspectBundle(args) => bundle::inspect(&ctx, &args)?,
        Cmd::Probe { id: i } => probe::run(&ctx, &ctx.profile_service().get(&id(&i)?)?)?,
        Cmd::Bench { id: i, cold, warm } => {
            bench::run(&ctx, &ctx.profile_service().get(&id(&i)?)?, cold, warm)?;
        }
    }
    Ok(exit_code)
}

fn remove_profile(ctx: &Ctx, raw_id: &str, force: bool) -> Result<()> {
    let pid = id(raw_id)?;
    ctx.delete_profile(&pid, force)?;
    let _ = ctx.server_autostart.forget_profile(&pid);
    let res = host_build::revoke_profile(ctx, &pid);
    ctx.refresh_ssh_config_if_enabled();
    res
}

fn run_lock_all(ctx: &Ctx) -> Result<ExitCode> {
    let outcome = ctx.panic_lock_all()?;
    println!(
        "Stopped {} machine(s) · Locked {} encrypted disk(s)",
        outcome.stopped_machines, outcome.locked_containers
    );
    if outcome.errors.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    for err in &outcome.errors {
        eprintln!("Error: {err}");
    }
    Ok(ExitCode::FAILURE)
}

fn rotate_circuit(ctx: &Ctx, raw_id: &str) -> Result<()> {
    let pid = id(raw_id)?;
    ctx.new_circuit(&pid)?;
    println!("Rotated Tor circuit for {pid}.");
    Ok(())
}

#[cfg(test)]
#[path = "cli_parity_tests.rs"]
mod parity_tests;
#[cfg(test)]
#[path = "cli_parse_tests.rs"]
mod tests;
