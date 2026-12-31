//! Harness installation/cleanup, `DirectHost` account handling, and zero-unsafe
//! `SIGTERM`/`SIGINT` watcher for the `DirectHost` VPS daemon (`direct_daemon`).

#[path = "direct_harness_pkg.rs"]
mod pkg;

use std::fs;
use std::future::Future as _;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use anclav_domain::{
    AccountAsk, Digest, Harness, Install, Pack, Packing, PlainName, digest_of_sum, shell_quote_single,
};
use anclav_vmm_protocol::ControlResponse;
use anyhow::{Context, Result};

use crate::direct_session::{DIRECT_SESSION_SOCK_VAR, SESSION_SOCKET};
use crate::direct_tools::write_if_changed;
use pkg::{
    EXEC_MODE, LAUNCH_PREFIX, ensure_package_unpacked, prune_old_versions, verify_command_target,
    write_inner_launcher,
};

const SYSTEM_BIN_DIR: &str = "/usr/local/bin";
const PROC_ROOT: &str = "/proc";
const WRAP_PREFIX: &str = ".anclav-wrap-";
const WRAP_TARGET_PREFIX: &str = "# anclav-target: ";

/// Resolves catalog packages to `arch` (`x86_64` vs `aarch64`) so a cross-arch
/// host managing a Direct VPS always downloads the native binary and verifies
/// its matching vendor digest. Non-catalog/custom packages pass through unchanged.
pub(crate) fn resolve_package_for_arch<'a>(pkg: &'a Install, arch: &str) -> (&'a str, Digest, Packing) {
    if let Some(h) = Harness::from_id(pkg.id.as_str()) {
        let cat = h.package();
        if pkg.version.as_str() == cat.version
            && (pkg.url.as_str() == cat.artifact.url || pkg.url.as_str() == cat.artifact_x86_64.url)
        {
            let art = cat.artifact_for(arch);
            let packing = match art.pack {
                Pack::File(n) => PlainName::try_from(n.to_owned())
                    .map_or_else(|_| pkg.packing.clone(), |name| Packing::File { name }),
                Pack::Zstd(n) => PlainName::try_from(n.to_owned())
                    .map_or_else(|_| pkg.packing.clone(), |name| Packing::Zstd { name }),
                Pack::TarGz => Packing::TarGz,
            };
            return (art.url, digest_of_sum(art.sum), packing);
        }
    }
    (pkg.url.as_str(), pkg.digest.clone(), pkg.packing.clone())
}

/// Installs harness packages into `$HOME/.local/share/harnesses/<id>` and
/// symlinks their `direct-exec` wrappers into `$HOME/.local/bin` (and best-effort
/// `/usr/local/bin` when writable without overwriting real files), verifying vendor digests first.
pub fn run_harness_installs(home: &Path, run_dir: &Path, packages: &[Install]) -> Result<()> {
    let self_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("anclav-remote"));
    run_harness_installs_in(home, run_dir, Path::new(SYSTEM_BIN_DIR), &self_exe, packages)
}

pub(crate) fn run_harness_installs_in(
    home: &Path,
    run_dir: &Path,
    system_bin: &Path,
    self_exe: &Path,
    packages: &[Install],
) -> Result<()> {
    let roots = harness_roots(home);
    let root = &roots[0];
    let bin_dir = home.join(".local/bin");
    fs::create_dir_all(root)?;
    fs::create_dir_all(&bin_dir)?;
    for pkg in packages {
        let (url, digest, packing) = resolve_package_for_arch(pkg, std::env::consts::ARCH);
        let pkg_root = root.join(pkg.id.as_str());
        let dest = pkg_root.join(pkg.version.as_str());
        ensure_package_unpacked(&dest, pkg, url, &digest, &packing)?;
        for (cmd_name, inner) in &pkg.commands {
            let target = verify_command_target(&dest, inner.as_str())?;
            let exec_target = write_inner_launcher(&dest, cmd_name.as_str(), pkg, &target)?;
            let wrap = write_harness_wrapper(&dest, cmd_name.as_str(), self_exe, run_dir, &exec_target)?;
            replace_symlink_atomic(&bin_dir.join(cmd_name.as_str()), &wrap);
            link_system_bin_under(system_bin, &roots, cmd_name.as_str(), &wrap);
        }
        prune_old_versions(&pkg_root, pkg.version.as_str());
    }
    Ok(())
}

