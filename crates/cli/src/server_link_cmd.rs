//! `anclav server-link`: a machine's server link (ADR 0034, 0035), started by
//! a machine's start with the secrets it needs on its stdin. It reads the kept
//! servers (their ways), never the secret store, and ends with its machine or
//! when the server's way changes.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anclav_domain::{ServerId, ServerSecrets};
use anclav_remote::{GivenSecrets, SshRemote, machine_alive, serve_link};
use anclav_store_fs::{FsServers, Layout};
use anclav_vmm_protocol::server_link::LinkRole;
use anyhow::{Context, Result};
use zeroize::Zeroizing;

#[derive(clap::Args)]
pub(crate) struct ServerLinkArgs {
    #[arg(long)]
    pub run: PathBuf,
    #[arg(long)]
    pub server: String,
    #[arg(long)]
    pub role: String,
    /// PID of the process that started this link; checked before the VMM holds `run`.
    #[arg(long)]
    pub starter: Option<u32>,
}

pub(crate) fn run(args: &ServerLinkArgs) -> Result<()> {
    let run_dir = args.run.as_path();
    anclav_vmm_protocol::disable_core_dumps();
    let role = LinkRole::parse(&args.role).context("the link's role is exit or entry")?;
    let server = ServerId::try_from(args.server.as_str())?;
    let mut text = Zeroizing::new(String::new());
    std::io::stdin()
        .read_to_string(&mut text)
        .context("read the link's secrets")?;
    let given: BTreeMap<String, ServerSecrets> =
        serde_json::from_str(&text).context("read the link's secrets")?;
    drop(text);
    let given = GivenSecrets::new(given);
    let layout = Layout::from_env();
    let servers = FsServers::new(layout);
    let pinned = servers.clone();
    let tor_run = run_dir.to_owned();
    // The link's own connections to the servers it goes through, apart from
    // the app's: a short folder of its own keeps ssh's socket paths short.
    let scope = run_dir.join(format!("link-{}", role.as_str()));
    let own_run = anclav_remote::short_run_dir(&scope).unwrap_or(scope);
    let person = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let me = std::env::current_exe().context("locate this binary")?;
    let remote = Arc::new(
        SshRemote::new(me, own_run, person, move |id| pinned.known_hosts(id))
            .with_tor_state(move |id| FsServers::link_tor_state(&tor_run, id))
            .with_servers(servers.clone(), given.clone()),
    );
    // Started by the machine's start: prefer explicit --starter so reparenting
    // to PID 1 / a subreaper before exec can never look like a live starter.
    let starter = args.starter.unwrap_or_else(std::os::unix::process::parent_id);
    let (since, seen) = (Instant::now(), Cell::new(false));
    let alive = || machine_alive(run_dir, since, starter, &seen);
    serve_link(&remote, servers, given, run_dir, &server, role, &alive).map_err(anyhow::Error::from_boxed)
}
