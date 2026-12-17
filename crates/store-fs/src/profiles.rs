//! Profiles and their machine state as JSON files.

use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;

use anclav_app::{MachineState, ProfileLock, ProfileStore, UnreadableProfile};
use anclav_domain::{
    BrowserPersona, Components, FontSystem, HarnessPermissions, HostBuildMode, JournalSettings, Presets,
    Profile, ProfileId, Resources,
};
use serde::{Deserialize, Serialize};

use crate::json;
use crate::layout::Layout;
use crate::profile_file;
use crate::profile_locks;
use crate::retired_ids;

type Result<T> = std::result::Result<T, anclav_app::AdapterError>;

pub(crate) const PROFILE_FILE: &str = "profile.json";
const STATE_FILE: &str = "state.json";
const HARNESS_PERMISSIONS_FILE: &str = "harness-permissions.json";
/// Held while a claim on what profiles share is checked and made (`ProfileStore::claims_lock`).
const CLAIMS_LOCK: &str = "claims.lock";
/// Beside a profile's folder while it is made but not whole yet.
const UNFINISHED_MARK: &str = ".unfinished";

#[derive(Debug, Clone)]
pub struct FsProfiles {
    layout: Layout,
}

/// Why a profile file cannot be read, in words that never quote its content.
fn why_unreadable(e: &io::Error) -> String {
    let Some(json) = e.get_ref().and_then(|i| i.downcast_ref::<serde_json::Error>()) else {
        return e.kind().to_string();
    };
    let what = match json.classify() {
        serde_json::error::Category::Syntax => "it is not valid JSON",
        serde_json::error::Category::Eof => "it is cut short",
        serde_json::error::Category::Data => "another version wrote it (a field this one does not know)",
        serde_json::error::Category::Io => "it cannot be read",
    };
    format!("{what} (line {}, column {})", json.line(), json.column())
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    applied_revision: Option<u32>,
    #[serde(default)]
    image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    presets: Option<Presets>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser: Option<BrowserPersona>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resources: Option<Resources>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    components: Option<Components>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    forget_browser_data: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fonts: Option<FontSystem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    browser_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    host_build_mode: Option<HostBuildMode>,
    #[serde(default, skip_serializing)]
    host_build_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    persona_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agents_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    journal: Option<JournalSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    harness_permissions: Option<HarnessPermissions>,
}

impl FsProfiles {
    pub fn new(layout: Layout) -> Self {
        Self { layout }
    }

    fn unfinished_mark(&self, id: &ProfileId) -> std::path::PathBuf {
        self.layout
            .profiles()
            .join(format!("{}{UNFINISHED_MARK}", id.as_str()))
    }
}

impl ProfileStore for FsProfiles {
    fn list(&self) -> Result<Vec<Profile>> {
        let mut out = Vec::new();
        let entries = match fs::read_dir(self.layout.profiles()) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
            Err(e) => return Err(e.into()),
        };
        // A stray file (Finder's .DS_Store) or one broken profile must not hide the
        // others: skip what is not a readable profile folder.
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            if let Ok(Some(p)) = profile_file::read(&entry.path().join(PROFILE_FILE)) {
                out.push(p);
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    fn unreadable(&self) -> Result<Vec<UnreadableProfile>> {
        let Ok(entries) = fs::read_dir(self.layout.profiles()) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let reason = match profile_file::read(&entry.path().join(PROFILE_FILE)) {
                Ok(Some(_)) => continue,
                Ok(None) => "it has no profile.json".to_owned(),
                Err(e) => why_unreadable(&e),
            };
            out.push(UnreadableProfile {
                folder: entry.file_name().to_string_lossy().into_owned(),
                reason,
            });
        }
        out.sort_by(|a, b| a.folder.cmp(&b.folder));
        Ok(out)
    }

    fn load(&self, id: &ProfileId) -> Result<Option<Profile>> {
        Ok(profile_file::read(&self.layout.profile(id).join(PROFILE_FILE))?)
    }