/// Writes an executable `direct-exec` wrapper inside `dest` (`<dest>/.anclav-wrap-<cmd>`)
/// so invoking the harness via non-interactive SSH (e.g. `OpenCode` Desktop) automatically
/// loads RAM-only session keys from `${DIRECT_SESSION_SOCK:-<run_dir>/session.sock}`
/// without touching VPS disk.
pub(crate) fn write_harness_wrapper(
    dest: &Path,
    cmd_name: &str,
    self_exe: &Path,
    run_dir: &Path,
    target: &Path,
) -> Result<PathBuf> {
    let wrap = dest.join(format!("{WRAP_PREFIX}{cmd_name}"));
    let exe_q = shell_quote_single(&self_exe.to_string_lossy()).map_err(|e| anyhow::anyhow!("{e}"))?;
    let sock_q = shell_quote_single(&run_dir.join(SESSION_SOCKET).to_string_lossy())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let target_q = shell_quote_single(&target.to_string_lossy()).map_err(|e| anyhow::anyhow!("{e}"))?;
    let target_json = serde_json::to_string(&target.to_string_lossy())?;
    let body = format!(
        "#!/bin/sh\n{WRAP_TARGET_PREFIX}{target_json}\n\
         _anclav_sock={sock_q}\n\
         if [ -x {exe_q} ]; then\n  exec {exe_q} direct-exec --socket \"${{{DIRECT_SESSION_SOCK_VAR}:-$_anclav_sock}}\" -- {target_q} \"$@\"\nfi\n\
         exec {target_q} \"$@\"\n"
    );
    write_if_changed(&wrap, body.as_bytes(), EXEC_MODE)
        .with_context(|| format!("write wrapper {}", wrap.display()))?;
    Ok(wrap)
}

/// Upgrades any pre-existing raw harness symlinks under `$HOME/.local/bin` and
/// `/usr/local/bin` to `direct-exec` wrappers and refreshes existing wrappers to
/// point at the running `anclav-remote` binary and `<run_dir>/session.sock`.
pub fn ensure_harness_wrappers(home: &Path, run_dir: &Path) {
    let self_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("anclav-remote"));
    ensure_harness_wrappers_in(home, run_dir, Path::new(SYSTEM_BIN_DIR), &self_exe);
}

pub(crate) fn ensure_harness_wrappers_in(home: &Path, run_dir: &Path, system_bin: &Path, self_exe: &Path) {
    let roots = harness_roots(home);
    let local_bin = home.join(".local/bin");
    upgrade_wrappers_in(&local_bin, true, system_bin, &roots, run_dir, self_exe);
    upgrade_wrappers_in(system_bin, false, system_bin, &roots, run_dir, self_exe);
}

fn harness_roots(home: &Path) -> [PathBuf; 2] {
    [
        home.join(anclav_domain::DIRECT_HARNESS_DIR),
        home.join(anclav_domain::LEGACY_DIRECT_HARNESS_DIR),
    ]
}

fn in_harness_roots(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|root| path.starts_with(root))
}

fn upgrade_wrappers_in(
    bin_dir: &Path,
    is_local_bin: bool,
    system_bin: &Path,
    roots: &[PathBuf],
    run_dir: &Path,
    self_exe: &Path,
) {
    let Ok(entries) = fs::read_dir(bin_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let link = entry.path();
        let Some(cmd_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if cmd_name.starts_with('.') || cmd_name.contains('/') {
            continue;
        }
        if !fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink()) {
            continue;
        }
        let Ok(link_target) = fs::read_link(&link) else {
            continue;
        };
        if !in_harness_roots(&link_target, roots) {
            continue;
        }
        let is_wrap = link_target
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(WRAP_PREFIX));
        let (dest, real_target) = if is_wrap {
            let Some(t) = parse_wrapper_target(&link_target) else {
                continue;
            };
            let Some(d) = link_target.parent() else {
                continue;
            };
            (d.to_path_buf(), t)
        } else {
            let Some(d) = link_target.parent() else {
                continue;
            };
            let existing_launch = d.join(format!("{LAUNCH_PREFIX}{cmd_name}"));
            let target = if existing_launch.is_file() {
                existing_launch
            } else {
                link_target.clone()
            };
            (d.to_path_buf(), target)
        };
        if !in_harness_roots(&real_target, roots) || !real_target.is_file() {
            continue;
        }
        let Ok(wrap) = write_harness_wrapper(&dest, &cmd_name, self_exe, run_dir, &real_target) else {
            continue;
        };
        if is_local_bin {
            if link_target != wrap {
                replace_symlink_atomic(&link, &wrap);
            }
            link_system_bin_under(system_bin, roots, &cmd_name, &wrap);
        } else if link_target != wrap {
            link_system_bin_under(system_bin, roots, &cmd_name, &wrap);
        }
    }
}

fn parse_wrapper_target(wrap_path: &Path) -> Option<PathBuf> {
    let meta = fs::metadata(wrap_path).ok()?;
    if !meta.is_file() || meta.len() > 8192 {
        return None;
    }
    let raw = fs::read_to_string(wrap_path).ok()?;
    let line = raw.lines().find_map(|l| l.strip_prefix(WRAP_TARGET_PREFIX))?;
    let target: String = serde_json::from_str(line).ok()?;
    Some(PathBuf::from(target))
}

fn replace_symlink_atomic(link: &Path, target: &Path) {
    if let (Some(parent), Some(name)) = (link.parent(), link.file_name().and_then(|n| n.to_str())) {
        let tmp = parent.join(format!(".{name}.tmp.{}", std::process::id()));
        let _ = fs::remove_file(&tmp);
        if std::os::unix::fs::symlink(target, &tmp).is_ok() {
            if fs::rename(&tmp, link).is_ok() {
                return;
            }
            let _ = fs::remove_file(&tmp);
        }
    }
    let _ = fs::remove_file(link);
    let _ = std::os::unix::fs::symlink(target, link);
}

