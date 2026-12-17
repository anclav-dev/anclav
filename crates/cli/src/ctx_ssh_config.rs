//! The `ssh_config` entries anclav keeps for agent apps, refreshed after a
//! command changes the profiles.

use super::Ctx;

impl Ctx {
    /// Rewrites Anclav's managed `ssh_config` entries file when the user has enabled
    /// SSH config integration in Settings. Best-effort; never touches `~/.ssh/config`.
    pub fn refresh_ssh_config_if_enabled(&self) {
        if !self.settings.load().is_ok_and(|s| s.ssh_config) {
            return;
        }
        if self.cli_temporary {
            eprintln!("anclav: ssh config entries not refreshed: this anclav runs from a temporary place");
            return;
        }
        // The app writes the same file: the list is read under the file's
        // lock, so a write made from an older list never lands last.
        let _held = match anclav_store_fs::hold_ssh_entries(&self.layout) {
            Ok(held) => held,
            Err(err) => {
                eprintln!("anclav: ssh config entries not refreshed: {err}");
                return;
            }
        };
        let Ok(profiles) = self.profile_service().list() else {
            return;
        };
        let mut logins = Vec::new();
        for profile in &profiles {
            if let Ok(entry) = self.ssh.login(profile, &self.runtime, &self.keys) {
                logins.push((profile.id.clone(), entry));
            }
        }
        let entries = anclav_ssh::HostEntries {
            path: self.layout.ssh_entries(),
        };
        if let Err(err) = entries.write(&logins) {
            eprintln!("anclav: ssh config entries not refreshed: {err}");
        }
    }
}
