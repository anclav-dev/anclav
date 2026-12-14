//! Phase 1 `LocalSandboxedMac` offline runner ([ADR 0030]).
//!
//! Executes allowlisted macOS build tools inside `/usr/bin/sandbox-exec` over an
//! isolated APFS copy-on-write project snapshot with per-tool CLI argument
//! validation, snapshot-first `Script-Gated` enforcement, a scrubbed environment,
//! process-group cleanup, wall-clock timeout, bounded output capture, and privacy
//! redaction.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::args::validate_tool_args;
use crate::args_mac::prepare_restricted_args;
use crate::error::HostBuildError;
use crate::full_runner::resolve_cwd_inside_root;
use crate::policy::{TrustDecision, evaluate_directory};
use crate::port::{BuildOutcome, BuildRequest, BuildRunner, BuildTool, MAX_OUTPUT_BYTES_LIMIT, MAX_TIMEOUT};
use crate::redact::{LogRedactor, RedactConfig};
use crate::runner_proc::{CARGO_READONLY_SUBDIRS, ToolchainLinks, run_captured_command};
use crate::seatbelt::{SeatbeltConfig, generate_profile};
use crate::snapshot::{ProjectSnapshot, create_snapshot, validate_project_name};

/// Default path to macOS Seatbelt CLI.
pub const DEFAULT_SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
/// Default scrubbed `PATH` searched for allowlisted build tools.
pub const DEFAULT_TOOL_SEARCH_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin";
/// Executable permission bitmask required on resolved build tool binaries.
const EXEC_BIT_MASK: u32 = 0o111;
/// Cargo encoded `RUSTFLAGS` delimiter (ASCII Unit Separator).
const CARGO_ENCODED_SEP: char = '\x1f';

/// Configuration for [`LocalSandboxedMac`].
///
/// `Script-Gated` policy enforcement is always enabled and cannot be disabled.
#[derive(Debug, Clone)]
pub struct LocalSandboxedMacConfig {
    pub scratch_root: PathBuf,
    pub host_home: PathBuf,
    pub host_username: String,
    pub host_hostname: String,
    pub anclav_home: Option<PathBuf>,
    pub extra_readonly_roots: Vec<PathBuf>,
    pub tool_search_path: String,
    pub developer_dir: Option<PathBuf>,
    pub cargo_home_readonly: Option<PathBuf>,
    pub rustup_home_readonly: Option<PathBuf>,
    pub sandbox_exec_path: PathBuf,
}

impl LocalSandboxedMacConfig {
    /// Creates a baseline configuration with strict offline sandbox defaults.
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
            tool_search_path: DEFAULT_TOOL_SEARCH_PATH.to_owned(),
            developer_dir: None,
            cargo_home_readonly: None,
            rustup_home_readonly: None,
            sandbox_exec_path: PathBuf::from(DEFAULT_SANDBOX_EXEC),
        }
    }
}

/// Phase 1 macOS host build runner using APFS copy-on-write snapshots and offline Seatbelt.
#[derive(Debug, Clone)]
pub struct LocalSandboxedMac {
    config: LocalSandboxedMacConfig,
}

impl LocalSandboxedMac {
    /// Constructs a new local sandboxed macOS build runner.
    pub fn new(config: LocalSandboxedMacConfig) -> Self {
        Self { config }
    }

    fn resolve_tool(&self, tool: BuildTool) -> Result<PathBuf, HostBuildError> {
        let bin = tool.as_binary_name();
        for dir in self.config.tool_search_path.split(':') {
            if dir.is_empty() {
                continue;
            }
            let candidate = Path::new(dir).join(bin);
            if let Ok(meta) = fs::metadata(&candidate)
                && meta.is_file()
                && (meta.permissions().mode() & EXEC_BIT_MASK) != 0
            {
                return Ok(candidate);
            }
        }
        Err(HostBuildError::UnsupportedTool { tool: bin.to_owned() })
    }
}

