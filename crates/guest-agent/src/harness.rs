//! Installing harnesses (ADR 0011). Each package is downloaded through the
//! machine's own network (the profile's exit, its block list), checked against
//! the digest its vendor publishes before anything is unpacked, unpacked into
//! `/opt/harness/<id>/<version>` and its commands linked into `/usr/local/bin`.
//! Everything is root's, so a tool cannot replace itself; nothing downloaded runs
//! here. One install or removal at a time.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

use anclav_domain::{
    Digest, Install, InstallStep, LAUNCHER_START, PROGRESS_EVERY, Packing, PlainName, content_length,
    progress_due,
};
use anyhow::{Context, Result, bail};
use sha2::{Digest as _, Sha256, Sha512};

use crate::harness_stage::VerifiedStage;

/// The folder the host looks in for the harnesses in use (`in_use_script`).
const ROOT: &str = anclav_domain::HARNESS_ROOT;
const BIN: &str = "/usr/local/bin";
const EXECUTABLE: u32 = 0o755;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Installs `packages` in order, telling how each stands as it goes; the bytes
/// their folders take.
pub fn install(packages: &[Install], report: &dyn Fn(&PlainName, InstallStep)) -> Result<u64> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut bytes = 0;
    for p in packages {
        bytes += install_one(p, None, &|step| report(&p.id, step))
            .with_context(|| format!("{} {}", p.id.as_str(), p.version.as_str()))?;
    }
    Ok(bytes)
}

/// Installs one package directly from an already-verified open staging FD
/// without touching the network or re-opening by path. The staging file is
/// unlinked automatically when `staged` drops.
pub fn install_from_staged(p: &Install, staged: VerifiedStage, report: &dyn Fn(InstallStep)) -> Result<u64> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let VerifiedStage { file, .. } = staged;
    install_one(p, Some(file), report).with_context(|| format!("{} {}", p.id.as_str(), p.version.as_str()))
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