    fn save(&self, profile: &Profile) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(
            &self.layout.profile(&profile.id).join(PROFILE_FILE),
            profile,
        )?)
    }

    /// The profile's folder is made exclusively: of two creations of one id
    /// (two windows, the app and the command line) only one gets it. A deleted
    /// profile's id is never made again (see `retired_ids`): the caller takes
    /// the next one.
    fn create(&self, profile: &Profile) -> Result<bool> {
        crate::data_format::admit(self.layout.home())?;
        if retired_ids::is_retired(self.layout.home(), &profile.id)? {
            return Ok(false);
        }
        let dir = self.layout.profile(&profile.id);
        if let Some(all) = dir.parent() {
            json::private_dir(all)?;
        }
        match fs::DirBuilder::new().mode(json::PRIVATE_DIR).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) => return Err(e.into()),
        }
        if let Err(e) = json::write(&dir.join(PROFILE_FILE), profile) {
            // Not left as a folder without a profile, which holds the id.
            let _ = fs::remove_dir_all(&dir);
            return Err(e.into());
        }
        Ok(true)
    }

    /// `locks/<id>.lock` (see `profile_locks`).
    fn lock(&self, id: &ProfileId) -> Result<ProfileLock> {
        Ok(profile_locks::wait_for(
            &self.layout.locks(),
            &self.layout.lock(id),
        )?)
    }

    fn try_lock(&self, id: &ProfileId) -> Result<Option<ProfileLock>> {
        Ok(profile_locks::try_take(
            &self.layout.locks(),
            &self.layout.lock(id),
        )?)
    }

    /// `locks/<id>.machine.lock` (see `profile_locks`).
    fn machine_lock(&self, id: &ProfileId) -> Result<ProfileLock> {
        Ok(profile_locks::wait_for(
            &self.layout.locks(),
            &self.layout.machine_lock(id),
        )?)
    }

    /// `claims.lock` in the data directory (a file that stays, like `proxies.lock`).
    fn claims_lock(&self) -> Result<ProfileLock> {
        Ok(ProfileLock::new(json::hold(
            &self.layout.home().join(CLAIMS_LOCK),
            false,
        )?))
    }

    /// `locks/<id>.session.lock` (see `profile_locks`).
    fn try_lease(&self, id: &ProfileId) -> Result<Option<ProfileLock>> {
        Ok(profile_locks::try_take(
            &self.layout.locks(),
            &self.layout.lease(id),
        )?)
    }

    /// `profiles/<id>.unfinished`: beside the folder, so it is there before the
    /// folder is made and after it is gone; `list` skips it (not a folder).
    fn set_unfinished(&self, id: &ProfileId, unfinished: bool) -> Result<()> {
        let mark = self.unfinished_mark(id);
        if unfinished {
            json::private_dir(&self.layout.profiles())?;
            return Ok(json::write(&mark, &id)?);
        }
        match fs::remove_file(mark) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn unfinished(&self) -> Result<Vec<ProfileId>> {
        let entries = match fs::read_dir(self.layout.profiles()) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out: Vec<ProfileId> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name();
                let id = name.to_str()?.strip_suffix(UNFINISHED_MARK)?;
                ProfileId::try_from(id).ok()
            })
            .collect();
        out.sort();
        Ok(out)
    }

    /// The id is retired first: a new profile never gets it, even when the
    /// folder could not be removed whole. Under the events' lock, so no event
    /// recorded meanwhile makes the folder again.
    fn delete(&self, id: &ProfileId) -> Result<()> {
        retired_ids::retire(self.layout.home(), id)?;
        let _events = crate::events::hold(&self.layout, id)?;
        match fs::remove_dir_all(self.layout.profile(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.set_unfinished(id, false)
    }

    fn state(&self, id: &ProfileId) -> Result<MachineState> {
        let s: StateFile = json::read(&self.layout.profile(id).join(STATE_FILE))?.unwrap_or_default();
        Ok(MachineState {
            applied_revision: s.applied_revision,
            image: s.image,
            presets: s.presets,
            browser: s.browser,
            resources: s.resources,
            components: s.components,
            forget_browser_data: s.forget_browser_data,
            fonts: s.fonts,
            browser_override: s.browser_override,
            host_build_mode: s.host_build_mode.or_else(|| {
                s.host_build_enabled.map(|enabled| {
                    if enabled {
                        HostBuildMode::Restricted
                    } else {
                        HostBuildMode::Off
                    }
                })
            }),
            persona_enabled: s.persona_enabled,
            agents_enabled: s.agents_enabled,
            journal: s.journal,
            harness_permissions: s.harness_permissions,
        })
    }

    fn set_state(&self, id: &ProfileId, state: &MachineState) -> Result<()> {
        let s = StateFile {
            applied_revision: state.applied_revision,
            image: state.image.clone(),
            presets: state.presets.clone(),
            browser: state.browser.clone(),
            resources: state.resources,
            components: state.components.clone(),
            forget_browser_data: state.forget_browser_data,
            fonts: state.fonts,
            browser_override: state.browser_override.clone(),
            host_build_mode: state.host_build_mode,
            host_build_enabled: None,
            persona_enabled: state.persona_enabled,
            agents_enabled: state.agents_enabled,
            journal: state.journal,
            harness_permissions: state.harness_permissions.clone(),
        };
        crate::data_format::admit(self.layout.home())?;
        Ok(json::write(&self.layout.profile(id).join(STATE_FILE), &s)?)
    }

    fn harness_permissions(&self, id: &ProfileId) -> Result<HarnessPermissions> {
        Ok(json::read(&self.layout.profile(id).join(HARNESS_PERMISSIONS_FILE))?.unwrap_or_default())
    }

    fn set_harness_permissions(&self, id: &ProfileId, permissions: &HarnessPermissions) -> Result<()> {
        crate::data_format::admit(self.layout.home())?;
        let path = self.layout.profile(id).join(HARNESS_PERMISSIONS_FILE);
        if permissions.is_empty() {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => return Ok(()),
            }
        }
        Ok(json::write(&path, permissions)?)
    }
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
pub(crate) mod tests;