impl BuildRunner for LocalSandboxedMac {
    fn run(&self, request: &BuildRequest) -> Result<BuildOutcome, HostBuildError> {
        if request.tool == BuildTool::Open {
            return Err(HostBuildError::RequiresFullMode {
                reason: "opening apps requires Full host bridge mode",
            });
        }
        validate_request(request)?;

        if !self.config.sandbox_exec_path.is_file() {
            return Err(HostBuildError::SandboxNotAvailable {
                path: self.config.sandbox_exec_path.clone(),
            });
        }

        let canonical_project = fs::canonicalize(&request.project_dir)
            .map_err(|e| HostBuildError::io("canonicalize request project_dir", e))?;
        let tool_bin = self.resolve_tool(request.tool)?;

        // Create the isolated snapshot FIRST and evaluate `Script-Gated` policy
        // against that immutable snapshot to eliminate live-tree TOCTOU races.
        let snapshot = create_snapshot(
            &canonical_project,
            &self.config.scratch_root,
            &request.project_name,
        )?;
        let (_, decision) = evaluate_directory(snapshot.snapshot_dir(), request.approved_baseline.as_ref())?;
        if let TrustDecision::NeedsApproval {
            changed_scripts,
            digest,
        } = decision
        {
            return Err(HostBuildError::PolicyDenied {
                digest: digest.into_string(),
                changed_scripts,
            });
        }

        let effective_cwd = resolve_cwd_inside_root(snapshot.snapshot_dir(), request.cwd_rel.as_deref())?;
        let canonical_home = canonicalize_if_exists(&self.config.host_home);
        let toolchain = if request.tool == BuildTool::Cargo {
            ToolchainLinks::stage(
                snapshot.work_root(),
                self.config.cargo_home_readonly.as_deref(),
                self.config.rustup_home_readonly.as_deref(),
            )?
        } else {
            ToolchainLinks::default()
        };
        let profile_path = write_sandbox_profile(
            &self.config,
            &snapshot,
            &canonical_home,
            request.tool,
            toolchain.root.as_deref(),
        )?;
        let exec_tool_bin = toolchain.scrub_tool_bin(&tool_bin);
        let mut cmd = build_sandbox_command(
            &self.config,
            &profile_path,
            &exec_tool_bin,
            request,
            &snapshot,
            &effective_cwd,
            &toolchain,
        );

        let cap = request.max_output_bytes.min(MAX_OUTPUT_BYTES_LIMIT);
        let run = run_captured_command(&mut cmd, request.timeout, cap)?;

        let redactor = LogRedactor::new(&RedactConfig {
            project_name: request.project_name.clone(),
            host_project_dir: canonical_project,
            snapshot_dir: Some(snapshot.snapshot_dir().to_path_buf()),
            scratch_home: Some(snapshot.scratch_home().to_path_buf()),
            scratch_tmp: Some(snapshot.scratch_tmp().to_path_buf()),
            work_root: Some(snapshot.work_root().to_path_buf()),
            scratch_root: Some(canonicalize_if_exists(&self.config.scratch_root)),
            host_home: canonical_home,
            host_username: self.config.host_username.clone(),
            host_hostname: self.config.host_hostname.clone(),
        });

        Ok(BuildOutcome {
            exit_code: run.exit_code,
            timed_out: run.timed_out,
            redacted_stdout: redactor.redact_captured_output(&run.stdout, run.stdout_truncated),
            redacted_stderr: redactor.redact_captured_output(&run.stderr, run.stderr_truncated),
            duration_ms: run.duration_ms,
            stdout_truncated: run.stdout_truncated,
            stderr_truncated: run.stderr_truncated,
        })
    }
}

fn write_sandbox_profile(
    cfg: &LocalSandboxedMacConfig,
    snapshot: &ProjectSnapshot,
    canonical_home: &Path,
    tool: BuildTool,
    toolchain_root: Option<&Path>,
) -> Result<PathBuf, HostBuildError> {
    let profile_text = generate_profile(&SeatbeltConfig {
        snapshot_dir: snapshot.snapshot_dir().to_path_buf(),
        scratch_home: snapshot.scratch_home().to_path_buf(),
        scratch_tmp: snapshot.scratch_tmp().to_path_buf(),
        real_home: canonical_home.to_path_buf(),
        anclav_home: cfg.anclav_home.as_deref().map(canonicalize_if_exists),
        extra_readonly_roots: collect_readonly_roots(cfg, tool, toolchain_root),
    })?;
    let profile_path = snapshot.work_root().join("profile.sb");
    fs::write(&profile_path, profile_text).map_err(|e| HostBuildError::io("write Seatbelt profile", e))?;
    Ok(profile_path)
}

