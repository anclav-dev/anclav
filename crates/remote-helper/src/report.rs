//! Status reporting and VMM log tails for a machine on this server.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::{CONTROL, DISK, Places, Units, direct_unit, is_running, unit};
use crate::crypt::{self, Crypt, CryptState};

/// The VMM's own output (the unit appends it there).
const VMM_LOG: &str = "vmm.log";
/// The VMM's last status, kept after it exits.
const VM_STATUS: &str = "status.json";
/// What the end of the VMM's log tells when a start fails.
const LOG_TAIL: usize = 2000;

/// What a start, a stop or a status prints: the folders, and the unit's state.
pub fn report(
    places: &Places,
    id: &str,
    units: &impl Units,
    crypt: &impl Crypt,
    out: &mut impl Write,
) -> Result<()> {
    report_with_boot_id(
        places,
        id,
        units,
        crypt,
        Path::new(crate::system::BOOT_ID_PATH),
        out,
    )
}

pub(crate) fn report_with_boot_id(
    places: &Places,
    id: &str,
    units: &impl Units,
    crypt: &impl Crypt,
    boot_id_path: &Path,
    out: &mut impl Write,
) -> Result<()> {
    let crypt_state = crypt::state(places, id, crypt)?;
    let vm_state = units.state(&unit(id))?;
    let state = if is_running(&vm_state) {
        vm_state
    } else {
        let direct_state = units.state(&direct_unit(id))?;
        if is_running(&direct_state) || direct_state == "failed" {
            direct_state
        } else {
            vm_state
        }
    };
    writeln!(out, "data={}", places.data.display())?;
    writeln!(out, "run={}", places.run(id).display())?;
    writeln!(out, "state={state}")?;
    writeln!(out, "crypt={}", crypt_state.as_str())?;
    if let Some(boot_id) = crate::system::read_boot_id(boot_id_path) {
        writeln!(out, "boot_id={boot_id}")?;
    }
    if crypt_state != CryptState::Locked {
        let disk = places.profile(id).join(DISK);
        if let Ok(mut file) = fs::File::open(&disk) {
            if let Ok(Some(uuid)) = crate::rootfs::root_fs_uuid(&mut file) {
                writeln!(out, "uuid={uuid}")?;
            }
            writeln!(out, "disk={}", disk.display())?;
        }
    }
    // The VMM's last status (JSON never holds a raw line break inside a
    // value, so one line of it reads the same) and its log's end, for a
    // machine that stopped: what it applied, and why it ended.
    if let Ok(status) = fs::read_to_string(places.run(id).join(VM_STATUS)) {
        writeln!(out, "vmstatus={}", status.replace(['\n', '\r'], " "))?;
    }
    let tail = log_tail(&places.run(id));
    if !tail.is_empty() {
        writeln!(out, "log={}", tail.replace(['\n', '\r'], " | "))?;
    }
    Ok(())
}

pub(super) fn wait_up(
    run: &Path,
    units: &impl Units,
    name: &str,
    limit: Duration,
    poll: Duration,
) -> Result<()> {
    let t = Instant::now();
    while !run.join(CONTROL).exists() {
        let state = units.state(name)?;
        if !is_running(&state) || t.elapsed() > limit {
            bail!("the machine did not start ({state}): {}", log_tail(run));
        }
        std::thread::sleep(poll);
    }
    Ok(())
}

fn log_tail(run: &Path) -> String {
    let text = fs::read_to_string(run.join(VMM_LOG)).unwrap_or_default();
    let start = text.len().saturating_sub(LOG_TAIL);
    let start = (start..text.len())
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(text.len());
    text[start..].trim().to_owned()
}
