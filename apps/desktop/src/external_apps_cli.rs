//! Direct CLI detection and launch for allowlisted AI coding managers (`cmux`
//! and `herdr` via `hc`). Searches only fixed safe locations — never interpolates
//! shell `$PATH` and passes explicit argument arrays.

use std::fs;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::error::{Code, CommandError, CommandResult};

use super::validate_ssh_alias;

#[cfg(target_os = "macos")]
const OPEN_BIN: &str = "/usr/bin/open";
#[cfg(target_os = "macos")]
const HOMEBREW_BIN: &str = "/opt/homebrew/bin";
const USR_LOCAL_BIN: &str = "/usr/local/bin";
const EXEC_BITS: u32 = 0o111;
const HERDR_TIMEOUT: Duration = Duration::from_secs(10);
const HERDR_POLL_INTERVAL: Duration = Duration::from_millis(50);
const MAX_CLI_OUTPUT_BYTES: usize = 64 * 1024;
const PIPE_CHUNK_BYTES: usize = 4096;

const CMUX_BUNDLE_BINS: &[&str] = &["cmux.app/Contents/MacOS/cmux", "Cmux.app/Contents/MacOS/cmux"];

/// Fixed search directories for app bundles and CLI binaries (overridable in tests).
#[derive(Debug, Clone)]
pub(super) struct CliSearchRoots {
    pub app_roots: Vec<PathBuf>,
    pub system_bins: Vec<PathBuf>,
    pub home: Option<PathBuf>,
}

impl CliSearchRoots {
    pub(super) fn host(app_roots: Vec<PathBuf>) -> Self {
        #[cfg(target_os = "macos")]
        let system_bins = vec![PathBuf::from(HOMEBREW_BIN), PathBuf::from(USR_LOCAL_BIN)];
        #[cfg(not(target_os = "macos"))]
        let system_bins = vec![
            PathBuf::from(USR_LOCAL_BIN),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/snap/bin"),
        ];
        Self {
            app_roots,
            system_bins,
            home: std::env::var_os("HOME").map(PathBuf::from),
        }
    }
}

/// Finds a Linux desktop editor/app binary in fixed safe directories.
#[cfg(not(target_os = "macos"))]
pub(super) fn find_linux_app_bin(app_id: &str, roots: &CliSearchRoots) -> Option<PathBuf> {
    let names: &[&str] = match app_id {
        "antigravity" => &["antigravity"],
        "cursor" => &["cursor"],
        "windsurf" => &["windsurf"],
        "kiro" => &["kiro"],
        "vscode" => &["code"],
        "vscodium" => &["codium", "vscodium"],
        "zed" => &["zed", "zeditor"],
        "opencode" => &["opencode"],
        "claude" => &["claude-desktop"],
        _ => return None,
    };
    for name in names {
        for dir in &roots.system_bins {
            let cand = dir.join(name);
            if is_executable_file(&cand) {
                return Some(cand);
            }
        }
        if let Some(home) = &roots.home {
            for rel in [".local/bin", ".cargo/bin"] {
                let cand = home.join(rel).join(name);
                if is_executable_file(&cand) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        (meta.permissions().mode() & EXEC_BITS) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Returns fixed candidate CLI paths for `app_id` in priority order.
pub(super) fn cli_candidates(app_id: &str, roots: &CliSearchRoots) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match app_id {
        "cmux" => {
            for bin_dir in &roots.system_bins {
                out.push(bin_dir.join("cmux"));
            }
            for app_root in &roots.app_roots {
                for rel in CMUX_BUNDLE_BINS {
                    out.push(app_root.join(rel));
                }
            }
            if let Some(home) = &roots.home {
                out.push(home.join(".local/bin/cmux"));
            }
        }
        "herdr" => {
            for bin_dir in &roots.system_bins {
                out.push(bin_dir.join("hc"));
            }
            if let Some(home) = &roots.home {
                out.push(home.join(".local/bin/hc"));
                out.push(home.join(".herdr/bin/hc"));
            }
        }
        _ => {}
    }
    out
}

/// Finds the first existing executable CLI binary for `app_id` in fixed locations.
pub(super) fn find_cli(app_id: &str, roots: &CliSearchRoots) -> Option<PathBuf> {
    cli_candidates(app_id, roots)
        .into_iter()
        .find(|p| is_executable_file(p))
}

/// Builds the exact argument vector for a direct CLI connection.
pub(super) fn cli_args(app_id: &str, ssh_alias: &str) -> CommandResult<Vec<String>> {
    validate_ssh_alias(ssh_alias)?;
    match app_id {
        "cmux" => Ok(vec!["ssh".to_owned(), ssh_alias.to_owned()]),
        "herdr" => Ok(vec!["machine".to_owned(), "add".to_owned(), ssh_alias.to_owned()]),
        _ => Err(CommandError::internal("app has no CLI launch")),
    }
}

/// Returns true when `hc machine add` reports the machine is already registered.
pub(super) fn is_herdr_already_added(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("already exists")
        || lower.contains("already added")
        || lower.contains("already registered")
        || lower.contains("duplicate")
}

fn launch_failed(title: &str) -> CommandError {
    CommandError::new(Code::ExternalApp)
        .with("why", "launchFailed")
        .with("name", title)
}

fn spawn_pipe_drain<R: Read + Send + 'static>(
    name: &str,
    pipe: Option<R>,
) -> std::io::Result<std::thread::JoinHandle<String>> {
    std::thread::Builder::new().name(name.into()).spawn(move || {
        let Some(mut reader) = pipe else {
            return String::new();
        };
        let mut out = Vec::new();
        let mut chunk = [0u8; PIPE_CHUNK_BYTES];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let room = MAX_CLI_OUTPUT_BYTES.saturating_sub(out.len());
                    if room > 0 {
                        out.extend_from_slice(&chunk[..n.min(room)]);
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    })
}

pub(super) fn run_herdr_with_timeout(
    cli_path: &Path,
    args: &[String],
    title: &str,
    timeout: Duration,
) -> CommandResult<()> {
    let mut child = Command::new(cli_path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| launch_failed(title))?;

    let Ok(stdout_drain) = spawn_pipe_drain("herdr-stdout", child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(launch_failed(title));
    };
    let Ok(stderr_drain) = spawn_pipe_drain("herdr-stderr", child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(launch_failed(title));
    };

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(launch_failed(title));
                }
                std::thread::sleep(HERDR_POLL_INTERVAL.min(remaining));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(launch_failed(title));
            }
        }
    };

    if !status.success() {
        let stdout = stdout_drain.join().unwrap_or_default();
        let stderr = stderr_drain.join().unwrap_or_default();
        let combined = format!("{stdout}\n{stderr}");
        if !is_herdr_already_added(&combined) {
            return Err(launch_failed(title));
        }
    }
    Ok(())
}

