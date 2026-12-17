//! One boot of the agent: hello, configure, apply or report ready.

use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::sleep;
use std::time::Duration;

use anclav_domain::GuestAddressing;
use anclav_guest_protocol::{
    BootMode, BrowserState, GuestDevice, GuestMessage, HOST_PORT, HostMessage, PROTOCOL_VERSION, recv, send,
};
use anyhow::{Context, Result};
use vsock::{VMADDR_CID_HOST, VsockStream};

use crate::activity::Activity;
use crate::as_user::AsUser;
use crate::session::Keys;
use crate::user_asks::UserAsks;
use crate::work::Lane;
use crate::{
    accounts_ask, apply, browser, browser_addons, clock, endpoints, harness, harness_stage, host_build_hook,
    network, ports, processes, reclaim, session, session_env, sync, system, trust, workspace_trust, zram,
};

#[path = "dispatch.rs"]
mod dispatch;
use dispatch::{
    answer, browser_what, failed, push_browser_addon, push_browser_data, push_harness_install,
    push_harness_stage, tell, write_endpoints,
};

const CONNECT_ATTEMPTS: u32 = 50;
const CONNECT_PAUSE: Duration = Duration::from_millis(100);

fn connect() -> Result<VsockStream> {
    let mut last = None;
    for _ in 0..CONNECT_ATTEMPTS {
        match VsockStream::connect_with_cid_port(VMADDR_CID_HOST, HOST_PORT) {
            Ok(s) => return Ok(s),
            Err(e) => last = Some(e),
        }
        sleep(CONNECT_PAUSE);
    }
    Err(last.map_or_else(|| anyhow::anyhow!("no attempt made"), Into::into)).context("connect to host")
}

/// What the agent says first: the protocol it speaks, its version, the device
/// applied, that it sets the machine's clock when told and moves files.
fn hello() -> GuestMessage {
    GuestMessage::Hello {
        protocol: PROTOCOL_VERSION,
        agent_version: env!("CARGO_PKG_VERSION").to_owned(),
        applied_revision: apply::applied_revision(),
        sets_clock: true,
        moves_files: true,
    }
}

pub fn run() -> Result<()> {
    let stream = connect()?;
    let mut reader = BufReader::new(stream.try_clone().context("clone vsock stream")?);
    let mut writer = stream;
    send(&mut writer, &hello())?;
    let HostMessage::Configure {
        mode,
        device,
        network,
        environment,
        secrets,
        endpoints: endpoint_list,
        authority,
        host_build,
        codex_no_telemetry,
        accounts,
        browser_tabs,
    } = recv(&mut reader)?
    else {
        anyhow::bail!("host did not send the configuration first");
    };
    match mode {
        BootMode::Provision => run_provision(&mut writer, &device, &network),
        BootMode::Run => {
            if apply::applied_revision() != Some(device.revision) {
                let error = "the device changed since it was applied; provision first".to_owned();
                send(&mut writer, &GuestMessage::Failed { error })?;
                return Ok(());
            }
            if let Err(e) = network::apply_now(&network) {
                let error = format!("network: {e:#}");
                send(&mut writer, &GuestMessage::Failed { error })?;
                return Ok(());
            }
            // Before the sessions' variables, which name it once it is trusted.
            trust::apply_and_tell(&mut writer, authority.as_deref())?;
            // Every non-interactive bash reads the bridge's hook ([`host_build_hook`]).
            let mut environment = environment;
            environment.extend(host_build_hook::bash_env().filter(|_| host_build));
            if let Err(e) = session_env::apply(&environment) {
                let error = format!("session environment: {e:#}");
                send(&mut writer, &GuestMessage::Failed { error })?;
                return Ok(());
            }
            write_endpoints(&endpoint_list, codex_no_telemetry);
            let endpoints_state = Arc::new(Mutex::new(endpoint_list));
            let user = device.user.as_str();
            let owner = system::account(user).ok().map(|(uid, gid, _)| (uid, gid));
            if let Err(e) = host_build_hook::sync_in(Path::new("/"), host_build, owner) {
                eprintln!("guest-agent: host build hook: {e:#}");
            }
            // Before any session: a tool launches the account the profile has.
            accounts_ask::settle_at_boot(user, accounts);
            let keys = Keys::new(secrets);
            // Sessions, the browser and installs report from their own threads:
            // the writer is shared from here.
            let writer = Arc::new(Mutex::new(writer));
            let activity = Activity::new(tell(&writer, |busy| GuestMessage::Activity { busy }));
            let sessions = session::make_login_shell(user)
                .and_then(|()| session::serve(Arc::clone(&keys), user, Arc::clone(&activity)));
            if let Err(e) = sessions {
                return failed(&writer, format!("sessions: {e:#}"));
            }
            // Listening before Ready: the host starts the projects' sync on Ready.
            if let Err(e) = sync::listen(user) {
                return failed(&writer, format!("sync: {e:#}"));
            }
            if let Err(e) = workspace_trust::trust_existing_for_user(user) {
                eprintln!("guest-agent: workspace trust: {e:#}");
            }
            if let Err(e) = ports::start(Arc::clone(&writer)) {
                eprintln!("guest-agent: ports: {e:#}");
            }
            let browser = start_browser(user, &writer, &activity, browser_tabs);
            let addon_user = Arc::new(AsUser::new(user)?);
            let as_user = UserAsks::new(user, &writer, &activity);
            as_user.sweep_accounts();
            send(
                &mut *writer.lock().unwrap_or_else(PoisonError::into_inner),
                &GuestMessage::Ready,
            )?;
            zram::enable_in_background();
            let around = Around {
                user: device.user.as_str(),
                keys: &keys,
                browser: browser.as_ref(),
                addon_user: &addon_user,
                as_user: &as_user,
                activity: &activity,
                endpoints: &endpoints_state,
                codex_no_telemetry,
            };
            serve_host(&mut reader, &writer, &around)
        }
    }
}

