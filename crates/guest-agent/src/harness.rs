//! Installing harnesses (ADR 0011). Each package is downloaded through the
//! machine's own network (the profile's exit, its block list), checked against
//! the digest its vendor publishes before anything is unpacked, unpacked into
//! `/opt/harness/<id>/<version>` and its commands linked into `/usr/local/bin`.
//! Everything is root's, so a tool cannot replace itself; nothing downloaded runs
//! here. One install or removal at a time.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anclav_domain::{
    Harness, HttpsUrl, Install, InstallStep, LAUNCHER_START, PROGRESS_EVERY, Packing, PlainName,
    content_length, digest_of_sum, progress_due,
};
use anyhow::{Context, Result, bail};

use crate::harness_stage::VerifiedStage;
use crate::work::{Deadline, run_ticking};

#[path = "harness_unpack.rs"]
mod unpack;
use unpack::{unpack, unpack_verified_fd};

/// The folder the host looks in for the harnesses in use (`in_use_script`).
const ROOT: &str = anclav_domain::HARNESS_ROOT;
const BIN: &str = "/usr/local/bin";
const EXECUTABLE: u32 = 0o755;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
/// Kept from a download's time for what follows it: the digest of a few
/// hundred MiB and its unpacking on the machine's disk.
const AFTER_DOWNLOAD: Duration = Duration::from_secs(3 * 60);

/// Installs `packages` in order, telling how each stands as it goes; the bytes
/// their folders take. A download still running at `deadline` is ended there
/// (the host stops waiting just after it), so the lane is free for what comes next.
pub fn install(
    packages: &[Install],
    deadline: &Deadline,
    report: &dyn Fn(&PlainName, InstallStep),
) -> Result<u64> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut bytes = 0;
    for p in packages {
        bytes += install_one(p, None, deadline, &|step| report(&p.id, step))
            .with_context(|| format!("{} {}", p.id.as_str(), p.version.as_str()))?;
    }
    Ok(bytes)
}

/// Installs one package directly from an already-verified open staging FD
/// without touching the network or re-opening by path. The staging file is
/// unlinked automatically when `staged` drops.
pub fn install_from_staged(
    p: &Install,
    staged: VerifiedStage,
    deadline: &Deadline,
    report: &dyn Fn(InstallStep),
) -> Result<u64> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let VerifiedStage { file, .. } = staged;
    install_one(p, Some(file), deadline, report)
        .with_context(|| format!("{} {}", p.id.as_str(), p.version.as_str()))
}

/// Removes packages: their command links and their folders.
pub fn remove(ids: &[PlainName]) -> Result<()> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for id in ids {
        let home = Path::new(ROOT).join(id.as_str());
        unlink_into(&home)?;
        match fs::remove_dir_all(&home) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("remove {}", home.display()));
            }
            _ => {}
        }
    }
    Ok(())
}

fn install_one(
    p: &Install,
    verified_fd: Option<File>,
    deadline: &Deadline,
    report: &dyn Fn(InstallStep),
) -> Result<u64> {
    let home = Path::new(ROOT).join(p.id.as_str());
    fs::create_dir_all(&home)?;
    fs::set_permissions(ROOT, fs::Permissions::from_mode(EXECUTABLE))?;
    fs::set_permissions(&home, fs::Permissions::from_mode(EXECUTABLE))?;
    let dir = home.join(p.version.as_str());
    if !dir.is_dir() {
        let staging = home.join(format!(".{}.new", p.version.as_str()));
        let _ = fs::remove_dir_all(&staging);
        let unpacked = if let Some(file) = verified_fd {
            unpack_verified_fd(p, file, &staging, deadline, report)
        } else {
            let resolved = resolve_for_arch(p, std::env::consts::ARCH);
            let pkg = resolved.as_ref().unwrap_or(p);
            let part = home.join(format!(".{}.part", pkg.version.as_str()));
            let _ = fs::remove_file(&part);
            let res = download(pkg.url.as_str(), &part, deadline, report)
                .and_then(|()| unpack(pkg, &part, &staging, deadline, report));
            let _ = fs::remove_file(&part);
            res
        };
        if let Err(e) = unpacked {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        // Past the deadline the host stopped waiting: nothing is put in place
        // that it would not know of.
        if let Err(e) = deadline.left() {
            let _ = fs::remove_dir_all(&staging);
            return Err(e.into());
        }
        fs::set_permissions(&staging, fs::Permissions::from_mode(EXECUTABLE))?;
        fs::rename(&staging, &dir)?;
    }
    deadline.left()?;
    report(InstallStep::Linking);
    for (name, target) in &p.commands {
        link(p, &dir, name, target.as_str())?;
    }
    // Only the version just linked stays.
    for e in fs::read_dir(&home)?.flatten() {
        if e.file_name() != p.version.as_str() {
            let _ = fs::remove_dir_all(e.path()).or_else(|_| fs::remove_file(e.path()));
        }
    }
    Ok(size(&dir))
}

/// curl through the machine's network; https only, redirects included. While it
/// runs, the bytes it wrote and the size the server gave (from the headers it
/// writes beside the download) are told a few times a second. A transfer slow
/// enough to pass its share of the job's time (an exit moving a few KiB/s) is
/// ended there, curl and all it started, with a timeout as the answer: the rest
/// is kept for checking and unpacking what came ([`download_time`]).
fn download(url: &str, to: &Path, deadline: &Deadline, report: &dyn Fn(InstallStep)) -> Result<()> {
    let headers = to.with_extension("headers");
    let _ = fs::remove_file(&headers);
    let share = download_time(deadline.left()?);
    let max_time = share.as_secs().max(1).to_string();
    let deadline = &deadline.within(share);
    let mut curl = Command::new("curl");
    curl.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "-fsSL",
    ])
    .args([
        "--retry",
        "3",
        "--connect-timeout",
        "30",
        "--speed-limit",
        "1024",
        "--speed-time",
        "60",
        "--max-time",
        &max_time,
    ])
    .arg("-D")
    .arg(&headers)
    .arg("-o")
    .arg(to)
    .arg(url)
    .env_clear()
    .env("PATH", "/usr/bin:/bin")
    .stdin(Stdio::null());
    let mut told = None;
    let status = run_ticking(&mut curl, deadline, PROGRESS_EVERY / 4, || {
        let now = Instant::now();
        if progress_due(told, now) {
            told = Some(now);
            let total = fs::read_to_string(&headers).ok().and_then(|h| content_length(&h));
            let done = fs::metadata(to).map_or(0, |m| m.len());
            report(InstallStep::Downloading { done, total });
        }
    })
    .context("download");
    let _ = fs::remove_file(&headers);
    let status = status?;
    if !status.success() {
        bail!("download of {url} failed ({status})");
    }
    Ok(())
}

