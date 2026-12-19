//! `LocalSandboxedLinux`: the Safe mode's cage on Linux ([ADR 0037] point 6),
//! the same logic as macOS's [`crate::LocalSandboxedMac`] with bubblewrap in
//! place of Seatbelt.
//!
//! A run works on a copy of the synced project in the bridge's own random
//! folder ([`crate::runner_place`]), checked on the copy (arguments, build
//! scripts), offline, as a neutral user that sees neither the person's files
//! nor the computer's name ([`crate::bwrap`]); inside bubblewrap Landlock
//! restricts it once more where the kernel has it ([`crate::cage_exec`]). The
//! process handling, output caps, timeout and redaction are the macOS runner's.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};

use crate::bwrap::{CageHelper, bwrap_args};
use crate::cage::{BWRAP_PATHS, find_bwrap};
use crate::cage_exec::landlock_available;
use crate::error::HostBuildError;
use crate::linux_plan::plan;
use crate::port::{BuildOutcome, BuildRequest, BuildRunner, MAX_OUTPUT_BYTES_LIMIT};
use crate::runner::{canonicalize_if_exists, developer_tools, find_program};
use crate::runner_place::{Place, ensure_place};
use crate::runner_place_record::{PLACE_RECORDS, RUNS, sweep_stale_places};
use crate::runner_proc::{Limits, run_captured_command};
use crate::runner_run::{Identity, checked_snapshot, enabled_program, redacted_outcome, validate_request};
use crate::tools::{DeveloperTools, Program};

/// Configuration for [`LocalSandboxedLinux`].
#[derive(Debug, Clone)]
pub struct LocalSandboxedLinuxConfig {
    /// Where the bridge's own folder (and the runs' project copies) goes.
    pub scratch_root: PathBuf,
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub anclav_home: Option<PathBuf>,
    /// Folders every run may read (bound read-only at neutral places).
    pub extra_readonly_roots: Vec<PathBuf>,
    pub cargo_home_readonly: Option<PathBuf>,
    pub rustup_home_readonly: Option<PathBuf>,
    /// More folders whose programs count as developer tools.
    pub tool_dirs: Vec<PathBuf>,
    /// The Landlock helper; `None`: bubblewrap alone.
    pub helper: Option<CageHelper>,
}

impl LocalSandboxedLinuxConfig {
    /// A configuration with nothing enabled beyond the system's programs.
    pub fn new(
        scratch_root: PathBuf,
        host_home: PathBuf,
        host_username: String,
        host_hostname: String,
    ) -> Self {
        Self {
            scratch_root,
            host_home,
            host_username,
            host_hostname,
            anclav_home: None,
            extra_readonly_roots: Vec::new(),
            cargo_home_readonly: None,
            rustup_home_readonly: None,
            tool_dirs: Vec::new(),
            helper: None,
        }
    }

    /// The developer tools this configuration lets the machine run by name.
    pub fn developer_tools(&self) -> DeveloperTools {
        developer_tools(None, self.cargo_home_readonly.as_deref(), &self.tool_dirs)
    }
}

/// The Safe-mode runner on Linux: bubblewrap, with Landlock where the kernel has it.
#[derive(Debug, Clone)]
pub struct LocalSandboxedLinux {
    config: LocalSandboxedLinuxConfig,
    /// The bridge's own place, made at the first run.
    place: Arc<Mutex<Option<Place>>>,
    /// Whether the kernel enforces Landlock, learnt at the first run.
    landlock: Arc<OnceLock<bool>>,
}

impl LocalSandboxedLinux {
    /// A runner for `config`; the places a crashed VMM left are swept now.
    pub fn new(config: LocalSandboxedLinuxConfig) -> Self {
        if let Some(ref home) = config.anclav_home {
            sweep_stale_places(&home.join(PLACE_RECORDS), &config.scratch_root);
        }
        Self {
            config,
            place: Arc::new(Mutex::new(None)),
            landlock: Arc::new(OnceLock::new()),
        }
    }

    /// The helper, when Landlock will hold the run.
    fn helper(&self) -> Option<&CageHelper> {
        let helper = self.config.helper.as_ref()?;
        self.landlock.get_or_init(landlock_available).then_some(helper)
    }

    /// The bridge's work folder and its whole place.
    fn place(&self) -> Result<(PathBuf, PathBuf), HostBuildError> {
        let mut guard = self
            .place
            .lock()
            .map_err(|_| HostBuildError::io("hold the bridge's place", std::io::Error::other("poisoned")))?;
        let place = ensure_place(
            &mut guard,
            &self.config.scratch_root,
            self.config.anclav_home.as_deref(),
        )?;
        Ok((place.work(), place.root().to_path_buf()))
    }

    /// Builds the cage plan while holding the place lock so home-underneath tool
    /// directories are neutralized through [`Place`] before bind-mounting.
    fn build_plan(
        &self,
        request: &BuildRequest,
        checked: &crate::runner_run::Checked,
        program: &Program,
        helper: Option<&CageHelper>,
    ) -> Result<crate::bwrap::BwrapPlan, HostBuildError> {
        let mut guard = self
            .place
            .lock()
            .map_err(|_| HostBuildError::io("hold the bridge's place", std::io::Error::other("poisoned")))?;
        let place = ensure_place(
            &mut guard,
            &self.config.scratch_root,
            self.config.anclav_home.as_deref(),
        )?;
        plan(&self.config, request, checked, program, helper, place)
    }

    /// The program `request` names: the one the person enabled, else a developer tool by name.
    fn program(&self, request: &BuildRequest) -> Result<Program, HostBuildError> {
        match request.program_path {
            None => find_program(&self.config.developer_tools(), &request.program),
            Some(ref path) => {
                enabled_program(path, &request.program, self.config.cargo_home_readonly.as_deref())
            }
        }
    }
}

impl BuildRunner for LocalSandboxedLinux {
    fn run(&self, request: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        validate_request(request)?;
        let program = self.program(request)?;
        let bwrap = find_bwrap().ok_or_else(|| HostBuildError::SandboxNotAvailable {
            path: PathBuf::from(BWRAP_PATHS[0]),
        })?;
        let helper = self.helper();
        let (work, root) = self.place()?;
        let checked = checked_snapshot(request, &work)?;
        let cage = self.build_plan(request, &checked, &program, helper)?;
        let mut cmd = Command::new(bwrap);
        cmd.args(bwrap_args(&cage)?)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // The whole run is killed as a group; bubblewrap's own namespace
            // (`--die-with-parent`) takes everything inside down with it.
            .process_group(0);

        let cap = request.max_output_bytes.min(MAX_OUTPUT_BYTES_LIMIT);
        let runs = root.join(RUNS);
        let limits = Limits {
            timeout: request.timeout,
            stop: request.stop.as_deref(),
            note_group: Some(&runs),
        };
        let run = run_captured_command(&mut cmd, &limits, cap)?.unless_stopped()?;
        let who = Identity {
            home: canonicalize_if_exists(&self.config.host_home),
            username: &self.config.host_username,
            hostname: &self.config.host_hostname,
        };
        Ok(BuildOutcome {
            landlock: Some(helper.is_some()),
            ..redacted_outcome(&run, request, &checked, root, who)
        })
    }
}

#[cfg(test)]
#[path = "linux_runner_tests.rs"]
mod tests;
