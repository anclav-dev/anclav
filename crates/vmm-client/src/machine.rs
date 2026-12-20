//! A running machine's calls through its run folder's control socket, the
//! same for a machine here and for one on a server whose socket is forwarded:
//! each is the use cases' port call, answered «not running» when no VMM is
//! there, and «too old» when one is but closes a request it does not know.

use std::io::BufReader;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use anclav_app::{
    AdapterError, BrowserRequest, EnabledToolPlan, IdlePolicy, ProcessFeed, ProjectPlan, VmmTooOld,
};
use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, Answer, BrowserTabs, DataAnswer, DataAsk, DataRefusal,
    Endpoint, EnvVar, ExitAddress, ExitPin, FileAnswer, FileAsk, FileRefusal, Grant, GuestVersion,
    HarnessStageAnswer, HarnessStageAsk, HostBuildMode, IdleReason, Install, ModelId, ModelsAsk, PlainName,
    ProcessDetail, ProcessSample, ProcessSignal, ProfileId, SecretVar, SignalRefusal, SyncReport, ToolAsk,
    ToolRun,
};
use anclav_guest_protocol::{recv, send};
use anclav_vmm_protocol::{CONTROL_VERSION, ControlRequest, ControlResponse, VmStatus};

use crate::{control, spec, status};

type Result<T> = std::result::Result<T, AdapterError>;

/// Profile `id`'s machine, reached through `dir`.
#[derive(Debug, Clone)]
pub struct Machine<'a> {
    pub id: &'a ProfileId,
    pub dir: PathBuf,
}

