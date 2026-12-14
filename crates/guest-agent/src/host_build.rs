//! Neutral guest CLI helper (`host-build`) for the opt-in host build bridge (`vsock:7003`).
//!
//! Invoked via the `/usr/local/bin/host-build` symlink as the unprivileged guest
//! user. Infers the synced project name from `~/work/<project>` (or accepts
//! `--project <name>`), sends one framed build request over `AF_VSOCK`
//! (`CID_HOST`, port `7003`), writes redacted stdout/stderr back to the caller,
//! and exits with the tool's exit code.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "dispatched from main on Linux; unit-tested on all hosts")
)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anclav_guest_protocol::host_build::{
    HostBuildFrameError, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES,
    read_frame, write_frame,
};

#[cfg(test)]
pub use crate::host_build_shims::infer_project_from_cwd;
use crate::host_build_shims::{infer_project_and_cwd, shim_tool_from_argv0, validate_project_arg};

/// Binary symlink name under `/usr/local/bin`.
pub const CLI_NAME: &str = "host-build";
/// Exit code for refused builds or unavailable bridge.
pub const EXIT_REFUSED: i32 = 1;
/// Exit code for invalid CLI arguments or missing project context.
pub const EXIT_USAGE: i32 = 2;
/// Exit code when build-affecting scripts require host approval before running.
pub const EXIT_NEEDS_APPROVAL: i32 = 77;
/// Fallback exit code when a build timed out with a zero exit status.
const EXIT_TIMEOUT: i32 = 124;
/// Maximum time allowed to send one build request frame to the host.
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time waiting for a host build response (exceeds host `MAX_TIMEOUT` of 30m).
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(31 * 60);

/// Neutral help text printed by `host-build --help` and on usage errors.
pub const USAGE: &str = "\
Usage: host-build [--project <name>] <tool> [args...]\n\
\n\
Run an allowlisted build tool on the host build bridge for a synced project.\n\
When --project is omitted, the project name is inferred from ~/work/<project>.\n\
\n\
Options:\n\
  -p, --project <name>   Project name under ~/work/<name>\n\
  -h, --help             Show this help message\n";

/// Neutral message printed when the bridge is not enabled on this machine.
pub const BRIDGE_DISABLED_MSG: &str = "host build bridge is not enabled for this machine";

/// Parsed CLI intent for `host-build`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Run(HostBuildWireRequest),
}

/// Returns `true` when `argv0` names `host-build` or one of its transparent PATH shims.
pub fn is_invoked_as_cli(argv0: &str) -> bool {
    Path::new(argv0).file_name().is_some_and(|name| name == CLI_NAME) || shim_tool_from_argv0(argv0).is_some()
}

/// Entry point when invoked via `/usr/local/bin/host-build` or a transparent PATH shim.
#[cfg(target_os = "linux")]
pub fn cli_main(argv0: &str) -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    run_invoked_with_socket(
        argv0,
        &args,
        cwd.as_deref(),
        home.as_deref(),
        None,
        &mut stdout,
        &mut stderr,
    )
}

/// Parses invocation for either a transparent PATH shim (`argv0` basename in `SHIM_NAMES`)
/// or direct `host-build [--project <name>] <tool> [args...]`.
pub fn parse_invoked_args(
    argv0: &str,
    args: &[String],
    cwd: Option<&Path>,
    home: Option<&Path>,
) -> Result<CliAction, String> {
    if let Some(tool) = shim_tool_from_argv0(argv0) {
        let (project, cwd_rel) = cwd
            .and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)))
            .ok_or_else(|| "cannot infer project name: run inside ~/work/<project>".to_owned())?;
        return Ok(CliAction::Run(HostBuildWireRequest {
            project,
            tool: tool.to_owned(),
            args: args.to_vec(),
            cwd_rel,
        }));
    }
    parse_cli_args(args, cwd, home)
}

/// Parses `host-build` arguments (excluding `argv[0]`).
///
/// Only options appearing *before* `<tool>` are interpreted by `host-build`;
/// everything after `<tool>` is forwarded verbatim as the tool's `args`.
pub fn parse_cli_args(args: &[String], cwd: Option<&Path>, home: Option<&Path>) -> Result<CliAction, String> {
    let mut explicit_project: Option<String> = None;
    let mut idx = 0usize;

    while idx < args.len() {
        let arg = &args[idx];
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-p" | "--project" => {
                let value = args
                    .get(idx + 1)
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                explicit_project = Some(validate_project_arg(value)?);
                idx += 2;
            }
            "--" => {
                idx += 1;
                break;
            }
            other => {
                if let Some(value) = other.strip_prefix("--project=") {
                    explicit_project = Some(validate_project_arg(value)?);
                    idx += 1;
                } else if other.starts_with('-') {
                    return Err(format!("unknown option: {other}"));
                } else {
                    break;
                }
            }
        }
    }

    let Some(tool) = args.get(idx) else {
        return Err("missing build tool name".to_owned());
    };
    if tool.trim().is_empty() {
        return Err("build tool name cannot be empty".to_owned());
    }
    let tool_args = args[idx + 1..].to_vec();

    let (project, cwd_rel) = match explicit_project {
        Some(p) => (p, None),
        None => cwd
            .and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)))
            .ok_or_else(|| {
                "cannot infer project name: run inside ~/work/<project> or pass --project <name>".to_owned()
            })?,
    };

    Ok(CliAction::Run(HostBuildWireRequest {
        project,
        tool: tool.clone(),
        args: tool_args,
        cwd_rel,
    }))
}

