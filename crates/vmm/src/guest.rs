//! The guest agent's channel: answers its hello with the profile's device, turns its
//! reports into phases, and carries the host's asks: power-off, the sessions' keys,
//! installs (answered when the guest is done).

use std::collections::HashMap;
use std::io::BufReader;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{
    AccountAnswer, AddonAnswer, BootAccounts, DataAnswer, DataRefusal, Endpoint, Fault, FileAnswer,
    FileRefusal, HarnessStageAnswer, ModelId, SecretVar, SignalRefusal, TabsReceiver,
};
use anclav_guest_protocol::{
    BootMode, BrowserCommand, BrowserState, GuestMessage, HostMessage, PROTOCOL_VERSION, WireError, recv,
    recv_guest, send,
};
use anclav_vmm_protocol::{Phase, VmSpec};

use crate::activity::Book;
use crate::idle::Idle;
use crate::status::StatusBoard;

/// Host subsystems wired into the guest agent channel.
#[derive(Debug)]
pub struct Use {
    pub idle: Arc<Idle>,
    pub book: Arc<Book>,
    /// Whether the agent trusts the machine's authority (ADR 0025): the journal
    /// reads connections only then.
    pub trusted: Arc<AtomicBool>,
    /// Host-side port bridge updated whenever the guest reports listening servers.
    pub ports: Arc<crate::port_forward::PortManager>,
}

/// The agent's stream while it is connected, the sessions' keys as they are now,
/// and the asks waiting for the agent's answer.
#[derive(Debug, Default)]
pub struct AgentLink {
    conn: Mutex<Conn>,
    waiting: Mutex<HashMap<u64, Sender<Answer>>>,
    next: AtomicU64,
    /// Who watches the guest's processes.
    pub processes: crate::processes::Watchers,
    /// The connected agent sets the machine's clock when told (its hello said so).
    sets_clock: AtomicBool,
    /// The connected agent moves files between folders (its hello said so).
    moves_files: AtomicBool,
}

/// What the agent answers a request with.
#[derive(Debug)]
enum Answer {
    Done(Result<u64, String>),
    HarnessStage(Result<HarnessStageAnswer, String>),
    Data(Result<DataAnswer, DataRefusal>),
    Addon(Result<AddonAnswer, DataRefusal>),
    Models(Result<Vec<ModelId>, String>),
    Files(Result<FileAnswer, FileRefusal>),
    Accounts(Result<AccountAnswer, String>),
    Signalled(Result<(), SignalRefusal>),
}

/// Why a request has no answer to pass on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unanswered {
    /// The agent did not answer within the request's limit.
    Late,
    /// The guest's or the link's words: it failed, or the agent is gone.
    Said(String),
}

/// Under one lock: a change of keys and an agent connecting never cross, so the
/// agent always ends up with the newest keys.
#[derive(Debug, Default)]
struct Conn {
    writer: Option<UnixStream>,
    /// What every connection of the agent is configured with (the agent restarts,
    /// the guest reboots): the keys the VMM started with until the person changes
    /// them.
    secrets: Vec<SecretVar>,
    /// The endpoints, kept the same way.
    endpoints: Vec<Endpoint>,
}

impl AgentLink {
    /// A link whose agent's sessions get `secrets` and whose harnesses `endpoints`
    /// until they are changed.
    pub fn new(secrets: Vec<SecretVar>, endpoints: Vec<Endpoint>) -> Self {
        Self {
            conn: Mutex::new(Conn {
                writer: None,
                secrets,
                endpoints,
            }),
            ..Self::default()
        }
    }

    /// The sessions' keys from now on: told to the agent when it is connected,
    /// kept for its next connection either way.
    pub fn set_secrets(&self, secrets: Vec<SecretVar>) {
        let mut conn = self.conn();
        conn.tell(&HostMessage::Secrets {
            secrets: secrets.clone(),
        });
        conn.secrets = secrets;
    }

    /// The endpoints as they are now.
    pub fn endpoints(&self) -> Vec<Endpoint> {
        self.conn().endpoints.clone()
    }

    /// The endpoints from now on, as the keys are.
    pub fn set_endpoints(&self, endpoints: Vec<Endpoint>) {
        let mut conn = self.conn();
        conn.tell(&HostMessage::Endpoints {
            endpoints: endpoints.clone(),
        });
        conn.endpoints = endpoints;
    }

    /// Asks the agent to power the guest off. False when no agent is connected.
    pub fn power_off(&self) -> bool {
        self.tell(&HostMessage::PowerOff)
    }