/// The profile's browser, reporting its state (and its tabs when the host
/// takes them) to the host; none when the machine has no browser.
fn start_browser(
    user: &str,
    writer: &Arc<Mutex<VsockStream>>,
    activity: &Arc<Activity>,
    with_tabs: bool,
) -> Option<Arc<browser::Browser>> {
    let to_host = tell(writer, |state| GuestMessage::Browser { state });
    let in_use = Arc::clone(activity);
    let report: browser::Report = Arc::new(move |state| {
        in_use.browser(matches!(state, BrowserState::Running { .. }));
        to_host(state);
    });
    let tabs = with_tabs.then(|| tell(writer, |update| GuestMessage::Tabs { update }));
    browser::Browser::new(user, report, tabs)
        .inspect_err(|e| eprintln!("guest-agent: no browser: {e:#}"))
        .ok()
}

/// Provisions the profile's device and powers off; failures are reported to the
/// host without returning an error (which would make systemd restart and loop).
fn run_provision(writer: &mut VsockStream, device: &GuestDevice, network: &GuestAddressing) -> Result<()> {
    match apply::apply(device, network) {
        Ok(()) => {
            send(
                writer,
                &GuestMessage::Applied {
                    revision: device.revision,
                },
            )?;
            system::power_off()
        }
        Err(e) => {
            let error = format!("{e:#}");
            eprintln!("guest-agent: {error}");
            send(writer, &GuestMessage::Failed { error })?;
            Ok(())
        }
    }
}

/// What the host's asks work on.
#[derive(Clone, Copy)]
struct Around<'a> {
    user: &'a str,
    keys: &'a Keys,
    browser: Option<&'a Arc<browser::Browser>>,
    addon_user: &'a Arc<AsUser>,
    as_user: &'a UserAsks,
    activity: &'a Arc<Activity>,
    endpoints: &'a Arc<Mutex<Vec<anclav_domain::Endpoint>>>,
    codex_no_telemetry: bool,
}

