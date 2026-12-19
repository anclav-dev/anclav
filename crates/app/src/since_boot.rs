//! What of a profile changed since its machine booted, and the fonts a machine
//! boots with (ADR 0013).

use std::path::PathBuf;

use anclav_domain::{FontSystem, HostBuildMode, Profile, PublicExit};

use crate::error::{AppError, StepExt};
use crate::ports::{MachineDisks, MachineState, RuntimeStatus};

/// What of a profile changed since its running machine booted; each applies
/// after a stop and a start.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each says on its own what changed since the boot"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SinceBoot {
    pub device: bool,
    pub exit: bool,
    /// The no-telemetry presets or the block list.
    pub presets: bool,
    /// The cores or the memory (a larger disk is grown as the device is).
    pub resources: bool,
    /// An optional component turned on or off (ADR 0018).
    pub components: bool,
    /// The fonts of the system the browser claims: taken since, or another
    /// system's attached (ADR 0013).
    pub fonts: bool,
    /// A newer Camoufox browser override was installed or changed since boot.
    pub browser_override: bool,
    /// The opt-in sandboxed host build bridge turned on or off (ADR 0030).
    pub host_build: bool,
    /// The optional isolated device-identity module turned on or off.
    pub persona: bool,
    /// The agents' request journal settings changed (ADR 0025).
    pub journal: bool,
}

impl SinceBoot {
    /// `booted`: what the machine started with, as far as it is known. The
    /// fonts need the disks: [`crate::MachineService::since_boot`] adds them.
    pub fn of(profile: &Profile, status: &RuntimeStatus, booted: &MachineState) -> Self {
        Self::of_resolved(profile, &profile.exit, status, booted)
    }

    /// Like [`Self::of`], comparing against a resolved `current_exit` so edits
    /// to a referenced saved proxy register as changed since boot.
    pub fn of_resolved(
        profile: &Profile,
        current_exit: &PublicExit,
        status: &RuntimeStatus,
        booted: &MachineState,
    ) -> Self {
        if profile.is_direct_host() {
            return Self::default();
        }
        match status {
            RuntimeStatus::Running {
                applied_revision,
                exit,
                ..
            } => Self {
                device: applied_revision.is_some_and(|r| r != profile.device_revision),
                exit: exit.as_ref().is_some_and(|e| e != current_exit),
                presets: booted
                    .presets
                    .as_ref()
                    .is_some_and(|p| *p != profile.presets.effective(profile.agents_enabled))
                    || booted.agents_enabled.unwrap_or(true) != profile.agents_enabled,
                resources: booted.resources.is_some_and(|r| {
                    (r.cores, r.memory_mib) != (profile.resources.cores, profile.resources.memory_mib)
                }),
                components: booted
                    .components
                    .as_ref()
                    .is_some_and(|c| *c != profile.components),
                fonts: false,
                browser_override: false,
                host_build: booted.host_build_mode.unwrap_or(HostBuildMode::Off) != profile.host_build_mode,
                persona: booted.persona_enabled.unwrap_or(true) != profile.persona_enabled,
                journal: profile.location.is_local() && booted.journal.unwrap_or_default() != profile.journal,
            },
            RuntimeStatus::Stopped { .. } => Self::default(),
        }
    }

    pub fn any(self) -> bool {
        self.device
            || self.exit
            || self.presets
            || self.resources
            || self.components
            || self.fonts
            || self.browser_override
            || self.host_build
            || self.persona
            || self.journal
    }

    /// With the fonts: those the machine would boot with now against those
    /// it `booted` with.
    pub fn with_fonts(
        self,
        profile: &Profile,
        booted: &MachineState,
        disks: &impl MachineDisks,
    ) -> Result<Self, AppError> {
        let wanted = fonts_for(profile, disks)?.map(|(system, _)| system);
        Ok(Self {
            fonts: wanted != booted.fonts,
            ..self
        })
    }

    /// With the active Camoufox override: compares `active_override_sha256`
    /// against what the machine `booted` with. Applies only to local machines
    /// whose profile has the browser component enabled.
    #[must_use]
    pub fn with_browser_override(
        self,
        profile: &Profile,
        booted: &MachineState,
        active_override_sha256: Option<&str>,
    ) -> Self {
        let applies = profile.location.is_local() && profile.has_browser();
        Self {
            browser_override: applies && booted.browser_override.as_deref() != active_override_sha256,
            ..self
        }
    }
}

/// The fonts a profile's machine boots with: those of the system its browser
/// claims, when it has the browser, runs on this computer (the fonts are its)
/// and they were taken.
pub(crate) fn fonts_for(
    profile: &Profile,
    disks: &impl MachineDisks,
) -> Result<Option<(FontSystem, PathBuf)>, AppError> {
    let system = profile.browser.as_ref().and_then(|b| b.os().fonts());
    let here = profile.has_browser() && profile.location.is_local();
    let Some(system) = system.filter(|_| here) else {
        return Ok(None);
    };
    Ok(disks
        .fonts(system)
        .step("read the fonts")?
        .map(|disk| (system, disk.path)))
}

#[cfg(test)]
#[path = "since_boot_tests.rs"]
mod tests;