/// Best-effort symlink into `system_bin` (e.g. `/usr/local/bin`) so non-login SSH
/// callers find installed harnesses without sourcing `~/.profile`. Never overwrites
/// an existing real file, directory, or foreign symlink pointing outside `harness_root`.
#[cfg(test)]
pub(crate) fn link_system_bin(system_bin: &Path, harness_root: &Path, cmd_name: &str, target: &Path) {
    link_system_bin_under(system_bin, &[harness_root.to_path_buf()], cmd_name, target);
}

fn link_system_bin_under(system_bin: &Path, roots: &[PathBuf], cmd_name: &str, target: &Path) {
    let sys_link = system_bin.join(cmd_name);
    match fs::symlink_metadata(&sys_link) {
        Ok(meta)
            if meta.file_type().is_symlink()
                && fs::read_link(&sys_link).is_ok_and(|t| in_harness_roots(&t, roots)) =>
        {
            let _ = fs::remove_file(&sys_link);
            let _ = std::os::unix::fs::symlink(target, &sys_link);
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let _ = std::os::unix::fs::symlink(target, &sys_link);
        }
        Ok(_) | Err(_) => {}
    }
}

/// Removes harness packages and their symlinks in `$HOME/.local/bin` and `/usr/local/bin`.
pub(crate) fn run_harness_uninstalls(home: &Path, packages: &[PlainName]) {
    let roots = harness_roots(home);
    for pkg in packages {
        remove_harness_symlinks(home, pkg.as_str());
        for root in &roots {
            let _ = fs::remove_dir_all(root.join(pkg.as_str()));
        }
    }
}

/// Removes symlinks in `$HOME/.local/bin` and `/usr/local/bin` pointing into
/// the uninstalled harness directory under current or legacy harness roots.
pub(crate) fn remove_harness_symlinks(home: &Path, pkg_id: &str) {
    for root in harness_roots(home) {
        let pkg_dir = root.join(pkg_id);
        remove_harness_symlinks_in(&home.join(".local/bin"), &pkg_dir);
        remove_harness_symlinks_in(Path::new(SYSTEM_BIN_DIR), &pkg_dir);
    }
}

pub(crate) fn remove_harness_symlinks_in(bin_dir: &Path, pkg_dir: &Path) {
    let Ok(entries) = fs::read_dir(bin_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink())
            && fs::read_link(&path).is_ok_and(|target| target.starts_with(pkg_dir))
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Handles `ControlRequest::Accounts` natively on a `DirectHost` VPS:
/// `Read` and `SignOut` inspect/forget sign-ins under `$HOME` via [`anclav_accounts`],
/// while separate-slot `Settle`/`Sweep` remain unsupported on Direct VPS.
pub(crate) fn handle_accounts(home: &Path, ask: AccountAsk) -> ControlResponse {
    match ask {
        AccountAsk::Read { .. } | AccountAsk::SignOut { .. } => {
            let roots = harness_roots(home);
            let places = anclav_accounts::Places::read(home);
            match anclav_accounts::answer_with(&places, ask, &|h| {
                roots.iter().any(|root| {
                    anclav_accounts::sets::running_with_root(Path::new(PROC_ROOT), Some(root)).contains(&h)
                })
            }) {
                Ok(answer) => ControlResponse::Accounts { answer },
                Err(message) => ControlResponse::Error { message },
            }
        }
        AccountAsk::Settle { .. } | AccountAsk::Sweep => ControlResponse::Error {
            message: "multiple accounts per agent are not available in Direct VPS mode".to_owned(),
        },
    }
}

/// Registers zero-unsafe `SIGTERM`/`SIGINT` handlers setting `stop = true` so
/// `direct_daemon::run` exits cleanly and runs socket/browser/env cleanup.
pub(crate) fn spawn_signal_watcher(stop: Arc<AtomicBool>) -> Result<()> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<()>>();
    thread::Builder::new()
        .name("direct-signals".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread().enable_io().build() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.into()));
                    return;
                }
            };
            rt.block_on(async move {
                let mut sigterm =
                    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = ready_tx.send(Err(e.into()));
                            return;
                        }
                    };
                let mut sigint =
                    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = ready_tx.send(Err(e.into()));
                            return;
                        }
                    };
                let _ = ready_tx.send(Ok(()));
                let mut term_fut = std::pin::pin!(sigterm.recv());
                let mut int_fut = std::pin::pin!(sigint.recv());
                std::future::poll_fn(|cx| {
                    if term_fut.as_mut().poll(cx).is_ready() || int_fut.as_mut().poll(cx).is_ready() {
                        std::task::Poll::Ready(())
                    } else {
                        std::task::Poll::Pending
                    }
                })
                .await;
                stop.store(true, Ordering::Relaxed);
            });
        })
        .context("spawn signal watcher")?;
    ready_rx
        .recv()
        .context("signal watcher exited before registering handlers")?
}

#[cfg(test)]
#[path = "direct_harness_tests.rs"]
mod tests;
