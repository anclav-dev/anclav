//! Neutral guest CLI helper (`host-build`) for the opt-in host build bridge (`vsock:7003`, ADR 0030).
//!
//! Invoked via the `/usr/local/bin/host-build` symlink as the unprivileged guest
//! user, in three ways, none of them knowing any tool:
//!
//! - `host-build [--project <name>] <program> [args...]`: run a program of the
//!   computer's developer tools now (also when Linux has one by that name);
//! - `host-build --missing <program> [args...]`: what the shells' «command not
//!   found» hooks call ([`crate::host_build_hook`]). A name Debian provides gets
//!   Debian's hint ([`crate::host_build_linux`]); any other is asked of the
//!   computer, then remembered in the fallback folder and run there, or else
//!   «command not found» as usual (exit 127);
//! - from a fallback launcher: `host-build -- <program> [args...]`.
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
/// Exit code for refused builds or unavailable bridge.
pub const EXIT_REFUSED: i32 = 1;
/// Exit code for invalid CLI arguments or missing project context.
pub const EXIT_USAGE: i32 = 2;
/// Exit code when build-affecting scripts require host approval before running.
pub const EXIT_NEEDS_APPROVAL: i32 = 77;
/// The shells' exit code for a command that is not there.
pub const EXIT_NOT_FOUND: i32 = 127;
/// Fallback exit code when a build timed out with a zero exit status.
const EXIT_TIMEOUT: i32 = 124;
/// Maximum time allowed to send one request frame to the host.
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum time waiting for a host build response (exceeds host `MAX_TIMEOUT` of 30m).
const CLIENT_READ_TIMEOUT: Duration = Duration::from_secs(31 * 60);
/// What the shells' hooks pass first.
const MISSING_ARG: &str = "--missing";

/// Neutral help text printed by `host-build --help` and on usage errors.
pub const USAGE: &str = "\
Usage: host-build [--project <name>] <program> [args...]\n\
\n\
Run a program of the host's developer tools for a synced project.\n\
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
    Run(HostBuildRun),
    /// A command a shell did not find: ask first, then run. `None` outside a project.
    Missing {
        name: String,
        run: Option<HostBuildRun>,
    },
}

/// Where one invocation runs: its folder, the home, the bridge (a Unix socket in
/// tests, `vsock` otherwise), the fallback folder and the index of Debian's commands.
pub struct Invocation<'a> {
    pub cwd: Option<&'a Path>,
    pub home: Option<&'a Path>,
    pub socket: Option<&'a Path>,
    pub fallback_dir: &'a Path,
    pub linux_commands: &'a Path,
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
    let fallback = crate::host_build_hook::fallback_dir();
    let index = crate::host_build_linux::index_path();
    let inv = Invocation {
        cwd: cwd.as_deref(),
        home: home.as_deref(),
        socket: None,
        fallback_dir: &fallback,
        linux_commands: &index,
    };
    run_cli(&args, &inv, &mut io::stdout(), &mut io::stderr())
}

/// Parses `host-build` arguments (excluding `argv[0]`).
///
/// Only options appearing *before* `<program>` are interpreted by `host-build`;
/// everything after `<program>` is forwarded verbatim as the program's `args`.
pub fn parse_cli_args(args: &[String], cwd: Option<&Path>, home: Option<&Path>) -> Result<CliAction, String> {
    let project_here = || cwd.and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)));
    if args.first().map(String::as_str) == Some(MISSING_ARG) {
        let name = args.get(1).cloned().unwrap_or_default();
        let run = project_here().map(|(project, cwd_rel)| HostBuildRun {
            project,
            program: name.clone(),
            args: args.get(2..).unwrap_or_default().to_vec(),
            cwd_rel,
        });
        return Ok(CliAction::Missing { name, run });
    }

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
        Ok(CliAction::Missing { name, run }) => return run_missing(&name, run, inv, stdout, stderr),
        Err(msg) => {
            let _ = writeln!(stderr, "{CLI_NAME}: {msg}\n{USAGE}");
            let _ = stderr.flush();
            return EXIT_USAGE;
        }
    };
    exchange(
        CLI_NAME,
        inv.socket,
        &HostBuildWireRequest::Run(run),
        stdout,
        stderr,
    )
}

/// A command a shell did not find: one Debian provides is the machine's to
/// install; any other is asked of the computer by that one name. When the index
/// cannot be read nothing is asked.
fn run_missing(
    name: &str,
    run: Option<HostBuildRun>,
    inv: &Invocation<'_>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    use crate::host_build_linux::{Debian, lookup, write_not_found};
    let debian = anclav_guest_protocol::is_program_name(name)
        .then(|| lookup(inv.linux_commands, name).ok())
        .flatten();
    if let Some(Debian::Provides(packages)) = &debian {
        write_not_found(stderr, name, packages);
        return EXIT_NOT_FOUND;
    }
    let found = run.is_some()
        && debian == Some(Debian::Lacks)
        && matches!(
            ask(
                inv.socket,
                &HostBuildWireRequest::Lookup {
                    name: name.to_owned()
                }
            ),
            Ok(HostBuildWireResponse::Lookup { found: true })
        );
    let Some(run) = run.filter(|_| found) else {
        let _ = writeln!(stderr, "{name}: command not found");
        let _ = stderr.flush();
        return EXIT_NOT_FOUND;
    };
    // Programs that start it themselves find it from now on; failing that, it still runs.
    let _ = crate::host_build_hook::remember_in(inv.fallback_dir, name);
    exchange(name, inv.socket, &HostBuildWireRequest::Run(run), stdout, stderr)
}

/// Sends `req` and renders the answer under `label`.
fn exchange(
    label: &str,
    socket: Option<&Path>,
    req: &HostBuildWireRequest,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    match ask(socket, req) {
        Ok(response) => render_response(label, &response, stdout, stderr),
        Err(err) => {
            report_wire_error(label, &err, stderr);
            EXIT_REFUSED
        }
    }
}

/// One request, one response, over a fresh connection.
fn ask(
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

fn report_wire_error(label: &str, err: &HostBuildFrameError, stderr: &mut impl Write) {
    let msg = match err {
        HostBuildFrameError::Closed => "connection to host build bridge closed unexpectedly",
        HostBuildFrameError::EmptyFrame => "received empty response from host build bridge",
        HostBuildFrameError::TooLarge { .. } => "host build message exceeded protocol size limit",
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
        HostBuildWireResponse::Lookup { .. } => {
            let _ = writeln!(
                stderr,
                "{label}: received an unexpected response from host build bridge"
            );
            let _ = stderr.flush();
            EXIT_REFUSED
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
