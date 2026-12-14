//! Browser extension management (ADR 0013): inspecting `.xpi` packages on the
//! host (from Mozilla Add-ons or a local file), streaming verified archives to
//! the guest while the browser is closed, toggling enabled state, and removing
//! extensions.

use anclav_domain::{
    ADDON_BYTES_MAX, ADDON_CHUNK_BYTES, ADDONS_MAX, AddonAnswer, AddonAsk, AddonError, AddonId,
    AddonManifest, BrowserAddon, BrowserPersona, Bytes, DataRefusal, Profile, ProfileId, inspect_xpi,
    parse_amo_slug, sha256_hex,
};
use rand::Rng;

use crate::browser::BrowserService;
use crate::browser_data::{BROWSER_DATA_CLOSE_POLL, BROWSER_DATA_CLOSE_TIMEOUT};
use crate::error::{AppError, StepExt};
use crate::ports::{ImageCatalog, MachineRuntime, PortResult, ProfileStore};
use crate::stored::{load, update};

/// Bytes downloaded from Mozilla Add-ons together with their expected SHA-256.
#[derive(Debug, Clone)]
pub struct FetchedAddon {
    pub bytes: Vec<u8>,
    pub sha256: String,
}

/// Port for fetching an extension `.xpi` from `addons.mozilla.org` over HTTPS.
pub trait AddonFetcher {
    fn fetch_amo(&self, slug: &str) -> PortResult<FetchedAddon>;
}

/// Host-side preview of an `.xpi` before it is sent to the guest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectedAddon {
    pub manifest: AddonManifest,
    pub sha256: String,
    pub size: u64,
}

