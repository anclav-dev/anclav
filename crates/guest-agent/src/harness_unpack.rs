//! Checking and unpacking a harness's package (ADR 0011): its digest against
//! the vendor's before anything is unpacked, then `tar`/`zstd` as root with no
//! owner or set-id bits from the archive. Each step gives up at the job's
//! deadline, the programs with all they started.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anclav_domain::{Digest, Install, InstallStep, Packing};
use anyhow::{Result, bail};
use sha2::{Digest as _, Sha256, Sha512};

use super::EXECUTABLE;
use crate::work::{Deadline, run_ticking};

/// How often a program that unpacks is looked at.
const UNPACK_POLL: Duration = Duration::from_millis(50);
/// Bytes hashed between two looks at the deadline.
const CHECK_EVERY: u64 = 64 << 20;

pub(super) fn unpack(
    p: &Install,
    part: &Path,
    staging: &Path,
    deadline: &Deadline,
    report: &dyn Fn(InstallStep),
) -> Result<()> {
    report(InstallStep::Verifying);
    check(part, &p.digest, deadline)?;
    report(InstallStep::Unpacking);
    fs::create_dir(staging)?;
    match &p.packing {
        Packing::File { name } => place(part, &staging.join(name.as_str())),
        Packing::Zstd { name } => {
            let out = staging.join(name.as_str());
            run(
                Command::new("zstd").args(["-d", "-q", "-o"]).arg(&out).arg(part),
                deadline,
            )?;
            fs::set_permissions(&out, fs::Permissions::from_mode(EXECUTABLE))?;
            Ok(())
        }
        Packing::TarGz => {
            // Root unpacks: no owner or set-id bits from the archive.
            run(
                Command::new("tar")
                    .args(["-xzf"])
                    .arg(part)
                    .arg("-C")
                    .arg(staging)
                    .args(["--no-same-owner", "--no-same-permissions"]),
                deadline,
            )
        }
    }
}

/// Unpacks an already-verified open staging FD directly via stdin / `io::copy`,
/// avoiding any path re-open (TOCTOU) or duplicate digest pass.
pub(super) fn unpack_verified_fd(
    p: &Install,
    mut file: File,
    staging: &Path,
    deadline: &Deadline,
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
                deadline,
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
            deadline,
        ),
    }
}

fn place(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to)?;
    fs::set_permissions(to, fs::Permissions::from_mode(EXECUTABLE))?;
    Ok(())
}

fn run(cmd: &mut Command, deadline: &Deadline) -> Result<()> {
    run_with_stdin(cmd, Stdio::null(), deadline)
}

/// Runs `cmd` to its end, or kills it with all it started at the deadline.
pub(super) fn run_with_stdin(cmd: &mut Command, stdin: Stdio, deadline: &Deadline) -> Result<()> {
    cmd.env_clear().env("PATH", "/usr/bin:/bin").stdin(stdin);
    let status = run_ticking(cmd, deadline, UNPACK_POLL, || {})?;
    if !status.success() {
        bail!("{} failed ({status})", cmd.get_program().display());
    }
    Ok(())
}

/// Refuses a file whose digest is not the vendor's; gives up at the deadline.
pub(super) fn check(file: &Path, want: &Digest, deadline: &Deadline) -> Result<()> {
    let mut f = File::open(file)?;
    let mut buf = vec![0u8; 1 << 20];
    let (mut s256, mut s512) = (Sha256::new(), Sha512::new());
    let mut since_look = 0u64;
    loop {
        if since_look == 0 {
            deadline.left()?;
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        since_look = (since_look + n as u64) % CHECK_EVERY;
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
    anclav_domain::hex_encode(bytes)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    const SHORT: Duration = Duration::from_millis(300);
    const SURELY: Duration = Duration::from_secs(10);

    #[test]
    fn an_unpacking_that_outlives_the_deadline_is_killed_there() {
        let t = Instant::now();
        let e = run_with_stdin(
            Command::new("sh").args(["-c", "sleep 30"]),
            Stdio::null(),
            &Deadline::after(SHORT),
        )
        .unwrap_err();
        assert!(e.downcast_ref::<crate::work::TimedOut>().is_some(), "{e}");
        assert!(t.elapsed() < SURELY, "{:?}", t.elapsed());
    }

    #[test]
    fn a_check_past_the_deadline_gives_up_before_reading() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("part");
        fs::write(&file, b"x").unwrap();
        let want = Digest::Sha256("0".repeat(64));
        let gone = Deadline::after(Duration::ZERO);
        let e = check(&file, &want, &gone).unwrap_err();
        assert!(e.downcast_ref::<crate::work::TimedOut>().is_some(), "{e}");
        let e = check(&file, &want, &Deadline::after(SURELY)).unwrap_err();
        assert!(e.to_string().contains("not the published one"), "{e}");
    }
}