/// Ensures a catalog download always matches the guest's own CPU architecture
/// (`x86_64` vs `aarch64`), even when a cross-arch host sends an arm64 default plan.
fn resolve_for_arch(p: &Install, arch: &str) -> Option<Install> {
    let h = Harness::from_id(p.id.as_str())?;
    let cat = h.package();
    if p.version.as_str() != cat.version {
        return None;
    }
    if p.url.as_str() != cat.artifact.url && p.url.as_str() != cat.artifact_x86_64.url {
        return None;
    }
    let art = cat.artifact_for(arch);
    let mut out = p.clone();
    out.url = HttpsUrl::try_from(art.url.to_owned()).ok()?;
    out.digest = digest_of_sum(art.sum);
    out.packing = match art.pack {
        anclav_domain::Pack::File(n) => Packing::File {
            name: PlainName::try_from(n.to_owned()).ok()?,
        },
        anclav_domain::Pack::Zstd(n) => Packing::Zstd {
            name: PlainName::try_from(n.to_owned()).ok()?,
        },
        anclav_domain::Pack::TarGz => Packing::TarGz,
    };
    Some(out)
}

/// A download's share of `left`: all but [`AFTER_DOWNLOAD`], and at least half.
fn download_time(left: Duration) -> Duration {
    left.saturating_sub(AFTER_DOWNLOAD).max(left / 2)
}

/// `/usr/local/bin/<name>` → the target inside `dir`, replaced in one step: a link,
/// or the package's launcher when its commands run with a changed environment.
fn link(p: &Install, dir: &Path, name: &PlainName, target: &str) -> Result<()> {
    let full = dir.join(target);
    let real = full
        .canonicalize()
        .with_context(|| format!("{target} is not in the package"))?;
    if !real.starts_with(dir.canonicalize()?) || !real.is_file() {
        bail!("{target} is not a file of the package");
    }
    // npm's tarballs leave a command's file as it was packed; npm would set this.
    fs::set_permissions(&real, fs::Permissions::from_mode(EXECUTABLE))?;
    let at = Path::new(BIN).join(name.as_str());
    let tmp = Path::new(BIN).join(format!(".{}.new", name.as_str()));
    let _ = fs::remove_file(&tmp);
    if let Some(script) = p.launcher(&full.to_string_lossy()) {
        fs::write(&tmp, script)?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(EXECUTABLE))?;
    } else {
        symlink(&full, &tmp)?;
    }
    fs::rename(&tmp, &at)?;
    Ok(())
}

/// Removes the command links (and launchers) that lead into `home`.
fn unlink_into(home: &Path) -> Result<()> {
    let Ok(entries) = fs::read_dir(BIN) else {
        return Ok(());
    };
    let launcher = format!("exec {}/", home.display());
    for e in entries.flatten() {
        let into = fs::read_link(e.path()).is_ok_and(|t| t.starts_with(home))
            || fs::read_to_string(e.path())
                .is_ok_and(|t| t.starts_with(LAUNCHER_START) && t.contains(&launcher));
        if into {
            fs::remove_file(e.path())?;
        }
    }
    Ok(())
}

/// Bytes of the files under `dir` (links not followed).
fn size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut todo: Vec<PathBuf> = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => todo.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_leaves_time_for_its_check_and_unpacking() {
        let min = |m: u64| Duration::from_secs(m * 60);
        assert_eq!(download_time(min(29)), min(26));
        assert_eq!(download_time(min(4)), min(2));
        assert_eq!(download_time(Duration::ZERO), Duration::ZERO);
    }
}
