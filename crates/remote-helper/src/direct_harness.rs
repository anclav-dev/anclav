//! Harness installation/cleanup and zero-unsafe `SIGTERM`/`SIGINT` watcher
//! for the `DirectHost` VPS daemon (`direct_daemon`).

use std::fs;
use std::future::Future as _;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use anyhow::{Context, Result};

/// Installs harness packages into `$HOME/.local/share/anclav/harnesses/<id>` and
/// symlinks their commands into `$HOME/.local/bin`, verifying SHA-256 digests first.
pub fn run_harness_installs(home: &Path, packages: &[anclav_domain::Install]) -> Result<()> {
    let root = home.join(anclav_domain::DIRECT_HARNESS_DIR);
    let bin_dir = home.join(".local/bin");
    fs::create_dir_all(&root)?;
    fs::create_dir_all(&bin_dir)?;
    for pkg in packages {
        let dest = root.join(pkg.id.as_str()).join(pkg.version.as_str());
        fs::create_dir_all(&dest)?;
        let dl = dest.join(".download.part");
        let status = std::process::Command::new("curl")
            .args(["-fsSL", "-o"])
            .arg(&dl)
            .arg(pkg.url.as_str())
            .status()
            .with_context(|| format!("download {}", pkg.id.as_str()))?;
        if !status.success() {
            let _ = fs::remove_file(&dl);
            anyhow::bail!("download {} exited with {status}", pkg.id.as_str());
        }
        let (hash_cmd, expected_hex) = match &pkg.digest {
            anclav_domain::Digest::Sha256(hex) => ("sha256sum", hex.as_str()),
            anclav_domain::Digest::Sha512(hex) => ("sha512sum", hex.as_str()),
        };
        let check = std::process::Command::new("sh")
            .args([
                "-c",
                "s=$($1 \"$2\" | cut -d' ' -f1) && [ \"$s\" = \"$3\" ]",
                "--",
            ])
            .arg(hash_cmd)
            .arg(&dl)
            .arg(expected_hex)
            .status()?;
        if !check.success() {
            let _ = fs::remove_file(&dl);
            anyhow::bail!("digest mismatch for {}", pkg.id.as_str());
        }
        match &pkg.packing {
            anclav_domain::Packing::File { name } => {
                let target = dest.join(name.as_str());
                fs::rename(&dl, &target)?;
                fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
            }
            anclav_domain::Packing::Zstd { name } => {
                let target = dest.join(name.as_str());
                let out = std::process::Command::new("zstd")
                    .args(["-d", "-f", "-o"])
                    .arg(&target)
                    .arg(&dl)
                    .status()?;
                let _ = fs::remove_file(&dl);
                if !out.success() {
                    anyhow::bail!("decompress {} exited with {out}", pkg.id.as_str());
                }
                fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
            }
            anclav_domain::Packing::TarGz => {
                let out = std::process::Command::new("tar")
                    .arg("-xzf")
                    .arg(&dl)
                    .arg("-C")
                    .arg(&dest)
                    .status()?;
                let _ = fs::remove_file(&dl);
                if !out.success() {
                    anyhow::bail!("unpack {} exited with {out}", pkg.id.as_str());
                }
            }
        }
        for (cmd_name, inner) in &pkg.commands {
            let target = dest.join(inner.as_str());
            let link = bin_dir.join(cmd_name.as_str());
            let _ = fs::remove_file(&link);
            let _ = std::os::unix::fs::symlink(&target, &link);
        }
    }
    Ok(())
}

/// Removes symlinks in `$HOME/.local/bin` pointing into the uninstalled harness dir.
pub(crate) fn remove_harness_symlinks(home: &Path, pkg_id: &str) {
    let pkg_dir = home.join(anclav_domain::DIRECT_HARNESS_DIR).join(pkg_id);
    let bin_dir = home.join(".local/bin");
    let Ok(entries) = fs::read_dir(&bin_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink())
            && fs::read_link(&path).is_ok_and(|target| target.starts_with(&pkg_dir))
        {
            let _ = fs::remove_file(&path);
        }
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