    /// Asks the agent to give the host back what memory it can. False when no
    /// agent is connected.
    pub fn reclaim(&self) -> bool {
        self.tell(&HostMessage::Reclaim)
    }

    /// Passes a browser command to the agent. False when no agent is connected.
    pub fn browser(&self, command: BrowserCommand) -> bool {
        self.tell(&HostMessage::Browser { command })
    }

    /// Sends a message that has no answer; false when no agent is connected.
    pub fn tell(&self, message: &HostMessage) -> bool {
        self.conn()
            .writer
            .as_mut()
            .is_some_and(|w| send(w, message).is_ok())
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Conn> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends the message `make` builds for a new request and waits for its answer.
    /// One not answered in time is logged: the agent's journal says why.
    fn request(
        &self,
        make: impl FnOnce(u64) -> HostMessage,
        timeout: Duration,
    ) -> Result<Answer, Unanswered> {
        let request = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.waiting().insert(request, tx);
        if !self.tell(&make(request)) {
            self.waiting().remove(&request);
            return Err(Unanswered::Said("the guest agent is not connected".into()));
        }
        let answer = rx.recv_timeout(timeout);
        self.waiting().remove(&request);
        match answer {
            Ok(answer) => Ok(answer),
            Err(RecvTimeoutError::Timeout) => {
                crate::diag::diag!(
                    "the guest did not answer request {request} within {} s",
                    timeout.as_secs()
                );
                Err(Unanswered::Late)
            }
            Err(RecvTimeoutError::Disconnected) => Err(Unanswered::Said("the guest agent went away".into())),
        }
    }

    #[cfg(test)]
    pub fn connected_for_test(&self, writer: UnixStream) {
        self.conn().writer = Some(writer);
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Sender<Answer>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answered(&self, request: u64, answer: Answer) {
        if let Some(tx) = self.waiting().remove(&request) {
            let _ = tx.send(answer);
        }
    }

    /// Configures a newly connected agent with the keys and endpoints as they are
    /// now, and sends it what is asked from then on.
    fn connected(&self, mut writer: UnixStream, configure: &Configure) -> Result<(), WireError> {
        let mut conn = self.conn();
        send(
            &mut writer,
            &configure(conn.secrets.clone(), conn.endpoints.clone()),
        )?;
        conn.writer = Some(writer);
        Ok(())
    }

    fn gone(&self) {
        self.sets_clock.store(false, Ordering::Release);
        self.moves_files.store(false, Ordering::Release);
        self.conn().writer = None;
        // Whoever waits hears that the agent went away.
        self.waiting().clear();
    }
}

impl Conn {
    /// Tells a connected agent; one that cannot hear is going, and its next
    /// connection is configured with what is kept.
    fn tell(&mut self, message: &HostMessage) {
        if let Some(w) = self.writer.as_mut()
            && send(w, message).is_err()
        {
            self.writer = None;
        }
    }
}

/// The answer to a request was another request's kind.
const ANOTHER: &str = "the guest answered another request";

/// Builds the configuration of an agent's connection from the sessions' keys and
/// the endpoints.
pub type Configure = dyn Fn(Vec<SecretVar>, Vec<Endpoint>) -> HostMessage;

/// What the agent is told on every connection: the mode, the device, the network,
/// the environment of its sessions and, when it runs, the person's keys and
/// endpoints.
pub fn configure(
    spec: &VmSpec,
    secrets: Vec<SecretVar>,
    endpoints: Vec<Endpoint>,
    authority: Option<String>,
) -> HostMessage {
    let runs = spec.boot == BootMode::Run;
    let host_build = runs
        && spec
            .host_build
            .as_ref()
            .is_some_and(|hb| hb.effective_mode().is_enabled());
    let codex_no_telemetry = runs
        && spec
            .network
            .blocked
            .iter()
            .any(|b| b.preset.as_deref() == Some("codex"));
    HostMessage::Configure {
        mode: spec.boot,
        device: spec.device.clone(),
        network: spec.network.addressing,
        environment: spec.environment.clone(),
        // A provisioning boot runs nothing of the person's: no keys, no endpoints.
        secrets: if runs { secrets } else { Vec::new() },
        endpoints: if runs { endpoints } else { Vec::new() },
        authority: authority.filter(|_| runs),
        host_build,
        codex_no_telemetry,
        accounts: if runs {
            spec.accounts.clone()
        } else {
            BootAccounts::default()
        },
        browser_tabs: runs,
    }
}

pub fn serve(
    listener: &UnixListener,
    board: &Arc<StatusBoard>,
    link: &AgentLink,
    used: &Use,
    configure: &Configure,
) {
    for conn in listener.incoming().flatten() {
        let result = session(&conn, board, link, used, configure);
        link.gone();
        used.ports.close_all();
        // An install the agent did not finish is over.
        board.set_install(None);
        // Flush the connection log as the guest shuts down; the exit stays for
        // reconnects until orderly stop / VMM exit / runtime reaper (ADR 0035).
        crate::network::flush_log();
        // What ran in the machine ended with its agent; its days are written now.
        used.book.finish();
        if let Err(e) = result
            && !matches!(e, WireError::Closed)
        {
            board.fail(Fault::AgentSilent, &format!("guest channel: {e}"));
        }
    }
}

fn session(
    conn: &UnixStream,
    board: &Arc<StatusBoard>,
    link: &AgentLink,
    used: &Use,
    configure: &Configure,
) -> Result<(), WireError> {
    let mut reader = BufReader::new(conn.try_clone()?);
    let writer = conn.try_clone()?;
    let GuestMessage::Hello {
        protocol,
        applied_revision,
        sets_clock,
        moves_files,
        ..
    } = recv(&mut reader)?
    else {
        board.fail(Fault::AgentSilent, "guest agent did not say hello");
        return Ok(());
    };
    if protocol != PROTOCOL_VERSION {
        board.fail(
            Fault::AgentProtocol,
            &format!("guest agent speaks protocol {protocol}, host {PROTOCOL_VERSION}"),
        );
        return Ok(());
    }
    board.set(Phase::Booting, |s| s.applied_revision = applied_revision);
    // A new agent trusts nothing until it says so.
    used.trusted.store(false, Ordering::Release);
    link.connected(writer, configure)?;
    link.sets_clock.store(sets_clock, Ordering::Release);
    link.moves_files.store(moves_files, Ordering::Release);
    // Watched before this agent connected: it samples from now on.
    if let Some(ask) = link.processes.wanted() {
        link.tell(&ask);
    }
    // This connection's pictures of the browser's tabs.
    let mut tabs = TabsReceiver::default();
    loop {
        let Some(message) = recv_guest(&mut reader)? else {
            continue;
        };
        match message {
            GuestMessage::Applied { revision } => {
                board.set(Phase::Applied, |s| s.applied_revision = Some(revision));
            }
            // Sent on `Ready` so a right clock is not stepped back by start-up time.
            GuestMessage::Ready => {
                board.set(Phase::Ready, |_| {});
                used.idle.ready();
                link.set_clock();
            }
            // Legacy binary busy / duplicate Hello: decoded for wire compatibility only.
            GuestMessage::Activity { .. } | GuestMessage::Hello { .. } => {}
            GuestMessage::Trusted => used.trusted.store(true, Ordering::Release),
            // The guest's words: the log's only, never the person's.
            GuestMessage::Failed { error } => board.fail(Fault::AgentFailed, &error),
            GuestMessage::Browser { state } => {
                used.idle
                    .set_browser_running(matches!(state, BrowserState::Running { .. }));
                board.set_browser(state);
            }
            GuestMessage::Done { request, result } => {
                board.set_install(None);
                link.answered(request, Answer::Done(result));
            }
            GuestMessage::HarnessStage { request, result } => {
                if result.is_err() || matches!(result, Ok(HarnessStageAnswer::Installed { .. })) {
                    board.set_install(None);
                }
                link.answered(request, Answer::HarnessStage(result));
            }
            GuestMessage::Progress { progress, .. } => board.set_install(Some(progress)),
            GuestMessage::BrowserData { request, result } => link.answered(request, Answer::Data(result)),
            GuestMessage::BrowserAddon { request, result } => link.answered(request, Answer::Addon(result)),
            GuestMessage::Models { request, result } => link.answered(request, Answer::Models(result)),
            GuestMessage::Files { request, result } => link.answered(request, Answer::Files(result)),
            GuestMessage::Accounts { request, result } => link.answered(request, Answer::Accounts(result)),
            GuestMessage::Processes { sample } => link.processes.sample(sample),
            GuestMessage::Signalled { request, result } => link.answered(request, Answer::Signalled(result)),
            GuestMessage::Ports { ports } => used.ports.update_detected(ports),
            GuestMessage::Tabs { update } => board.set_tabs(tabs.take(update)),
        }
    }
}

#[path = "guest_asks.rs"]
mod asks;

#[cfg(test)]
#[path = "guest_tests.rs"]
mod tests;
