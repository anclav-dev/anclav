//! Neutral guest CLI helper (`host-build`) for enabled computer tools (`vsock:7003`, ADR 0038).
//!
//! Invoked via `/usr/local/bin/host-build` (or a launcher in `/var/lib/host-tools/bin`)
//! as the unprivileged guest user:
//!
//! - `host-build [--project <name>] <program> [args...]`: run an enabled computer
//!   tool on a synced project;
//! - from an enabled-tool launcher: `host-build -- '<program>' [args...]`.
//!
//! The project is the `~/work/<project>` the command runs in (or `--project`).
//! Output and the exit code come back as if the program ran in the machine.

#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "dispatched from main on Linux; unit-tested on all hosts")
)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anclav_guest_protocol::host_build::{
    HostBuildFrameError, HostBuildRun, HostBuildWireRequest, HostBuildWireResponse, MAX_REQUEST_BYTES,
    MAX_RESPONSE_BYTES, read_frame, write_frame,
};

#[cfg(test)]
pub use crate::host_build_project::infer_project_from_cwd;
use crate::host_build_project::{infer_project_and_cwd, validate_project_arg};

/// Binary symlink name under `/usr/local/bin`.
pub const CLI_NAME: &str = "host-build";
/// Exit code for refused/denied tool runs or unavailable bridge.
pub const EXIT_REFUSED: i32 = 1;
/// Exit code for invalid CLI arguments or missing project context.
pub const EXIT_USAGE: i32 = 2;
/// Fallback exit code when a run timed out with a zero exit status.
const EXIT_TIMEOUT: i32 = 124;
/// Maximum time allowed to send one request frame to the host.
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time waiting for a host response (exceeds host `MAX_TIMEOUT` of 30m + 2m ask wait).
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(33 * 60);

/// Neutral help text printed by `host-build --help` and on usage errors.
pub const USAGE: &str = "\
Usage: host-build [--project <name>] <program> [args...]\n\
\n\
Run an enabled computer tool for a synced project.\n\
When --project is omitted, the project name is inferred from ~/work/<project>.\n\
\n\
Options:\n\
  -p, --project <name>   Project name under ~/work/<name>\n\
  -h, --help             Show this help message\n";

/// Neutral message printed when computer tools are not enabled on this machine.
pub const BRIDGE_DISABLED_MSG: &str = "computer tools bridge is not enabled for this machine";

/// Parsed CLI intent for `host-build`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Run(HostBuildRun),
}

/// Where one invocation runs: its folder, the home, and the bridge transport
/// (a Unix socket in tests, `vsock:7003` otherwise).
pub struct Invocation<'a> {
    pub cwd: Option<&'a Path>,
    pub home: Option<&'a Path>,
    pub socket: Option<&'a Path>,
}

/// Returns `true` when `argv0` names `host-build`.
pub fn is_invoked_as_cli(argv0: &str) -> bool {
    Path::new(argv0).file_name().is_some_and(|name| name == CLI_NAME)
}

/// Entry point when invoked via `/usr/local/bin/host-build`.
#[cfg(target_os = "linux")]
pub fn cli_main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let inv = Invocation {
        cwd: cwd.as_deref(),
        home: home.as_deref(),
        socket: None,
    };
    run_cli(&args, &inv, &mut io::stdout(), &mut io::stderr())
}

/// Parses `host-build` arguments (excluding `argv[0]`).
///
/// Only options appearing *before* `<program>` are interpreted by `host-build`;
/// everything after `<program>` is forwarded verbatim as the program's `args`.
pub fn parse_cli_args(args: &[String], cwd: Option<&Path>, home: Option<&Path>) -> Result<CliAction, String> {
    let project_here = || cwd.and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)));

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

    let Some(program) = args.get(idx) else {
        return Err("missing program name".to_owned());
    };
    if !anclav_guest_protocol::is_program_name(program) {
        return Err(format!("not a program name: {program}"));
    }
    let (project, cwd_rel) = match explicit_project {
        Some(p) => (p, None),
        None => project_here().ok_or_else(|| {
            "cannot infer project name: run inside ~/work/<project> or pass --project <name>".to_owned()
        })?,
    };
    Ok(CliAction::Run(HostBuildRun {
        project,
        program: program.clone(),
        args: args[idx + 1..].to_vec(),
        cwd_rel,
    }))
}

