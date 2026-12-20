//! The machines' systemd user units (ADR 0019): one instance per profile,
//! `anclav-machine@<profile id>.service`, plus the companion unsandboxed
//! oneshot `anclav-lock@<profile id>.service` that locks an encrypted
//! container after the machine exits (outside the machine's mount namespace,
//! `WorkingDirectory`, and `NoNewPrivileges` sandbox).
//!
//! The secrets never touch the server's disk: at a start the helper makes a
//! FIFO in the tmpfs run folder (`%t`, `$XDG_RUNTIME_DIR`), the unit opens it
//! as the VMM's stdin (where the VMM reads them today, ADR 0011), and the
//! helper writes what the app sent on its own stdin into it. A FIFO holds no
//! data at rest. Neither unit is enabled: nothing starts at boot without the
//! app, which alone has the secrets.

use std::path::Path;

/// The machine template's file name in the user's unit folder.
pub const UNIT_FILE: &str = "anclav-machine@.service";
/// Non-KVM Direct VPS workspace template (ADR 0032).
pub const DIRECT_UNIT_FILE: &str = "anclav-direct@.service";
/// Companion oneshot template that locks a profile's encrypted container on exit.
pub const LOCK_UNIT_FILE: &str = "anclav-lock@.service";
/// The instances' common prefix, for listing the running ones.
pub const UNIT_PATTERN: &str = "anclav-machine@*";
/// Direct VPS instances prefix, for listing running direct workspaces.
pub const DIRECT_UNIT_PATTERN: &str = "anclav-direct@*";

/// The machine unit for an install whose data folder is `data` (absolute,
/// plain: the install checked it).
pub fn unit_text(data: &Path) -> String {
    let d = data.display();
    format!(
        "# Written by Anclav's server part at each install; changes here are replaced.\n\
         [Unit]\n\
         Description=Machine %i\n\
         OnSuccess=anclav-lock@%i.service\n\
         OnFailure=anclav-lock@%i.service\n\
         After=anclav-lock@%i.service\n\
         Conflicts=anclav-lock@%i.service\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={d}/current/anclav-vmm %t/anclav/run/%i offered.json\n\
         StandardInput=file:%t/anclav/run/%i/secrets\n\
         StandardOutput=append:%t/anclav/run/%i/vmm.log\n\
         StandardError=inherit\n\
         WorkingDirectory={d}/profiles/%i\n\
         Restart=no\n\
         TimeoutStopSec=30\n\
         KillMode=mixed\n\
         LimitCORE=0\n\
         NoNewPrivileges=yes\n\
         ProtectSystem=strict\n\
         ProtectHome=read-only\n\
         PrivateTmp=yes\n\
         ReadWritePaths={d}/profiles/%i %t/anclav/run/%i\n"
    )
}

/// The non-KVM Direct VPS workspace unit (`anclav-direct@%i.service`, ADR 0032).
pub fn direct_unit_text(data: &Path) -> String {
    let d = data.display();
    format!(
        "# Written by Anclav's server part at each install; changes here are replaced.\n\
         [Unit]\n\
         Description=Direct VPS workspace %i\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={d}/current/anclav-remote direct-daemon %i --data {d}\n\
         StandardOutput=append:%t/anclav/run/%i/vmm.log\n\
         StandardError=inherit\n\
         Restart=no\n\
         TimeoutStopSec=15\n\
         KillMode=mixed\n\
         LimitCORE=0\n"
    )
}

/// The unsandboxed companion oneshot unit that unmounts an encrypted profile
/// container after `anclav-machine@%i.service` exits.
pub fn lock_unit_text(data: &Path) -> String {
    let d = data.display();
    format!(
        "# Written by Anclav's server part at each install; changes here are replaced.\n\
         [Unit]\n\
         Description=Lock machine %i container\n\
         After=anclav-machine@%i.service\n\
         Conflicts=anclav-machine@%i.service\n\
         \n\
         [Service]\n\
         Type=oneshot\n\
         ExecStart={d}/current/anclav-remote lock-unit %i --data {d}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_keeps_the_machine_to_its_folders_and_triggers_lock_unit_on_exit() {
        let data = Path::new("/home/u/.local/share/anclav");
        let text = unit_text(data);
        for line in [
            "OnSuccess=anclav-lock@%i.service",
            "OnFailure=anclav-lock@%i.service",
            "After=anclav-lock@%i.service",
            "Conflicts=anclav-lock@%i.service",
            "ExecStart=/home/u/.local/share/anclav/current/anclav-vmm %t/anclav/run/%i offered.json",
            "StandardInput=file:%t/anclav/run/%i/secrets",
            "LimitCORE=0",
            "NoNewPrivileges=yes",
            "ProtectSystem=strict",
            "PrivateTmp=yes",
            "ReadWritePaths=/home/u/.local/share/anclav/profiles/%i %t/anclav/run/%i",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        assert!(!text.contains("ExecStopPost"), "locking runs in companion unit");
        assert!(!text.contains("[Install]"), "never enabled at boot");

        let lock = lock_unit_text(data);
        for line in [
            "After=anclav-machine@%i.service",
            "Conflicts=anclav-machine@%i.service",
            "Type=oneshot",
            "ExecStart=/home/u/.local/share/anclav/current/anclav-remote lock-unit %i --data /home/u/.local/share/anclav",
        ] {
            assert!(lock.lines().any(|l| l == line), "{line}\n{lock}");
        }
        for forbidden in [
            "WorkingDirectory",
            "NoNewPrivileges",
            "ProtectSystem",
            "PrivateTmp",
            "[Install]",
        ] {
            assert!(!lock.contains(forbidden), "{forbidden}\n{lock}");
        }
    }
}
