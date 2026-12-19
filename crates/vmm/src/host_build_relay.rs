//! Lightweight `vsock:7003` -> `<run_dir>/host-build.path` relay for remote KVM VMs (ADR 0038).
//!
//! Each accepted guest stream is forwarded byte-for-byte to the reverse-forwarded
//! Unix socket named inside `<run_dir>/host-build.path`. If disconnected or invalid,
//! one framed request is drained and answered with `Refused` so guest tools never hang.

use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::net::Shutdown;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use anclav_guest_protocol::host_build::{
    HostBuildArrival, HostBuildWireResponse, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, read_frame, write_frame,
};
use anclav_vmm_protocol::{HOST_BUILD_PATH_FILE, HOST_BUILD_SOCKET};

const MAX_RELAY_CONNS: usize = 8;
const MAX_PATH_FILE_BYTES: u64 = 4096;
const DISCONNECTED_TIMEOUT: Duration = Duration::from_secs(2);
const OVERFLOW_WRITE_TIMEOUT: Duration = Duration::from_millis(500);
const DISCONNECTED_REASON: &str = "computer tools bridge is disconnected";

struct ConnGuard(Arc<AtomicUsize>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Serves incoming `vsock:7003` connections by relaying them to `<run_dir>/host-build.path`.
pub fn serve(listener: &UnixListener, run_dir: &Path) {
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        let prev = active.fetch_add(1, Ordering::AcqRel);
        if prev >= MAX_RELAY_CONNS {
            active.fetch_sub(1, Ordering::AcqRel);
            let mut stream = conn;
            let _ = stream.set_write_timeout(Some(OVERFLOW_WRITE_TIMEOUT));
            let _ = write_frame(
                &mut stream,
                &HostBuildWireResponse::Refused {
                    reason: "too many concurrent build bridge connections".into(),
                },
                MAX_RESPONSE_BYTES,
            );
            continue;
        }
        let dir = run_dir.to_path_buf();
        let active_clone = Arc::clone(&active);
        if std::thread::Builder::new()
            .name("host-build-relay-conn".into())
            .spawn(move || {
                let _guard = ConnGuard(active_clone);
                relay_one(conn, &dir);
            })
            .is_err()
        {
            active.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn relay_one(mut guest: UnixStream, run_dir: &Path) {
    let Some(upstream) = resolve_target(run_dir).and_then(|p| UnixStream::connect(&p).ok()) else {
        let _ = guest.set_read_timeout(Some(DISCONNECTED_TIMEOUT));
        let _ = guest.set_write_timeout(Some(DISCONNECTED_TIMEOUT));
        let _ = read_frame::<HostBuildArrival>(&mut guest, MAX_REQUEST_BYTES);
        let _ = write_frame(
            &mut guest,
            &HostBuildWireResponse::Refused {
                reason: DISCONNECTED_REASON.into(),
            },
            MAX_RESPONSE_BYTES,
        );
        return;
    };
    pump(guest, upstream);
}

fn pump(mut guest: UnixStream, mut upstream: UnixStream) {
    let Ok(mut g_read) = guest.try_clone() else { return };
    let Ok(mut u_write) = upstream.try_clone() else {
        return;
    };
    std::thread::scope(|s| {
        let g2u = s.spawn(move || {
            let _ = io::copy(&mut g_read, &mut u_write);
            let _ = u_write.shutdown(Shutdown::Write);
        });
        let _ = io::copy(&mut upstream, &mut guest);
        // Upstream is at EOF so no more bytes can be forwarded; shut down both
        // halves so a hung guest never pins `g2u` and leaks a relay slot.
        let _ = guest.shutdown(Shutdown::Both);
        let _ = g2u.join();
    });
}

/// Validates `<run_dir>/host-build.path` (regular non-symlink file) and resolves the
/// target Unix socket directly inside `run_dir` (no `..`, no symlink escape, no self-loop).
fn resolve_target(run_dir: &Path) -> Option<PathBuf> {
    let path_file = run_dir.join(HOST_BUILD_PATH_FILE);
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path_file)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut raw = String::new();
    file.take(MAX_PATH_FILE_BYTES + 1).read_to_string(&mut raw).ok()?;
    if u64::try_from(raw.len()).unwrap_or(u64::MAX) > MAX_PATH_FILE_BYTES {
        return None;
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let canon_run = fs::canonicalize(run_dir).ok()?;
    let candidate = Path::new(trimmed);
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    let name = if candidate.is_relative() {
        let mut comps = candidate.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(n)), None) => n,
            _ => return None,
        }
    } else {
        let parent = candidate.parent()?;
        if fs::canonicalize(parent).ok()? != canon_run {
            return None;
        }
        candidate.file_name()?
    };
    if name == HOST_BUILD_SOCKET {
        return None;
    }
    let target = canon_run.join(name);
    if target.parent() != Some(canon_run.as_path()) {
        return None;
    }
    let meta = fs::symlink_metadata(&target).ok()?;
    (!meta.file_type().is_symlink() && meta.file_type().is_socket()).then_some(target)
}

#[cfg(test)]
#[path = "host_build_relay_tests.rs"]
mod tests;