impl<S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'_, S, R, I> {
    /// Inspects raw `.xpi` bytes on the host: checks size, archive safety
    /// (anti-ZipSlip, no symlinks, CRC-32), and parses `manifest.json`.
    pub fn inspect_addon_bytes(bytes: &[u8]) -> Result<InspectedAddon, AppError> {
        if bytes.len() > ADDON_BYTES_MAX {
            return Err(AddonError::TooLarge.into());
        }
        let (manifest, sha256) = inspect_xpi(bytes)?;
        Ok(InspectedAddon {
            manifest,
            sha256,
            size: bytes.len() as u64,
        })
    }

    /// Fetches the latest `.xpi` for an AMO URL or slug via `fetcher`, verifies
    /// its SHA-256, and inspects its `manifest.json` on the host.
    pub fn fetch_and_inspect_amo(
        source: &str,
        fetcher: &impl AddonFetcher,
    ) -> Result<(InspectedAddon, Vec<u8>), AppError> {
        let slug = parse_amo_slug(source)?;
        let download = fetcher
            .fetch_amo(&slug)
            .step("fetch the extension from Firefox Add-ons")?;
        if download.bytes.len() > ADDON_BYTES_MAX {
            return Err(AddonError::TooLarge.into());
        }
        if sha256_hex(&download.bytes) != download.sha256 {
            return Err(AddonError::HashMismatch.into());
        }
        let inspected = Self::inspect_addon_bytes(&download.bytes)?;
        Ok((inspected, download.bytes))
    }

    /// Installs an inspected `.xpi` into the guest's `~/.local/share/browser-addons/<id>/`
    /// while the browser is closed, then records it in the profile's persona.
    pub fn install_addon(
        &self,
        id: &ProfileId,
        bytes: &[u8],
        rng: &mut impl Rng,
    ) -> Result<(Profile, BrowserAddon), AppError> {
        self.check(id)?;
        if self.ready(id)? {
            return Err(AppError::BrowserOpen(id.clone()));
        }
        let inspected = Self::inspect_addon_bytes(bytes)?;
        let profile = load(self.store, id)?;
        if let Some(persona) = profile.browser.as_ref() {
            if persona.addons().iter().any(|a| a.id == inspected.manifest.id) {
                return Err(AddonError::Duplicate(inspected.manifest.id.as_str().to_owned()).into());
            }
            if persona.addons().len() >= ADDONS_MAX {
                return Err(AddonError::TooMany.into());
            }
        }
        let transfer = match self.addon_ask(
            id,
            AddonAsk::Begin {
                id: inspected.manifest.id.clone(),
                size: inspected.size,
                sha256: inspected.sha256.clone(),
            },
        )? {
            AddonAnswer::Transfer { transfer } => transfer,
            AddonAnswer::Done => return Err(AppError::BrowserData(id.clone())),
        };
        for chunk in bytes.chunks(ADDON_CHUNK_BYTES) {
            if let Err(e) = self.addon_ask(
                id,
                AddonAsk::Chunk {
                    transfer,
                    bytes: Bytes(chunk.to_vec()),
                },
            ) {
                let _ = self.runtime.browser_addon(id, AddonAsk::Cancel { transfer });
                return Err(e);
            }
        }
        if let Err(e) = self.addon_ask(id, AddonAsk::Finish { transfer }) {
            let _ = self.runtime.browser_addon(id, AddonAsk::Cancel { transfer });
            return Err(e);
        }
        let addon = BrowserAddon {
            id: inspected.manifest.id,
            name: inspected.manifest.name,
            version: inspected.manifest.version,
            sha256: inspected.sha256,
            enabled: true,
        };
        let (updated, ()) = update(self.store, id, |p| {
            let persona = p.browser.get_or_insert_with(|| BrowserPersona::generate(rng));
            persona.add_addon(addon.clone())?;
            Ok(())
        })?;
        Ok((updated, addon))
    }

    /// Installs an inspected `.xpi`, optionally closing a running browser first.
    pub fn install_addon_with_close(
        &self,
        id: &ProfileId,
        bytes: &[u8],
        close_if_open: bool,
        rng: &mut impl Rng,
    ) -> Result<(Profile, BrowserAddon), AppError> {
        self.check(id)?;
        let inspected = Self::inspect_addon_bytes(bytes)?;
        let profile = load(self.store, id)?;
        if let Some(persona) = profile.browser.as_ref() {
            if persona.addons().iter().any(|a| a.id == inspected.manifest.id) {
                return Err(AddonError::Duplicate(inspected.manifest.id.as_str().to_owned()).into());
            }
            if persona.addons().len() >= ADDONS_MAX {
                return Err(AddonError::TooMany.into());
            }
        }
        if close_if_open && self.ready(id)? {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        self.install_addon(id, bytes, rng)
    }

    /// Toggles an installed extension on or off (applies on the browser's next start).
    pub fn set_addon_enabled(
        &self,
        id: &ProfileId,
        addon_id: &AddonId,
        enabled: bool,
        rng: &mut impl Rng,
    ) -> Result<Profile, AppError> {
        update(self.store, id, |p| {
            let persona = p.browser.get_or_insert_with(|| BrowserPersona::generate(rng));
            persona.set_addon_enabled(addon_id, enabled)?;
            Ok(())
        })
        .map(|(profile, ())| profile)
    }

    /// Removes an installed extension from the guest (while browser is closed)
    /// and from the profile's persona.
    pub fn remove_addon(&self, id: &ProfileId, addon_id: &AddonId) -> Result<Profile, AppError> {
        self.check(id)?;
        if self.ready(id)? {
            return Err(AppError::BrowserOpen(id.clone()));
        }
        self.addon_ask(id, AddonAsk::Remove { id: addon_id.clone() })?;
        update(self.store, id, |p| {
            if let Some(persona) = p.browser.as_mut() {
                persona.remove_addon(addon_id)?;
            }
            Ok(())
        })
        .map(|(profile, ())| profile)
    }

    /// Removes an installed extension, optionally closing a running browser first.
    pub fn remove_addon_with_close(
        &self,
        id: &ProfileId,
        addon_id: &AddonId,
        close_if_open: bool,
    ) -> Result<Profile, AppError> {
        self.check(id)?;
        if close_if_open && self.ready(id)? {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        self.remove_addon(id, addon_id)
    }

    fn addon_ask(&self, id: &ProfileId, ask: AddonAsk) -> Result<AddonAnswer, AppError> {
        match self
            .runtime
            .browser_addon(id, ask)
            .step("manage the browser's extensions")?
        {
            Ok(answer) => Ok(answer),
            Err(DataRefusal::BrowserRunning) => Err(AppError::BrowserOpen(id.clone())),
            Err(DataRefusal::NoBrowser) => Err(AppError::NoBrowser(id.clone())),
            Err(DataRefusal::Failed) => Err(AppError::BrowserData(id.clone())),
        }
    }
}

#[cfg(test)]
#[path = "browser_addons_tests.rs"]
mod tests;