fn push_harness_remove(
    harness_lane: &Lane,
    writer: &Arc<Mutex<VsockStream>>,
    request: u64,
    around: &Around,
    packages: Vec<anclav_domain::PlainName>,
    environment: Vec<anclav_domain::EnvVar>,
) {
    let endpoints_state = Arc::clone(around.endpoints);
    let codex_no_telemetry = around.codex_no_telemetry;
    answer(
        harness_lane,
        "remove",
        writer,
        request,
        around.activity,
        move |_| {
            harness::remove(&packages)?;
            session_env::apply(&environment)?;
            let current = endpoints_state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            write_endpoints(&current, codex_no_telemetry);
            Ok(0)
        },
    );
}

fn spawn_models_ask(writer: &Arc<Mutex<VsockStream>>, request: u64, ask: anclav_domain::ModelsAsk) {
    let writer = Arc::clone(writer);
    std::thread::spawn(move || {
        let result = endpoints::models(&ask);
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&mut *w, &GuestMessage::Models { request, result });
    });
}

/// The stream stays open: the host sees the agent go away if the guest dies, asks
/// for power-off, the browser, installs and the sessions' keys through it. This
/// loop only hands the work over (`work`): the browser's on its lane (its data
/// too: neither is worked on during the other), installs and removals on theirs,
/// the files and the accounts on theirs, as the user (`user_asks`), each
/// answered when done; so it reads every
/// ask as it comes, whatever hangs.
fn serve_host(
    reader: &mut BufReader<VsockStream>,
    writer: &Arc<Mutex<VsockStream>>,
    around: &Around,
) -> Result<()> {
    let Around {
        user,
        keys,
        browser,
        addon_user,
        as_user,
        activity,
        endpoints: endpoints_state,
        codex_no_telemetry,
    } = *around;
    let browser_lane = Lane::new("browser-lane")?;
    let addons = Arc::new(browser_addons::AddonTransfers::default());
    let harness_lane = Lane::new("harness-lane")?;
    let harness_stages = Arc::new(harness_stage::HarnessStages::default());
    let watch = processes::Watch::default();
    loop {
        match recv::<HostMessage>(reader)? {
            // Bounded: the browser has its own few seconds to save what it holds.
            HostMessage::PowerOff => {
                eprintln!("guest-agent: power off");
                if let Some(b) = browser {
                    b.close(browser::QUIT_LIMIT);
                }
                return system::power_off();
            }
            HostMessage::Browser { command } => {
                if let Some(b) = browser.map(Arc::clone) {
                    browser_lane.push(browser_what(&command), browser::ASK_LIMIT, move |deadline| {
                        b.handle(command, deadline)
                    });
                }
            }
            HostMessage::BrowserData { request, ask } => {
                push_browser_data(&browser_lane, browser, writer, request, ask);
            }
            HostMessage::BrowserAddonInstall { request, ask } => {
                push_browser_addon(&browser_lane, browser, addon_user, &addons, writer, request, ask);
            }
            ask @ (HostMessage::Files { .. } | HostMessage::Accounts { .. }) => as_user.ask(ask)?,
            HostMessage::Reclaim => reclaim::soon(),
            HostMessage::Clock { unix_ms } => clock::set(unix_ms),
            ask @ (HostMessage::Processes { .. } | HostMessage::Signal { .. }) => {
                processes::ask(&watch, &ask, writer)?;
            }
            HostMessage::Configure { .. } => {}
            HostMessage::Secrets { secrets } => {
                keys.replace(secrets);
                eprintln!("guest-agent: the sessions' keys replaced");
            }
            HostMessage::Endpoints { endpoints } => {
                endpoints_state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone_from(&endpoints);
                write_endpoints(&endpoints, codex_no_telemetry);
            }
            HostMessage::Models { request, ask } => spawn_models_ask(writer, request, ask),
            HostMessage::Install {
                request,
                packages,
                environment,
            } => push_harness_install(
                &harness_lane,
                writer,
                request,
                activity,
                user,
                packages,
                environment,
                endpoints_state,
                codex_no_telemetry,
            ),
            HostMessage::HarnessStage { request, ask } => push_harness_stage(
                &harness_lane,
                &harness_stages,
                writer,
                request,
                activity,
                user,
                ask,
                endpoints_state,
                codex_no_telemetry,
            ),
            HostMessage::Remove {
                request,
                packages,
                environment,
            } => push_harness_remove(&harness_lane, writer, request, around, packages, environment),
        }
    }
}
