//! `host-build` CLI argument parsing, project inference, and response rendering
//! for `DirectHost` VPS profiles (ADR 0038).

use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use anclav_guest_protocol::host_build::{HostBuildRun, HostBuildWireRequest, HostBuildWireResponse};

use super::{HOST_BUILD_BIN_NAME, exchange};

/// Exit code for refused/denied tool runs or unavailable bridge.
pub const EXIT_REFUSED: i32 = 1;
/// Exit code for invalid CLI arguments or missing project context.
pub const EXIT_USAGE: i32 = 2;
/// Fallback exit code when a run timed out with a zero exit status.
const EXIT_TIMEOUT: i32 = 124;

/// Help text printed by `host-build --help` and on usage errors.
pub const USAGE: &str = "\
Usage: host-build [--project <name>] <program> [args...]\n\
\n\
Run an enabled computer tool for a synced project.\n\
When --project is omitted, the project name is inferred from ~/work/<project>.\n\
\n\
Options:\n\
  -p, --project <name>   Project name under ~/work/<name>\n\
  -h, --help             Show this help message\n";

/// Parsed CLI intent for `anclav-remote host-build`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Help,
    Run { run_dir: PathBuf, run: HostBuildRun },
}

/// Infers `<project>` and the relative folder beneath it when `cwd` is under `~/work/<project>`.
pub fn infer_project_and_cwd(cwd: &Path, home: &Path) -> Option<(String, Option<String>)> {
    let work_root = home.join("work");
    if let Some(pair) = project_and_cwd_under_root(cwd, &work_root) {
        return Some(pair);
    }
    let canonical_root = fs::canonicalize(&work_root).ok()?;
    let canonical_cwd = fs::canonicalize(cwd).ok()?;
    project_and_cwd_under_root(&canonical_cwd, &canonical_root)
}

/// Validates a plain `<project>` argument (single path component, no separators or NUL).
pub fn validate_project_arg(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains(['/', '\\', '\0']) {
        return Err("invalid project name".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn project_and_cwd_under_root(cwd: &Path, work_root: &Path) -> Option<(String, Option<String>)> {
    let rel = cwd.strip_prefix(work_root).ok()?;
    let mut comps = rel.components();
    let Component::Normal(first) = comps.next()? else {
        return None;
    };
    let name = validate_project_arg(first.to_str()?).ok()?;
    let mut sub_parts = Vec::new();
    for comp in comps {
        let Component::Normal(seg) = comp else {
            return None;
        };
        let seg = seg.to_str()?;
        if seg.contains(['\\', '\0']) {
            return None;
        }
        sub_parts.push(seg);
    }
    let cwd_rel = (!sub_parts.is_empty()).then(|| sub_parts.join("/"));
    Some((name, cwd_rel))
}

/// Parses `anclav-remote host-build --run <run_dir> [--project <name>] [--] <program> [args...]`.
///
/// Only options appearing before `<program>` are interpreted; everything after
/// `<program>` is forwarded verbatim as the program's `args`.
pub fn parse_cli_args(args: &[String], cwd: Option<&Path>, home: Option<&Path>) -> Result<CliAction, String> {
    let project_here = || cwd.and_then(|c| home.and_then(|h| infer_project_and_cwd(c, h)));

    let mut run_dir: Option<PathBuf> = None;
    let mut explicit_project: Option<String> = None;
    let mut idx = 0usize;
    while idx < args.len() {
        let arg = &args[idx];
        match arg.as_str() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "--run" => {
                let value = args
                    .get(idx + 1)
                    .ok_or_else(|| format!("missing value for {arg}"))?;
                run_dir = Some(validate_run_dir(value)?);
                idx += 2;
            }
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
                if let Some(value) = other.strip_prefix("--run=") {
                    run_dir = Some(validate_run_dir(value)?);
                    idx += 1;
                } else if let Some(value) = other.strip_prefix("--project=") {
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

    let run_dir = run_dir.ok_or_else(|| "missing required --run <dir>".to_owned())?;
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
    Ok(CliAction::Run {
        run_dir,
        run: HostBuildRun {
            project,
            program: program.clone(),
            args: args[idx + 1..].to_vec(),
            cwd_rel,
        },
    })
}

fn validate_run_dir(value: &str) -> Result<PathBuf, String> {
    if value.is_empty() || value.contains('\0') {
        return Err("invalid --run directory".to_owned());
    }
    Ok(PathBuf::from(value))
}

/// Entry point for `anclav-remote host-build ...` using process `cwd`, `HOME`,
/// `stdout`, and `stderr`.
pub fn run_host_build_cli(args: &[String]) -> i32 {
    let cwd = std::env::current_dir().ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    run_host_build_cli_with(
        args,
        cwd.as_deref(),
        home.as_deref(),
        &mut io::stdout(),
        &mut io::stderr(),
    )
}

/// Runs one `host-build` CLI invocation with explicit streams and paths.
pub fn run_host_build_cli_with(
    args: &[String],
    cwd: Option<&Path>,
    home: Option<&Path>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    let (run_dir, run) = match parse_cli_args(args, cwd, home) {
        Ok(CliAction::Help) => {
            let _ = stdout.write_all(USAGE.as_bytes());
            let _ = stdout.flush();
            return 0;
        }
        Ok(CliAction::Run { run_dir, run }) => (run_dir, run),
        Err(msg) => {
            let _ = writeln!(stderr, "{HOST_BUILD_BIN_NAME}: {msg}\n{USAGE}");
            let _ = stderr.flush();
            return EXIT_USAGE;
        }
    };
    match exchange(&run_dir, &HostBuildWireRequest::Run(run)) {
        Ok(response) => render_response(&response, stdout, stderr),
        Err(msg) => {
            let _ = writeln!(stderr, "{HOST_BUILD_BIN_NAME}: {msg}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
    }
}

fn render_response(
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
                let _ = writeln!(stderr, "{HOST_BUILD_BIN_NAME}: run timed out");
            }
            let _ = stderr.flush();
            if *timed_out && *exit_code == 0 {
                EXIT_TIMEOUT
            } else {
                *exit_code
            }
        }
        HostBuildWireResponse::Denied { reason } => {
            let _ = writeln!(stderr, "{HOST_BUILD_BIN_NAME}: denied: {reason}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
        HostBuildWireResponse::Refused { reason } => {
            let _ = writeln!(stderr, "{HOST_BUILD_BIN_NAME}: refused: {reason}");
            let _ = stderr.flush();
            EXIT_REFUSED
        }
        HostBuildWireResponse::EnableResult { .. } => {
            let _ = writeln!(
                stderr,
                "{HOST_BUILD_BIN_NAME}: received an unexpected response from computer tools bridge"
            );
            let _ = stderr.flush();
            EXIT_REFUSED
        }
    }
}