impl Machine<'_> {
    /// A running machine's answer. With none: «not running» when no VMM is
    /// there; [`VmmTooOld`] when one still answers a status request naming an
    /// older [`CONTROL_VERSION`] (built before this request existed); a plain
    /// error when a current one closed the request (a stop's last sync, a
    /// failure of its own), never «started by an older version».
    fn answered<T>(&self, answer: Option<T>) -> Result<T> {
        match answer {
            Some(answer) => Ok(answer),
            None => match control::request(&self.dir, &ControlRequest::Status) {
                Ok(Some(status)) if status.version < CONTROL_VERSION => {
                    Err(Box::new(VmmTooOld(self.id.clone())))
                }
                Ok(Some(_)) => {
                    Err(format!("the machine of {} closed the request without an answer", self.id).into())
                }
                _ => Err(format!("{} is not running", self.id).into()),
            },
        }
    }

    fn status_of(&self, req: &ControlRequest) -> Result<Option<VmStatus>> {
        control::request(&self.dir, req)
    }

    pub fn wait_settled(&self, timeout: Duration) -> Result<Option<VmStatus>> {
        let timeout_ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        self.status_of(&ControlRequest::WaitSettled { timeout_ms })
    }

    pub fn browser(&self, request: &BrowserRequest) -> Result<()> {
        let req = ControlRequest::Browser {
            command: status::browser_command(request),
        };
        self.answered(self.status_of(&req)?).map(|_| ())
    }

    pub fn browser_data(&self, ask: DataAsk) -> Result<std::result::Result<DataAnswer, DataRefusal>> {
        self.answered(control::browser_data(&self.dir, ask)?)
    }

    pub fn browser_addon(&self, ask: AddonAsk) -> Result<std::result::Result<AddonAnswer, DataRefusal>> {
        self.answered(control::browser_addon(&self.dir, ask)?)
    }

    pub fn set_projects(&self, projects: &[ProjectPlan]) -> Result<()> {
        let req = ControlRequest::Projects {
            projects: spec::projects(projects),
        };
        self.answered(self.status_of(&req)?).map(|_| ())
    }

    /// Tells a running machine the host build bridge's mode the person set.
    pub fn set_host_build_mode(&self, mode: HostBuildMode) -> Result<()> {
        let req = ControlRequest::HostBuildMode { mode };
        self.answered(self.status_of(&req)?).map(|_| ())
    }

    /// Updates enabled computer tools and read-only library/SDK roots on a running machine.
    pub fn set_computer_tools(&self, tools: &[EnabledToolPlan], read_roots: &[PathBuf]) -> Result<()> {
        let req = ControlRequest::ComputerTools {
            enabled_tools: spec::enabled_tools(tools),
            read_roots: read_roots.to_vec(),
        };
        self.answered(control::ok(&self.dir, &req)?)
    }

    /// Updates a computer tool's stored/session grant on a running machine.
    pub fn set_tool_grant(&self, tool_id: &str, grant: Grant) -> Result<()> {
        let req = ControlRequest::ToolGrant {
            tool_id: tool_id.to_owned(),
            grant,
        };
        self.answered(control::ok(&self.dir, &req)?)
    }

    /// Lists open computer-tool permission asks waiting in VMM memory.
    pub fn tool_asks(&self) -> Result<Vec<ToolAsk>> {
        control::tool_asks(&self.dir)
    }

    /// Delivers the person's answer to an open computer-tool permission ask.
    pub fn answer_tool_ask(&self, ask_id: &str, answer: Answer) -> Result<()> {
        let req = ControlRequest::AnswerToolAsk {
            ask_id: ask_id.to_owned(),
            answer,
        };
        self.answered(control::ok(&self.dir, &req)?)
    }

    /// Drains completed or denied computer-tool run records from VMM memory.
    pub fn drain_tool_runs(&self) -> Result<Vec<ToolRun>> {
        control::drain_tool_runs(&self.dir)
    }

    pub fn accept_file(&self, project: &str, path: &str, hash: &str) -> Result<()> {
        let req = ControlRequest::Accept {
            project: project.to_owned(),
            path: path.to_owned(),
            hash: hash.to_owned(),
        };
        self.answered(self.status_of(&req)?).map(|_| ())
    }

    pub fn guest_version(&self, project: &str, path: &str) -> Result<GuestVersion> {
        self.answered(control::guest_version(&self.dir, project, path)?)
    }

    pub fn install(&self, packages: &[Install], environment: &[EnvVar]) -> Result<u64> {
        let req = ControlRequest::Install {
            packages: packages.to_vec(),
            environment: environment.to_vec(),
        };
        self.answered(control::guest_software(&self.dir, &req)?)
    }

    pub fn harness_stage(&self, ask: HarnessStageAsk) -> Result<HarnessStageAnswer> {
        self.answered(control::harness_stage(&self.dir, ask)?)
    }

    pub fn uninstall(&self, packages: &[PlainName], environment: &[EnvVar]) -> Result<()> {
        let req = ControlRequest::Uninstall {
            packages: packages.to_vec(),
            environment: environment.to_vec(),
        };
        self.answered(control::guest_software(&self.dir, &req)?)
            .map(|_| ())
    }

    pub fn set_idle(&self, idle: IdlePolicy) -> Result<bool> {
        let req = ControlRequest::Idle {
            policy: spec::idle(idle),
        };
        control::apply(&self.dir, &req)
    }

    pub fn touch_activity(&self, reason: IdleReason) -> Result<()> {
        let _ = control::apply(&self.dir, &ControlRequest::TouchActivity { reason })?;
        Ok(())
    }

    pub fn snooze_idle(&self, duration: Duration) -> Result<bool> {
        let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        Ok(self.status_of(&ControlRequest::Snooze { duration_ms })?.is_some())
    }

    pub fn browser_viewer(&self, active: bool) -> Result<()> {
        let _ = control::apply(&self.dir, &ControlRequest::BrowserViewer { active })?;
        Ok(())
    }

    pub fn set_exit_pin(&self, pin: &ExitPin) -> Result<bool> {
        let req = ControlRequest::ExitPin { pin: pin.clone() };
        Ok(self.status_of(&req)?.is_some())
    }

    pub fn port_open(&self, guest_port: u16) -> Result<u16> {
        self.answered(control::port_open(&self.dir, guest_port)?)
    }

    pub fn port_close(&self, guest_port: u16) -> Result<()> {
        let req = ControlRequest::PortClose { guest_port };
        self.answered(self.status_of(&req)?).map(|_| ())
    }

    pub fn set_pinned_ports(&self, ports: &[u16]) -> Result<bool> {
        let req = ControlRequest::PinnedPorts {
            ports: ports.to_vec(),
        };
        Ok(self.status_of(&req)?.is_some())
    }

    pub fn set_session_secrets(&self, secrets: &[SecretVar]) -> Result<bool> {
        let req = ControlRequest::SessionSecrets {
            secrets: secrets.to_vec(),
        };
        control::apply(&self.dir, &req)
    }

    pub fn set_endpoints(&self, endpoints: &[Endpoint]) -> Result<bool> {
        let req = ControlRequest::Endpoints {
            endpoints: endpoints.to_vec(),
        };
        control::apply(&self.dir, &req)
    }

    pub fn list_models(&self, ask: &ModelsAsk) -> Result<Vec<ModelId>> {
        self.answered(control::models(&self.dir, ask.clone())?)
    }

    pub fn files(&self, ask: FileAsk) -> Result<std::result::Result<FileAnswer, FileRefusal>> {
        self.answered(control::files(&self.dir, ask)?)
    }

    pub fn project_report(&self, name: &str) -> Result<Option<SyncReport>> {
        control::report(&self.dir, name)
    }

    pub fn rescan_project(&self, name: &str) -> Result<()> {
        let _ = control::rescan_project(&self.dir, name)?;
        Ok(())
    }

    pub fn exit_address(&self, again: bool) -> Result<Option<ExitAddress>> {
        control::exit_address(&self.dir, again)
    }

    pub fn browser_tabs(&self) -> Result<BrowserTabs> {
        control::browser_tabs(&self.dir)
    }

    pub fn new_tor_circuit(&self) -> Result<()> {
        self.answered(control::new_tor_circuit(&self.dir)?)
    }

    pub fn accounts(&self, ask: AccountAsk) -> Result<AccountAnswer> {
        self.answered(control::accounts(&self.dir, ask)?)
    }

    /// A watch is a control connection of its own that carries a sample a
    /// second, with the costlier numbers of `details`; closing it is what
    /// stops the guest's sampling.
    pub fn watch_processes(&self, details: &[ProcessDetail]) -> Result<Box<dyn ProcessFeed>> {
        let conn = self.answered(control::connect(&self.dir)?)?;
        let mut writer = &conn;
        let details = details.to_vec();
        send(&mut writer, &ControlRequest::WatchProcesses { details })?;
        Ok(Box::new(Feed {
            reader: BufReader::new(conn.try_clone()?),
            conn,
        }))
    }

    pub fn signal_process(
        &self,
        pid: u32,
        started: u64,
        signal: ProcessSignal,
    ) -> Result<std::result::Result<(), SignalRefusal>> {
        self.answered(control::signal(&self.dir, pid, started, signal)?)
    }
}

struct Feed {
    reader: BufReader<UnixStream>,
    conn: UnixStream,
}

impl ProcessFeed for Feed {
    fn next(&mut self) -> Option<ProcessSample> {
        match recv::<ControlResponse>(&mut self.reader) {
            Ok(ControlResponse::Processes { sample }) => Some(sample),
            _ => None,
        }
    }

    fn closer(&self) -> Box<dyn Fn() + Send + Sync> {
        let conn = self.conn.try_clone();
        Box::new(move || {
            if let Ok(c) = &conn {
                let _ = c.shutdown(Shutdown::Both);
            }
        })
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.conn.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
