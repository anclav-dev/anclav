//! Agent apps reach the machines by name (Settings → SSH for agent apps): a file of
//! `Host` entries in the data directory, kept in step with the profiles, and one
//! `Include` line for it in `~/.ssh/config` while the setting is on.

use std::sync::{Mutex, PoisonError};

use anclav_app::ProfileStore;
use anclav_domain::{Profile, ProfileId};
use anclav_ssh::{HostEntries, IncludeLine};

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};

/// Serializes `refresh` (startup/watcher) and `set` (user toggle) so concurrent
/// updates never race or overwrite each other.
static SSH_LOCK: Mutex<()> = Mutex::new(());

fn entries(core: &Core) -> HostEntries {
    HostEntries {
        path: core.layout.ssh_entries(),
    }
}

pub fn include(core: &Core) -> CommandResult<IncludeLine> {
    Ok(IncludeLine::new(IncludeLine::user_config(), &entries(core))?)
}

/// Truthfully reports whether SSH config integration is both enabled in
/// settings and currently installed in `~/.ssh/config`.
pub fn is_enabled(core: &Core) -> bool {
    core.settings().is_ok_and(|s| s.ssh_config)
        && include(core)
            .ok()
            .and_then(|inc| inc.installed().ok())
            .unwrap_or(false)
}

/// Builds SSH logins for all profiles, skipping any individual profile that
/// fails (e.g. an unreachable remote server) so the remaining entries stay fresh.
fn collect_logins<T, E: std::fmt::Display>(
    profiles: &[Profile],
    mut login: impl FnMut(&Profile) -> Result<T, E>,
) -> Vec<(ProfileId, T)> {
    let mut logins = Vec::new();
    for p in profiles {
        match login(p) {
            Ok(entry) => logins.push((p.id.clone(), entry)),
            Err(e) => eprintln!("anclav: ssh entry for {} skipped: {e}", p.id),
        }
    }
    logins
}

fn write_entries(core: &Core) -> CommandResult<()> {
    if !core.cli.exists() {
        return Err(CommandError::new(Code::CliMissing).with("path", core.cli.display()));
    }
    // The command line writes the same file: the list is read under the
    // file's lock, so a write made from an older list never lands last.
    let _held = anclav_store_fs::hold_ssh_entries(&core.layout)?;
    let profiles = core.profiles.list()?;
    // Pure config generation: never triggers synchronous remote SSH probes under SSH_LOCK.
    let logins = collect_logins(&profiles, |p| core.login_config(p));
    entries(core).write(&logins)?;
    Ok(())
}

/// Rewrites the entries and verifies `~/.ssh/config`'s `Include` line when the
/// setting is on (self-healing migrated or manually edited configs). A failure
/// here must not fail the change itself: it is reported and the next change retries.
pub fn refresh(core: &Core) {
    let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let on = core.settings().is_ok_and(|s| s.ssh_config);
    if !on {
        return;
    }
    if let Err(e) = core.ensure_lasting_cli() {
        eprintln!("anclav: ssh entries not refreshed while anclav runs from a temporary place: {e}");
        return;
    }
    if let Err(e) = write_entries(core) {
        eprintln!("anclav: ssh entries not written: {e}");
    }
    if let Err(e) = include(core).and_then(|inc| Ok(inc.install()?)) {
        eprintln!("anclav: ssh config include not updated: {e}");
    }
}

/// Takes the entries file out when a `ProxyCommand` in it names a command
/// line that is gone or died with its run (`is_dead_cli`), for a run that has
/// no lasting one to write instead; the `Include` line stays and finds nothing.
/// `true` when it was taken out.
pub fn take_out_dead(core: &Core) -> bool {
    let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let entries = entries(core);
    let dead = entries
        .proxy_programs()
        .is_ok_and(|programs| programs.iter().any(|p| anclav_store_fs::is_dead_cli(p)));
    if !dead {
        return false;
    }
    match entries.remove() {
        Ok(()) => true,
        Err(e) => {
            eprintln!("anclav: ssh entries naming a dead command line not removed: {e}");
            false
        }
    }
}

fn set_with_config(core: &Core, on: bool, user_ssh_config: std::path::PathBuf) -> CommandResult<()> {
    let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let include = IncludeLine::new(user_ssh_config, &entries(core))?;
    if on {
        core.ensure_lasting_cli()?;
        write_entries(core)?;
        include.install()?;
    } else {
        include.uninstall()?;
        entries(core).remove()?;
    }
    core.settings.update(|s| s.ssh_config = on)?;
    Ok(())
}

