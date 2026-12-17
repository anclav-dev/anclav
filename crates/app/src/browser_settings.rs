//! The browser's settings (ADR 0013): one changed at a time, kept in the profile,
//! applied when the browser next starts. A value the machine cannot back is
//! refused; one that is only unusual is kept and shown with its warning.

use anclav_domain::{
    BrowserChange, BrowserPersona, ExitAddress, LanguageTag, Profile, ProfileId, primary_locale_for_country,
    primary_timezone_for_country, zone_place,
};
use rand::Rng;

use crate::browser::{BrowserService, BrowserStatus};
use crate::error::{AppError, StepExt};
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore, RuntimeStatus};
use crate::stored::{load, update};

impl<S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'_, S, R, I> {
    /// Changes one setting. Refused when it makes the browser claim what the
    /// machine cannot back (more cores than it has); a rule broken before the
    /// change (the machine got fewer cores since) does not stop other changes.
    pub fn change(
        &self,
        id: &ProfileId,
        change: BrowserChange,
        rng: &mut impl Rng,
    ) -> Result<Profile, AppError> {
        let current = load(self.store, id)?;
        let exit = self.exit_address_for(id, &current.exit);
        update(self.store, id, |profile| {
            let before = profile
                .browser
                .clone()
                .unwrap_or_else(|| BrowserPersona::generate(rng));
            let after = before.changed(change)?;
            let was = before.resolve(&profile.device, &profile.resources, exit.as_ref());
            if let Some(block) = after
                .resolve(&profile.device, &profile.resources, exit.as_ref())
                .blocks()
                .find(|b| !was.findings.contains(b))
            {
                return Err(AppError::BrowserBlocked(block.clone()));
            }
            profile.browser = Some(after);
            Ok(())
        })
        .map(|(profile, ())| profile)
    }

    /// Resets browser identity & place overrides to «Auto» (Linux matching the
    /// machine, valid screen) and, when `align_exit` is true, aligns the
    /// device's time zone and locale with the exit's country (or aligns locale
    /// with the device's own time zone when no exit country is known) so guest
    /// OS, browser and exit match with 0 `BrowserFinding` warnings.
    pub fn match_device(
        &self,
        id: &ProfileId,
        align_exit: bool,
        rng: &mut impl Rng,
    ) -> Result<Profile, AppError> {
        let exit_country = if align_exit {
            let current = load(self.store, id)?;
            match self.exit_address_for(id, &current.exit) {
                Some(ExitAddress::Found {
                    country: Some(cc), ..
                }) => Some(cc),
                _ => None,
            }
        } else {
            None
        };
        update(self.store, id, |profile| {
            let before = profile
                .browser
                .clone()
                .unwrap_or_else(|| BrowserPersona::generate(rng));
            profile.browser = Some(before.matched_device(rng));
            if align_exit {
                let mut device_changed = false;
                if let Some(cc) = exit_country.as_deref() {
                    if let Some(tz) = primary_timezone_for_country(cc)
                        && profile.device.timezone != tz
                    {
                        profile.device.timezone = tz;
                        device_changed = true;
                    }
                    if let Some(loc) = primary_locale_for_country(cc)
                        && profile.device.locale != loc
                    {
                        profile.device.locale = loc;
                        device_changed = true;
                    }
                } else if let Some((zone_cc, _)) = zone_place(profile.device.timezone.as_str())
                    && LanguageTag::of_locale(&profile.device.locale)
                        .parts()
                        .1
                        .is_some_and(|r| r != zone_cc)
                    && let Some(loc) = primary_locale_for_country(zone_cc)
                    && profile.device.locale != loc
                {
                    profile.device.locale = loc;
                    device_changed = true;
                }
                if device_changed {
                    profile.device_revision += 1;
                }
            }
            Ok(())
        })
        .map(|(profile, ())| profile)
    }

    /// Another device for the sites: randomizes all coherent device fingerprint
    /// traits for the active OS (`BrowserPersona::renewed_for`), bounded by the
    /// machine's cores and keeping Place settings untouched.
    pub fn new_fingerprint(&self, id: &ProfileId, rng: &mut impl Rng) -> Result<Profile, AppError> {
        update(self.store, id, |profile| {
            let machine_cores = profile.resources.cores;
            let persona = profile
                .browser
                .get_or_insert_with(|| BrowserPersona::generate(rng));
            *persona = persona.renewed_for(machine_cores, rng);
            Ok(())
        })
        .map(|(profile, ())| profile)
    }

    /// The browser runs with another persona than the profile has now: the
    /// change waits for its next start.
    pub fn changed_since_start(&self, id: &ProfileId) -> Result<bool, AppError> {
        let running = matches!(
            self.runtime.status(id).step("read the machine's state")?,
            RuntimeStatus::Running {
                browser: Some(BrowserStatus::Running { .. }),
                ..
            }
        );
        if !running {
            return Ok(false);
        }
        let started = self.store.state(id).step("load machine state")?.browser;
        Ok(started.is_some() && started != load(self.store, id)?.browser)
    }
}

#[cfg(test)]
#[path = "browser_settings_tests.rs"]
mod tests;