/// Runs one invocation end to end and returns the exit code.
pub fn run_cli(
    args: &[String],
    inv: &Invocation<'_>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let run = match parse_cli_args(args, inv.cwd, inv.home) {
        Ok(CliAction::Help) => {
            let _ = stdout.write_all(USAGE.as_bytes());
            let _ = stdout.flush();
            return 0;
        }
        Ok(CliAction::Run(run)) => run,
        Err(msg) => {
            let _ = writeln!(stderr, "{CLI_NAME}: {msg}\n{USAGE}");
            let _ = stderr.flush();
            return EXIT_USAGE;
        }
    };
    match ask(inv.socket, &HostBuildWireRequest::Run(run)) {
        Ok(response) => render_response(CLI_NAME, &response, stdout, stderr),
        Err(err) => {
            let _ = writeln!(stderr, "{CLI_NAME}: {}", wire_error_message(&err));
            let _ = stderr.flush();
            EXIT_REFUSED
        }
    }
}

/// One request, one response, over a fresh vsock (or test Unix socket) connection.
pub(crate) fn ask(
    socket: Option<&Path>,
    req: &HostBuildWireRequest,
) -> Result<HostBuildWireResponse, HostBuildFrameError> {
    match socket {
        Some(path) => {
            let stream = UnixStream::connect(path)?;
            stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT))?;
            stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT))?;
            round_trip(stream, req)
        }
        None => ask_vsock(req),
    }
}

/// Neutral human-readable description for a wire error on `vsock:7003`.
pub(crate) fn wire_error_message(err: &HostBuildFrameError) -> &'static str {
    match err {
        HostBuildFrameError::Closed => "connection to computer tools bridge closed unexpectedly",
        HostBuildFrameError::EmptyFrame => "received empty response from computer tools bridge",
        HostBuildFrameError::TooLarge { .. } => "computer tools message exceeded protocol size limit",
        HostBuildFrameError::Io(io_err)
            if matches!(
                io_err.kind(),
                io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::NotFound
            ) =>
        {
            BRIDGE_DISABLED_MSG
        }
        HostBuildFrameError::Io(_) => "failed to communicate with computer tools bridge",
        HostBuildFrameError::Json(_) => "received malformed response from computer tools bridge",
    }
}

#[cfg(target_os = "linux")]
fn ask_vsock(req: &HostBuildWireRequest) -> Result<HostBuildWireResponse, HostBuildFrameError> {
    use anclav_guest_protocol::HOST_BUILD_PORT;
    use vsock::{VMADDR_CID_HOST, VsockStream};

    let stream = VsockStream::connect_with_cid_port(VMADDR_CID_HOST, HOST_BUILD_PORT)?;
    stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT))?;
    stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT))?;
    round_trip(stream, req)
}

#[cfg(not(target_os = "linux"))]
fn ask_vsock(_req: &HostBuildWireRequest) -> Result<HostBuildWireResponse, HostBuildFrameError> {
    Err(HostBuildFrameError::Io(io::Error::from(
        io::ErrorKind::ConnectionRefused,
    )))
}

fn round_trip(
    mut stream: impl Read + Write,
    req: &HostBuildWireRequest,
) -> Result<HostBuildWireResponse, HostBuildFrameError> {
    write_frame(&mut stream, req, MAX_REQUEST_BYTES)?;
    read_frame(&mut stream, MAX_RESPONSE_BYTES)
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
                let _ = writeln!(stderr, "{label}: run timed out");
            }
            let _ = stderr.flush();
            if *timed_out && *exit_code == 0 {
                EXIT_TIMEOUT
            } else {
                *exit_code
            }
        }
        HostBuildWireResponse::Denied { reason } => {
            let _ = writeln!(stderr, "{label}: denied: {reason}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
        HostBuildWireResponse::Refused { reason } => {
            let _ = writeln!(stderr, "{label}: refused: {reason}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
        HostBuildWireResponse::EnableResult { .. } => {
            let _ = writeln!(
                stderr,
                "{label}: received an unexpected response from computer tools bridge"
            );
            let _ = stderr.flush();
            EXIT_REFUSED
        }
    }
}

#[cfg(test)]
#[path = "host_build_tests.rs"]
mod tests;