fn build_sandbox_command(
    cfg: &LocalSandboxedMacConfig,
    profile_path: &Path,
    tool_bin: &Path,
    request: &BuildRequest,
    snapshot: &ProjectSnapshot,
    effective_cwd: &Path,
    toolchain: &ToolchainLinks,
) -> Command {
    let effective_args = prepare_restricted_args(request.tool, &request.args);
    let mut cmd = Command::new(&cfg.sandbox_exec_path);
    cmd.arg("-f")
        .arg(profile_path)
        .arg(tool_bin)
        .args(&effective_args)
        .current_dir(effective_cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Isolate into its own process group so all forked grandchildren can
        // be killed atomically on timeout or normal child exit.
        .process_group(0);
    apply_scrubbed_env(
        &mut cmd,
        cfg,
        snapshot,
        request.tool,
        &request.project_name,
        toolchain,
    );
    cmd
}

fn validate_request(req: &BuildRequest) -> Result<(), HostBuildError> {
    validate_project_name(&req.project_name)?;
    validate_tool_args(req.tool, &req.args)?;
    if req.timeout.is_zero() || req.timeout > MAX_TIMEOUT {
        return Err(HostBuildError::InvalidArgument {
            arg: format!("{}s", req.timeout.as_secs()),
            reason: "timeout must be between 1s and 1800s",
        });
    }
    Ok(())
}

fn canonicalize_if_exists(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn collect_readonly_roots(
    cfg: &LocalSandboxedMacConfig,
    tool: BuildTool,
    toolchain_root: Option<&Path>,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = cfg
        .extra_readonly_roots
        .iter()
        .map(|p| canonicalize_if_exists(p))
        .collect();

    if let Some(ref dev) = cfg.developer_dir {
        roots.push(canonicalize_if_exists(dev));
    }
    if tool == BuildTool::Cargo {
        if let Some(tc) = toolchain_root {
            roots.push(canonicalize_if_exists(tc));
        }
        if let Some(ref rustup) = cfg.rustup_home_readonly {
            roots.push(canonicalize_if_exists(rustup));
        }
        if let Some(ref cargo_home) = cfg.cargo_home_readonly {
            // Expose only narrow cache/bin subdirectories — never the cargo_home root,
            // keeping `.cargo/credentials` and `.cargo/credentials.toml` denied.
            let base = canonicalize_if_exists(cargo_home);
            for sub in CARGO_READONLY_SUBDIRS {
                let candidate = base.join(sub);
                if candidate.exists() {
                    roots.push(canonicalize_if_exists(&candidate));
                }
            }
        }
    }

    roots.sort();
    roots.dedup();
    roots
}

fn apply_scrubbed_env(
    cmd: &mut Command,
    cfg: &LocalSandboxedMacConfig,
    snapshot: &ProjectSnapshot,
    tool: BuildTool,
    project_name: &str,
    toolchain: &ToolchainLinks,
) {
    cmd.env_clear();
    cmd.env(
        "PATH",
        toolchain.scrub_path(&cfg.tool_search_path, cfg.cargo_home_readonly.as_deref()),
    );
    cmd.env("HOME", snapshot.scratch_home());
    cmd.env("TMPDIR", snapshot.scratch_tmp());
    cmd.env("USER", "user");
    cmd.env("LOGNAME", "user");
    cmd.env("LANG", "C.UTF-8");
    cmd.env("LC_ALL", "C.UTF-8");
    cmd.env("NPM_CONFIG_OFFLINE", "true");
    cmd.env("NPM_CONFIG_CACHE", snapshot.scratch_home().join(".npm"));

    if tool == BuildTool::Cargo {
        cmd.env("CARGO_NET_OFFLINE", "true");
        let mut remaps = vec![
            format!(
                "--remap-path-prefix={}=/work/{project_name}",
                snapshot.snapshot_dir().display()
            ),
            format!(
                "--remap-path-prefix={}=/home/user",
                snapshot.scratch_home().display()
            ),
        ];
        if let Some(ref cargo_link) = toolchain.cargo_home {
            remaps.push(format!(
                "--remap-path-prefix={}=/home/user/.cargo",
                cargo_link.display()
            ));
            cmd.env("CARGO_HOME", cargo_link);
        } else {
            cmd.env("CARGO_HOME", snapshot.scratch_home().join(".cargo"));
        }
        if let Some(ref rustup_link) = toolchain.rustup_home {
            remaps.push(format!(
                "--remap-path-prefix={}=/home/user/.rustup",
                rustup_link.display()
            ));
            cmd.env("RUSTUP_HOME", rustup_link);
        }
        cmd.env(
            "CARGO_ENCODED_RUSTFLAGS",
            remaps.join(&CARGO_ENCODED_SEP.to_string()),
        );
    }

    if let Some(ref dev_dir) = cfg.developer_dir {
        cmd.env("DEVELOPER_DIR", canonicalize_if_exists(dev_dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn non_cargo_builds_omit_rustup_and_cargo_readonly_roots() {
        let tmp = TempDir::new().unwrap();
        let cargo_home = tmp.path().join("cargo");
        let rustup_home = tmp.path().join("rustup");
        fs::create_dir_all(cargo_home.join("registry")).unwrap();
        fs::create_dir_all(&rustup_home).unwrap();
        let mut cfg = LocalSandboxedMacConfig::new(
            tmp.path().join("scratch"),
            tmp.path().join("home"),
            "alice".into(),
            "host".into(),
        );
        cfg.cargo_home_readonly = Some(cargo_home.clone());
        cfg.rustup_home_readonly = Some(rustup_home.clone());

        let cargo_roots = collect_readonly_roots(&cfg, BuildTool::Cargo, None);
        assert!(cargo_roots.contains(&canonicalize_if_exists(&rustup_home)));
        assert!(cargo_roots.contains(&canonicalize_if_exists(&cargo_home.join("registry"))));

        let swift_roots = collect_readonly_roots(&cfg, BuildTool::Swift, None);
        assert!(swift_roots.is_empty());
    }
}
