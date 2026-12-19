//! The guest agent's channel: answers its hello with the profile's device, turns its
//! reports into phases, and carries the host's asks: power-off, the sessions' keys,
//! installs (answered when the guest is done).

use std::collections::HashMap;
#[cfg(test)]
use std::io::BufReader;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{
    AccountAnswer, AddonAnswer, BootAccounts, DataAnswer, DataRefusal, Endpoint, Fault, FileAnswer,
    FileRefusal, HarnessStageAnswer, ModelId, SecretVar, SignalRefusal,
};
use anclav_guest_protocol::{BootMode, BrowserCommand, GuestCapabilities, HostMessage, WireError, send};
#[cfg(test)]
use anclav_guest_protocol::{GuestMessage, PROTOCOL_VERSION, recv};
#[cfg(test)]
use anclav_vmm_protocol::Phase;
use anclav_vmm_protocol::VmSpec;

use crate::activity::Book;
use crate::idle::Idle;
use crate::status::StatusBoard;

/// Bounded write timeout on the accepted guest channel so a wedged guest cannot deadlock `AgentLink::conn`.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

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
    /// Forward-compatible protocol-13 capabilities advertised in `Hello`.
    computer_tools_cap: AtomicBool,
    harness_stage_cap: AtomicBool,
    browser_addon_cap: AtomicBool,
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
/// agent always ends up with the newest keys, endpoints, and enabled computer tools.
#[derive(Debug, Default)]
struct Conn {
    writer: Option<UnixStream>,
    /// What every connection of the agent is configured with (the agent restarts,
    /// the guest reboots): the keys the VMM started with until the person changes
    /// them.
    secrets: Vec<SecretVar>,
    /// The endpoints, kept the same way.
    endpoints: Vec<Endpoint>,
    /// Enabled computer tool names (ADR 0038), kept the same way.
    computer_tools: Vec<String>,
    /// Monotonic generation of the last applied `computer_tools` update (T5-05).
    tools_gen: u64,
}

impl AgentLink {
    /// A link whose agent's sessions get `secrets`, harnesses `endpoints`, and
    /// enabled `computer_tools` until they are changed.
    pub fn new(secrets: Vec<SecretVar>, endpoints: Vec<Endpoint>, computer_tools: Vec<String>) -> Self {
        Self {
            conn: Mutex::new(Conn {
                writer: None,
                secrets,
                endpoints,
                computer_tools,
                tools_gen: 0,
            }),
            ..Self::default()
        }
    }

    pub fn power_off(&self) -> bool {
        self.tell(&HostMessage::PowerOff)
    }
    pub fn reclaim(&self) -> bool {
        self.tell(&HostMessage::Reclaim)
    }
    pub fn browser(&self, command: BrowserCommand) -> bool {
        self.tell(&HostMessage::Browser { command })
    }
    pub fn tell(&self, message: &HostMessage) -> bool {
        self.conn().tell(message)
    }
    pub fn supports_computer_tools(&self) -> bool {
        self.computer_tools_cap.load(Ordering::Acquire)
    }
    pub fn supports_harness_stage(&self) -> bool {
        self.harness_stage_cap.load(Ordering::Acquire)
    }
    pub fn supports_browser_addon(&self) -> bool {
        self.browser_addon_cap.load(Ordering::Acquire)
    }

    /// Updates stored computer tools and pushes `HostMessage::ComputerTools` only
    /// when the connected guest advertised `computer_tools` support in `Hello`.
    pub fn set_computer_tools_if_supported(&self, generation: u64, tools: Vec<String>) -> bool {
        let mut conn = self.conn();
        if generation < conn.tools_gen {
            return false;
        }
        conn.tools_gen = generation;
        let pushed =
            self.supports_computer_tools() && conn.tell(&HostMessage::ComputerTools { tools: tools.clone() });
        conn.computer_tools = tools;
        pushed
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
        let _ = writer.set_write_timeout(Some(WRITE_TIMEOUT));
        self.set_capabilities(GuestCapabilities::ALL);
        self.conn().writer = Some(writer);
    }

    #[cfg(test)]
    pub fn set_capabilities_for_test(&self, caps: GuestCapabilities) {
        self.set_capabilities(caps);
    }

    fn set_capabilities(&self, caps: GuestCapabilities) {
        self.computer_tools_cap
            .store(caps.computer_tools, Ordering::Release);
        self.harness_stage_cap
            .store(caps.harness_stage, Ordering::Release);
        self.browser_addon_cap
            .store(caps.browser_addon, Ordering::Release);
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Sender<Answer>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn answered(&self, request: u64, answer: Answer) {
        if let Some(tx) = self.waiting().remove(&request) {
            let _ = tx.send(answer);
        }
    }

    /// Configures a newly connected agent with the keys, endpoints, and enabled computer
    /// tools as they are now, and sends it what is asked from then on.
    fn connected(&self, mut writer: UnixStream, configure: &Configure) -> Result<(), WireError> {
        let _ = writer.set_write_timeout(Some(WRITE_TIMEOUT));
        let mut conn = self.conn();
        send(
            &mut writer,
            &configure(
                conn.secrets.clone(),
                conn.endpoints.clone(),
                conn.computer_tools.clone(),
            ),
        )?;
        conn.writer = Some(writer);
        Ok(())
    }

    fn gone(&self) {
        self.sets_clock.store(false, Ordering::Release);
        self.moves_files.store(false, Ordering::Release);
        self.set_capabilities(GuestCapabilities::default());
        self.conn().writer = None;
        // Whoever waits hears that the agent went away.
        self.waiting().clear();
    }
}

impl Conn {
    /// Tells a connected agent; one that cannot hear is going, and its next
    /// connection is configured with what is kept.
    fn tell(&mut self, message: &HostMessage) -> bool {
        let Some(w) = self.writer.as_mut() else {
            return false;
        };
        if send(w, message).is_ok() {
            true
        } else {
            self.writer = None;
            false
        }
    }
}

/// The answer to a request was another request's kind.
const ANOTHER: &str = "the guest answered another request";

/// Builds the configuration of an agent's connection from the sessions' keys,
/// endpoints, and enabled computer tool names.
pub type Configure = dyn Fn(Vec<SecretVar>, Vec<Endpoint>, Vec<String>) -> HostMessage;

/// What the agent is told on every connection: the mode, the device, the network,
/// the environment of its sessions and, when it runs, the person's keys, endpoints,
/// and enabled computer tool names.
pub fn configure(
    spec: &VmSpec,
    secrets: Vec<SecretVar>,
    endpoints: Vec<Endpoint>,
    computer_tools: Vec<String>,
    authority: Option<String>,
) -> HostMessage {
    let runs = spec.boot == BootMode::Run;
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
        // A provisioning boot runs nothing of the person's: no keys, no endpoints, no tools.
        secrets: if runs { secrets } else { Vec::new() },
        endpoints: if runs { endpoints } else { Vec::new() },
        authority: authority.filter(|_| runs),
        computer_tools: if runs { computer_tools } else { Vec::new() },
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

#[path = "guest_asks.rs"]
mod asks;
#[path = "guest_session.rs"]
mod session;

use self::session::session;

#[cfg(test)]
#[path = "guest_tests.rs"]
mod tests;