fn spawn_detached(bin: &Path, args: &[String], reaper: &str, title: &str) -> CommandResult<()> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| launch_failed(title))?;
    let _ = std::thread::Builder::new().name(reaper.into()).spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Invokes the direct CLI for `cmux` (spawned) or `herdr` (`hc machine add`).
pub(super) fn launch_cli(app_id: &str, cli_path: &Path, ssh_alias: &str, title: &str) -> CommandResult<()> {
    let args = cli_args(app_id, ssh_alias)?;
    match app_id {
        "cmux" => spawn_detached(cli_path, &args, "cmux-reap", title),
        "herdr" => run_herdr_with_timeout(cli_path, &args, title, HERDR_TIMEOUT),
        _ => Err(CommandError::internal("app has no CLI launch")),
    }
}

/// Returns the fixed, allowlisted CLI binary inside a macOS `.app` bundle for
/// VS Code–family editors when present and executable.
#[cfg(any(target_os = "macos", test))]
pub(super) fn macos_bundle_cli(app_id: &str, bundle: &Path) -> Option<PathBuf> {
    let rel = match app_id {
        "vscodium" => "Contents/Resources/app/bin/codium",
        "vscode" => "Contents/Resources/app/bin/code",
        "cursor" => "Contents/Resources/app/bin/cursor",
        "windsurf" => "Contents/Resources/app/bin/windsurf",
        "kiro" => "Contents/Resources/app/bin/kiro",
        "antigravity" => "Contents/Resources/app/bin/antigravity",
        _ => return None,
    };
    let candidate = bundle.join(rel);
    is_executable_file(&candidate).then_some(candidate)
}

/// Converts an editor URL-handler URI (`{scheme}://vscode-remote/...`) into the
/// `vscode-remote://...` folder URI expected by VS Code–family CLIs
/// (`code --folder-uri`, `codium --folder-uri`, `cursor --folder-uri`, etc.).
/// Preserves URIs that are already `vscode-remote://...` or use another scheme
/// (e.g. `zed://...`).
pub(super) fn folder_uri(uri: &str) -> String {
    if let Some((scheme, rest)) = uri.split_once("://vscode-remote/")
        && !scheme.is_empty()
        && !scheme.contains('/')
    {
        return format!("vscode-remote://{rest}");
    }
    uri.to_owned()
}

/// Builds the CLI argument list for opening a remote editor URI.
pub(super) fn open_uri_args(uri: &str) -> Vec<String> {
    let converted = folder_uri(uri);
    if converted.starts_with("vscode-remote://") {
        vec!["--folder-uri".to_owned(), converted]
    } else {
        vec![converted]
    }
}

#[cfg(target_os = "macos")]
fn activate_bundle(bundle: &Path) {
    let _ = Command::new(OPEN_BIN)
        .arg("-a")
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
const CLI_HANDOFF_WAIT: Duration = Duration::from_millis(800);

#[cfg(target_os = "macos")]
fn spawn_handoff(bin: &Path, args: &[String], title: &str) -> CommandResult<()> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| launch_failed(title))?;
    let deadline = Instant::now() + CLI_HANDOFF_WAIT;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(_) => break,
        }
    }
    let _ = std::thread::Builder::new()
        .name("ext-app-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

#[cfg(target_os = "macos")]
pub(super) fn open_uri(app_id: &str, bundle: &Path, uri: &str, title: &str) -> CommandResult<()> {
    let args = open_uri_args(uri);
    if args.first().is_some_and(|arg| arg == "--folder-uri")
        && let Some(cli_bin) = macos_bundle_cli(app_id, bundle)
    {
        spawn_handoff(&cli_bin, &args, title)?;
        activate_bundle(bundle);
        return Ok(());
    }
    let status = Command::new(OPEN_BIN)
        .arg("-a")
        .arg(bundle)
        .arg("--")
        .arg(uri)
        .status()?;
    if !status.success() {
        return Err(launch_failed(title));
    }
    activate_bundle(bundle);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(super) fn open_uri(_app_id: &str, bin: &Path, uri: &str, title: &str) -> CommandResult<()> {
    spawn_detached(bin, &open_uri_args(uri), "ext-app-reap", title)
}

#[cfg(target_os = "macos")]
pub(super) fn open_bundle(bundle: &Path, title: &str) -> CommandResult<()> {
    let status = Command::new(OPEN_BIN).arg("-a").arg(bundle).status()?;
    if !status.success() {
        return Err(launch_failed(title));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub(super) fn open_bundle(bin: &Path, title: &str) -> CommandResult<()> {
    spawn_detached(bin, &[], "ext-app-reap", title)
}