/// Runs `host-build` end-to-end against `socket_override` (Unix socket test seam) or `AF_VSOCK` `CID_HOST:7003`.
#[cfg(test)]
pub fn run_cli_with_socket(
    args: &[String],
    cwd: Option<&Path>,
    home: Option<&Path>,
    socket_override: Option<&Path>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    run_invoked_with_socket(CLI_NAME, args, cwd, home, socket_override, stdout, stderr)
}

/// Runs either `host-build` or a transparent PATH shim end-to-end.
pub fn run_invoked_with_socket(
    argv0: &str,
    args: &[String],
    cwd: Option<&Path>,
    home: Option<&Path>,
    socket_override: Option<&Path>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let label = shim_tool_from_argv0(argv0).unwrap_or(CLI_NAME);
    let req = match parse_invoked_args(argv0, args, cwd, home) {
        Ok(CliAction::Help) => {
            let _ = stdout.write_all(USAGE.as_bytes());
            let _ = stdout.flush();
            return 0;
        }
        Ok(CliAction::Run(req)) => req,
        Err(msg) => {
            if label == CLI_NAME {
                let _ = writeln!(stderr, "{CLI_NAME}: {msg}\n{USAGE}");
            } else {
                let _ = writeln!(stderr, "{label}: {msg}");
            }
            let _ = stderr.flush();
            return EXIT_USAGE;
        }
    };

    if let Some(sock_path) = socket_override {
        return if let Ok(mut stream) = UnixStream::connect(sock_path) {
            let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));
            let _ = stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT));
            execute_over_stream(label, &mut stream, &req, stdout, stderr)
        } else {
            let _ = writeln!(stderr, "{label}: {BRIDGE_DISABLED_MSG}");
            let _ = stderr.flush();
            EXIT_REFUSED
        };
    }

    connect_and_execute_vsock(label, &req, stdout, stderr)
}

#[cfg(target_os = "linux")]
fn connect_and_execute_vsock(
    label: &str,
    req: &HostBuildWireRequest,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    use anclav_guest_protocol::HOST_BUILD_PORT;
    use vsock::{VMADDR_CID_HOST, VsockStream};

    if let Ok(mut stream) = VsockStream::connect_with_cid_port(VMADDR_CID_HOST, HOST_BUILD_PORT) {
        let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));
        let _ = stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT));
        execute_over_stream(label, &mut stream, req, stdout, stderr)
    } else {
        let _ = writeln!(stderr, "{label}: {BRIDGE_DISABLED_MSG}");
        let _ = stderr.flush();
        EXIT_REFUSED
    }
}

#[cfg(not(target_os = "linux"))]
fn connect_and_execute_vsock(
    label: &str,
    _req: &HostBuildWireRequest,
    _stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let _ = writeln!(stderr, "{label}: {BRIDGE_DISABLED_MSG}");
    let _ = stderr.flush();
    EXIT_REFUSED
}

/// Sends `req` over an already-connected stream, writes output to `stdout`/`stderr`, and returns exit code.
pub fn execute_over_stream(
    label: &str,
    stream: &mut (impl Read + Write),
    req: &HostBuildWireRequest,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    if let Err(err) = write_frame(stream, req, MAX_REQUEST_BYTES) {
        report_wire_error(label, &err, stderr);
        return EXIT_REFUSED;
    }

    let response: HostBuildWireResponse = match read_frame(stream, MAX_RESPONSE_BYTES) {
        Ok(resp) => resp,
        Err(err) => {
            report_wire_error(label, &err, stderr);
            return EXIT_REFUSED;
        }
    };

    render_response(label, &response, stdout, stderr)
}

fn report_wire_error(label: &str, err: &HostBuildFrameError, stderr: &mut impl Write) {
    let msg = match err {
        HostBuildFrameError::Closed => "connection to host build bridge closed unexpectedly",
        HostBuildFrameError::EmptyFrame => "received empty response from host build bridge",
        HostBuildFrameError::TooLarge { .. } => "host build message exceeded protocol size limit",
        HostBuildFrameError::Io(io_err)
            if matches!(
                io_err.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe
            ) =>
        {
            BRIDGE_DISABLED_MSG
        }
        HostBuildFrameError::Io(_) => "failed to communicate with host build bridge",
        HostBuildFrameError::Json(_) => "received malformed response from host build bridge",
    };
    let _ = writeln!(stderr, "{label}: {msg}");
    let _ = stderr.flush();
}

fn render_response(
    label: &str,
    response: &HostBuildWireResponse,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    match response {
        HostBuildWireResponse::Completed {
            exit_code,
            timed_out,
            stdout: out,
            stderr: err,
            ..
        } => {
            if !out.is_empty() {
                let _ = stdout.write_all(out.as_bytes());
                let _ = stdout.flush();
            }
            if !err.is_empty() {
                let _ = stderr.write_all(err.as_bytes());
            }
            if *timed_out {
                if !err.is_empty() && !err.ends_with('\n') {
                    let _ = stderr.write_all(b"\n");
                }
                let _ = writeln!(stderr, "{label}: build timed out");
            }
            let _ = stderr.flush();
            if *timed_out && *exit_code == 0 {
                EXIT_TIMEOUT
            } else {
                *exit_code
            }
        }
        HostBuildWireResponse::NeedsApproval {
            changed_scripts,
            digest,
        } => {
            let _ = writeln!(stderr, "{label}: build requires host approval before running");
            let _ = writeln!(stderr, "digest: {digest}");
            if !changed_scripts.is_empty() {
                let _ = writeln!(stderr, "changed scripts:");
                for script in changed_scripts {
                    let _ = writeln!(stderr, "  - {script}");
                }
            }
            let _ = stderr.flush();
            EXIT_NEEDS_APPROVAL
        }
        HostBuildWireResponse::Refused { reason } => {
            let _ = writeln!(stderr, "{label}: refused: {reason}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
    }
}

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
