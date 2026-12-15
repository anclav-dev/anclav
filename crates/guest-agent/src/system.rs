//! Thin wrappers over the guest's own tools; every failure carries the command line.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context, Result, bail};

use crate::work::{Deadline, output_by};

/// The user's uid, gid and home, from `/etc/passwd`.
pub fn account(user: &str) -> Result<(u32, u32, PathBuf)> {
    let passwd = fs::read_to_string("/etc/passwd").context("read /etc/passwd")?;
    for line in passwd.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() >= 6 && f[0] == user {
            return Ok((f[2].parse()?, f[3].parse()?, PathBuf::from(f[5])));
        }
    }
    bail!("no user {user}")
}

/// Runs a program and fails with its stderr when it exits non-zero.
pub fn cmd(program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("start {program}"))?;
    stdout_of(program, args, &out)
}

/// [`cmd`], ended at `deadline` with its process group.
pub fn cmd_by(deadline: &Deadline, program: &str, args: &[&str]) -> Result<String> {
    let out = output_by(Command::new(program).args(args), None, deadline)
        .with_context(|| format!("run {program}"))?;
    stdout_of(program, args, &out)
}

fn stdout_of(program: &str, args: &[&str], out: &Output) -> Result<String> {
    if !out.status.success() {
        bail!(
            "{program} {} failed ({}): {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Writes a file only when its content differs, through a temporary file and rename.
pub fn write_if_changed(path: &Path, content: &str) -> Result<bool> {
    if fs::read_to_string(path).is_ok_and(|old| old == content) {
        return Ok(false);
    }
    let tmp = path.with_extension("guest-agent.tmp");
    fs::write(&tmp, content).with_context(|| format!("write {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("replace {}", path.display()))?;
    Ok(true)
}

pub fn power_off() -> Result<()> {
    // On x86_64 libkrun microVMs (no ACPI), Linux `poweroff` halts inside the
    // in-kernel KVM irqchip and never exits the VMM. `reboot` pulses the
    // emulated i8042 reset line (paired with `reboot=k`), exiting cleanly.
    #[cfg(target_arch = "x86_64")]
    let verb = "reboot";
    #[cfg(not(target_arch = "x86_64"))]
    let verb = "poweroff";
    cmd("systemctl", &["--no-block", verb]).map(drop)
}
