//! Variables every session of the guest gets (the profile's no-telemetry presets),
//! written on every boot so a change on the host takes effect at the next start:
//! login shells read `/etc/profile.d`, sshd sets them for every session (commands
//! included, which read no profile), and systemd's user services read
//! `environment.d`, and sudo keeps them. sshd runs once per connection, so it needs
//! no restart. With no variables the files go. Cron jobs and system services get
//! none of them (they read none of these files).

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_domain::EnvVar;
use anyhow::{Context, Result};

use crate::rules::{OLD_SESSION_FILES, SSHD_CONFIG_DIR, SSHD_DIR_MODE, session_files};
use crate::system::write_if_changed;

pub fn apply(vars: &[EnvVar]) -> Result<()> {
    // The roots of the host's authority, while trusted this boot (ADR 0025).
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut vars = vars.to_vec();
    #[cfg(target_os = "linux")]
    vars.extend(crate::trust::environment());
    let vars = vars.as_slice();
    for old in OLD_SESSION_FILES {
        remove(Path::new(old))?;
    }
    for f in session_files(vars) {
        let path = Path::new(f.path);
        if vars.is_empty() {
            remove(path)?;
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            if dir == Path::new(SSHD_CONFIG_DIR) {
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(SSHD_DIR_MODE))
                    .with_context(|| format!("set the mode of {}", dir.display()))?;
            }
        }
        write_if_changed(path, &f.content)?;
        if let Some(mode) = f.mode {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
                .with_context(|| format!("set the mode of {}", path.display()))?;
        }
    }
    Ok(())
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}