/// Turns the setting on or off: the entries and the one line in the person's
/// config come and go together.
pub fn set(core: &Core, on: bool) -> CommandResult<()> {
    set_with_config(core, on, IncludeLine::user_config())
}

fn ensure_enabled_with_config(core: &Core, user_ssh_config: std::path::PathBuf) -> CommandResult<()> {
    let _guard = SSH_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    core.ensure_lasting_cli()?;
    let include = IncludeLine::new(user_ssh_config, &entries(core))?;
    write_entries(core)?;
    include.install()?;
    if !core.settings().is_ok_and(|s| s.ssh_config) {
        core.settings.update(|s| s.ssh_config = true)?;
    }
    Ok(())
}

/// Ensures SSH host entries and `~/.ssh/config`'s `Include` line exist and are
/// up to date, flipping `settings.ssh_config` on if currently off. Refuses
/// while the command line's path is gone when this run ends.
pub fn ensure_enabled(core: &Core) -> CommandResult<()> {
    ensure_enabled_with_config(core, IncludeLine::user_config())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use anclav_store_fs::{Layout, ProgramDirs, Vault};

    use super::*;
    use crate::views::tests::profile;

    #[test]
    fn collect_logins_skips_failing_profile_and_keeps_the_rest() {
        let profiles = vec![profile("local-a"), profile("remote-down"), profile("local-b")];
        let logins = collect_logins(&profiles, |p| {
            if p.id.as_str() == "remote-down" {
                Err("server unreachable")
            } else {
                Ok(anclav_ssh::ssh_alias(&p.id))
            }
        });
        let got: Vec<(&str, &str)> = logins
            .iter()
            .map(|(id, alias)| (id.as_str(), alias.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![("local-a", "anclav-local-a"), ("local-b", "anclav-local-b")]
        );
    }

    #[test]
    fn ensure_enabled_refuses_app_translocated_without_writing_config() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let translocated = PathBuf::from(
            "/private/var/folders/xx/yy/T/AppTranslocation/12345/d/anclav.app/Contents/MacOS/anclav",
        );
        let core = Core::new(layout, vault, PathBuf::new(), translocated);
        let ssh_config = dir.path().join("ssh_config_user");

        let err = ensure_enabled_with_config(&core, ssh_config.clone()).unwrap_err();
        assert_eq!(err.code, Code::ExternalApp);
        assert_eq!(err.params.get("why").map(String::as_str), Some("appTranslocated"));
        assert!(!ssh_config.exists());
        assert!(!core.layout.ssh_entries().exists());
        assert!(!core.settings().unwrap().ssh_config);
    }

    #[test]
    fn set_on_refuses_app_translocated_without_writing_config() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let translocated = PathBuf::from(
            "/private/var/folders/xx/yy/T/AppTranslocation/12345/d/anclav.app/Contents/MacOS/anclav",
        );
        let core = Core::new(layout, vault, PathBuf::new(), translocated);
        let ssh_config = dir.path().join("ssh_config_user");

        let err = set_with_config(&core, true, ssh_config.clone()).unwrap_err();
        assert_eq!(err.code, Code::ExternalApp);
        assert_eq!(err.params.get("why").map(String::as_str), Some("appTranslocated"));
        assert!(!ssh_config.exists());
        assert!(!core.layout.ssh_entries().exists());
        assert!(!core.settings().unwrap().ssh_config);
    }

    #[test]
    fn ensure_enabled_writes_entries_installs_include_and_repairs_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, ProgramDirs::only(Vec::new()));
        let cli = dir.path().join("anclav");
        std::fs::write(&cli, b"").unwrap();
        let core = Core::new(layout, vault, PathBuf::new(), cli);
        let ssh_config = dir.path().join("ssh_config_user");

        ensure_enabled_with_config(&core, ssh_config.clone()).unwrap();
        assert!(core.settings().unwrap().ssh_config);
        assert!(core.layout.ssh_entries().exists());
        assert!(
            IncludeLine::new(ssh_config.clone(), &entries(&core))
                .unwrap()
                .installed()
                .unwrap()
        );

        // Removing the entries file and Include line while ssh_config is already true
        // is self-healed by calling ensure_enabled again.
        std::fs::remove_file(core.layout.ssh_entries()).unwrap();
        std::fs::write(&ssh_config, "# empty\n").unwrap();
        ensure_enabled_with_config(&core, ssh_config.clone()).unwrap();
        assert!(core.layout.ssh_entries().exists());
        assert!(
            IncludeLine::new(ssh_config, &entries(&core))
                .unwrap()
                .installed()
                .unwrap()
        );
    }
}
