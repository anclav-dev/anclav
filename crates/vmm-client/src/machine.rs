//! A running machine's calls through its run folder's control socket, the
//! same for a machine here and for one on a server whose socket is forwarded:
//! each is the use cases' port call, answered «not running» when no VMM is
//! there.

use std::io::BufReader;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use anclav_app::{AdapterError, BrowserRequest, IdlePolicy, ProcessFeed, ProjectPlan};
use anclav_domain::{
    AccountAnswer, AccountAsk, AddonAnswer, AddonAsk, DataAnswer, DataAsk, DataRefusal, Endpoint, EnvVar,
    ExitAddress, ExitPin, FileAnswer, FileAsk, FileRefusal, GuestVersion, HarnessStageAnswer,
    HarnessStageAsk, IdleReason, Install, ModelId, ModelsAsk, PlainName, ProcessSample, ProcessSignal,
    ProfileId, SecretVar, SignalRefusal, SyncReport,
};
use anclav_guest_protocol::{recv, send};
use anclav_vmm_protocol::{ControlRequest, ControlResponse, VmStatus};

use crate::{control, spec, status};

type Result<T> = std::result::Result<T, AdapterError>;

/// Profile `id`'s machine, reached through `dir`.
#[derive(Debug, Clone)]
pub struct Machine<'a> {
    pub id: &'a ProfileId,
    pub dir: PathBuf,
}

/// A running machine's answer; an error naming the profile when none runs.
pub fn of_running<T>(id: &ProfileId, answer: Option<T>) -> Result<T> {
    answer.ok_or_else(|| format!("{id} is not running").into())
}

impl Machine<'_> {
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
        of_running(self.id, self.status_of(&req)?).map(|_| ())
    }

    pub fn browser_data(&self, ask: DataAsk) -> Result<std::result::Result<DataAnswer, DataRefusal>> {
        of_running(self.id, control::browser_data(&self.dir, ask)?)
    }

    pub fn browser_addon(&self, ask: AddonAsk) -> Result<std::result::Result<AddonAnswer, DataRefusal>> {
        of_running(self.id, control::browser_addon(&self.dir, ask)?)
    }

    pub fn set_projects(&self, projects: &[ProjectPlan]) -> Result<()> {
        let req = ControlRequest::Projects {
            projects: spec::projects(projects),
        };
        of_running(self.id, self.status_of(&req)?).map(|_| ())
    }

    pub fn accept_file(&self, project: &str, path: &str, hash: &str) -> Result<()> {
        let req = ControlRequest::Accept {
            project: project.to_owned(),
            path: path.to_owned(),
            hash: hash.to_owned(),
        };
        of_running(self.id, self.status_of(&req)?).map(|_| ())
    }

    pub fn guest_version(&self, project: &str, path: &str) -> Result<GuestVersion> {
        of_running(self.id, control::guest_version(&self.dir, project, path)?)
    }

    pub fn install(&self, packages: &[Install], environment: &[EnvVar]) -> Result<u64> {
        let req = ControlRequest::Install {
            packages: packages.to_vec(),
            environment: environment.to_vec(),
        };
        of_running(self.id, control::guest_software(&self.dir, &req)?)
    }

    pub fn harness_stage(&self, ask: HarnessStageAsk) -> Result<HarnessStageAnswer> {
        of_running(self.id, control::harness_stage(&self.dir, ask)?)
    }

    pub fn uninstall(&self, packages: &[PlainName], environment: &[EnvVar]) -> Result<()> {
        let req = ControlRequest::Uninstall {
            packages: packages.to_vec(),
            environment: environment.to_vec(),
        };
        of_running(self.id, control::guest_software(&self.dir, &req)?).map(|_| ())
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
        of_running(self.id, control::port_open(&self.dir, guest_port)?)
    }

    pub fn port_close(&self, guest_port: u16) -> Result<()> {
        let req = ControlRequest::PortClose { guest_port };
        of_running(self.id, self.status_of(&req)?).map(|_| ())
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
        of_running(self.id, control::models(&self.dir, ask.clone())?)
    }

    pub fn files(&self, ask: FileAsk) -> Result<std::result::Result<FileAnswer, FileRefusal>> {
        of_running(self.id, control::files(&self.dir, ask)?)
    }

    pub fn project_report(&self, name: &str) -> Result<Option<SyncReport>> {
        control::report(&self.dir, name)
    }

    pub fn exit_address(&self, again: bool) -> Result<Option<ExitAddress>> {
        control::exit_address(&self.dir, again)
    }

    pub fn new_tor_circuit(&self) -> Result<()> {
        of_running(self.id, control::new_tor_circuit(&self.dir)?)
    }

    pub fn accounts(&self, ask: AccountAsk) -> Result<AccountAnswer> {
        of_running(self.id, control::accounts(&self.dir, ask)?)
    }

    /// A watch is a control connection of its own that carries a sample a
    /// second; closing it is what stops the guest's sampling.
    pub fn watch_processes(&self) -> Result<Box<dyn ProcessFeed>> {
        let conn = of_running(self.id, control::connect(&self.dir)?)?;
        let mut writer = &conn;
        send(&mut writer, &ControlRequest::WatchProcesses)?;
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
        of_running(self.id, control::signal(&self.dir, pid, started, signal)?)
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