fn install_one(p: &Install, verified_fd: Option<File>, report: &dyn Fn(InstallStep)) -> Result<u64> {
    let home = Path::new(ROOT).join(p.id.as_str());
    fs::create_dir_all(&home)?;
    fs::set_permissions(ROOT, fs::Permissions::from_mode(EXECUTABLE))?;
    fs::set_permissions(&home, fs::Permissions::from_mode(EXECUTABLE))?;
    let dir = home.join(p.version.as_str());
    if !dir.is_dir() {
        let staging = home.join(format!(".{}.new", p.version.as_str()));
        let _ = fs::remove_dir_all(&staging);
        let unpacked = if let Some(file) = verified_fd {
            unpack_verified_fd(p, file, &staging, report)
        } else {
            let part = home.join(format!(".{}.part", p.version.as_str()));
            let _ = fs::remove_file(&part);
            let res =
                download(p.url.as_str(), &part, report).and_then(|()| unpack(p, &part, &staging, report));
            let _ = fs::remove_file(&part);
            res
        };
        if let Err(e) = unpacked {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        fs::set_permissions(&staging, fs::Permissions::from_mode(EXECUTABLE))?;
        fs::rename(&staging, &dir)?;
    }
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
/// writes beside the download) are told a few times a second.
fn download(url: &str, to: &Path, report: &dyn Fn(InstallStep)) -> Result<()> {
    let headers = to.with_extension("headers");
    let _ = fs::remove_file(&headers);
    let mut child = Command::new("curl")
        .args([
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
        ])
        .arg("-D")
        .arg(&headers)
        .arg("-o")
        .arg(to)
        .arg(url)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .spawn()
        .context("run curl")?;
    let mut told = None;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let now = Instant::now();
        if progress_due(told, now) {
            told = Some(now);
            let total = fs::read_to_string(&headers).ok().and_then(|h| content_length(&h));
            let done = fs::metadata(to).map_or(0, |m| m.len());
            report(InstallStep::Downloading { done, total });
        }
        std::thread::sleep(PROGRESS_EVERY / 4);
    };
    let _ = fs::remove_file(&headers);
    if !status.success() {
        bail!("download of {url} failed ({status})");
    }
    Ok(())
}

fn unpack(p: &Install, part: &Path, staging: &Path, report: &dyn Fn(InstallStep)) -> Result<()> {
    report(InstallStep::Verifying);
    check(part, &p.digest)?;
    report(InstallStep::Unpacking);
    fs::create_dir(staging)?;
    match &p.packing {
        Packing::File { name } => place(part, &staging.join(name.as_str())),
        Packing::Zstd { name } => {
            let out = staging.join(name.as_str());
            run(Command::new("zstd").args(["-d", "-q", "-o"]).arg(&out).arg(part))?;
            fs::set_permissions(&out, fs::Permissions::from_mode(EXECUTABLE))?;
            Ok(())
        }
        Packing::TarGz => {
            // Root unpacks: no owner or set-id bits from the archive.
            run(Command::new("tar")
                .args(["-xzf"])
                .arg(part)
                .arg("-C")
                .arg(staging)
                .args(["--no-same-owner", "--no-same-permissions"]))
        }
    }
}

/// Unpacks an already-verified open staging FD directly via stdin / `io::copy`,
/// avoiding any path re-open (TOCTOU) or duplicate digest pass.
fn unpack_verified_fd(
    p: &Install,
    mut file: File,
    staging: &Path,
    report: &dyn Fn(InstallStep),
) -> Result<()> {
    report(InstallStep::Unpacking);
    fs::create_dir(staging)?;
    match &p.packing {
        Packing::File { name } => {
            let out_path = staging.join(name.as_str());
            let mut out = File::create(&out_path)?;
            io::copy(&mut file, &mut out)?;
            out.sync_all()?;
            fs::set_permissions(&out_path, fs::Permissions::from_mode(EXECUTABLE))?;
            Ok(())
        }
        Packing::Zstd { name } => {
            let out = staging.join(name.as_str());
            run_with_stdin(
                Command::new("zstd").args(["-d", "-q", "-o"]).arg(&out),
                Stdio::from(file),
            )?;
            fs::set_permissions(&out, fs::Permissions::from_mode(EXECUTABLE))?;
            Ok(())
        }
        Packing::TarGz => run_with_stdin(
            Command::new("tar")
                .args(["-xz", "-C"])
                .arg(staging)
                .args(["--no-same-owner", "--no-same-permissions"]),
            Stdio::from(file),
        ),
    }
}

fn place(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to)?;
    fs::set_permissions(to, fs::Permissions::from_mode(EXECUTABLE))?;
    Ok(())
}

fn run(cmd: &mut Command) -> Result<()> {
    run_with_stdin(cmd, Stdio::null())
}

fn run_with_stdin(cmd: &mut Command, stdin: Stdio) -> Result<()> {
    let status = cmd
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(stdin)
        .status()?;
    if !status.success() {
        bail!("{} failed ({status})", cmd.get_program().display());
    }
    Ok(())
}

/// Refuses a file whose digest is not the vendor's.
fn check(file: &Path, want: &Digest) -> Result<()> {
    let mut f = File::open(file)?;
    let mut buf = vec![0u8; 1 << 20];
    let (mut s256, mut s512) = (Sha256::new(), Sha512::new());
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        match want {
            Digest::Sha256(_) => s256.update(&buf[..n]),
            Digest::Sha512(_) => s512.update(&buf[..n]),
        }
    }
    let (got, expected) = match want {
        Digest::Sha256(hex) => (hex_of(&s256.finalize()), hex.clone()),
        Digest::Sha512(hex) => (hex_of(&s512.finalize()), hex.clone()),
    };
    if got != expected {
        bail!("the download is not the published one (digest {got}, published {expected}); not installed");
    }
    Ok(())
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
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
