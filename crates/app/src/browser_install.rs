//! Installing and removing the profile's browser (ADR 0018, lean): a switch in
//! the profile. Its layer comes with the image, so nothing is fetched. A machine
//! gets or loses the layer at its next start: libkrun cannot add a disk to a
//! running one, so the person restarts it when they choose. Removing it may
//! delete the browser's data in the machine: at once in a running one, at the
//! next start of a stopped one.

use anclav_domain::{Component, FileAnswer, FileAsk, FileRefusal, Profile, ProfileId, browser_data_in};

use crate::browser::BrowserService;
use crate::browser_data::{BROWSER_DATA_CLOSE_POLL, BROWSER_DATA_CLOSE_TIMEOUT};
use crate::error::{AppError, StepExt};
use crate::machines::bootable_image;
use crate::ports::{ImageCatalog, MachineRuntime, ProfileStore};
use crate::stored::Locked;

impl<S: ProfileStore, R: MachineRuntime, I: ImageCatalog> BrowserService<'_, S, R, I> {
    /// Turns the browser on or off. Enabling requires a compatible local guest
    /// image that carries the browser layer; disabling always succeeds. Off: an
    /// open browser is closed, and with `forget_data` its data in the machine
    /// goes (kept otherwise, used again if it comes back).
    pub fn set_installed(&self, id: &ProfileId, on: bool, forget_data: bool) -> Result<Profile, AppError> {
        let running = self.ready(id).ok();
        if !on && running == Some(true) {
            self.close_and_wait(id, BROWSER_DATA_CLOSE_TIMEOUT, BROWSER_DATA_CLOSE_POLL)?;
        }
        let locked = Locked::take(self.store, id)?;
        let (profile, ()) = locked.update(|p| {
            if on && !p.is_direct_host() {
                let image = bootable_image(self.images, self.runtime)?;
                if image.browser_layer.is_none() {
                    return Err(AppError::NoBrowser(id.clone()));
                }
            }
            p.components.set(Component::Browser, on);
            Ok(())
        })?;
        if on || !forget_data {
            return Ok(profile);
        }
        if running.is_some() {
            drop(locked);
            forget_data_now(self.runtime, id)?;
        } else {
            let mut state = self.store.state(id).step("load machine state")?;
            state.forget_browser_data = true;
            self.store.set_state(id, &state).step("save machine state")?;
        }
        Ok(profile)
    }
}

/// Deletes the browser's data in the running machine `id`; none there is fine.
pub(crate) fn forget_data_now(runtime: &impl MachineRuntime, id: &ProfileId) -> Result<(), AppError> {
    let FileAnswer::Home { path: home } = runtime
        .files(id, FileAsk::Home)
        .step("find the machine's home")??
    else {
        return Err(FileRefusal::Failed.into());
    };
    let path = browser_data_in(&home).map_err(|_| AppError::File(FileRefusal::Failed))?;
    match runtime
        .files(id, FileAsk::Delete { path })
        .step("delete the browser's data")?
    {
        Ok(_) | Err(FileRefusal::NotFound) => Ok(()),
        Err(refused) => Err(refused.into()),
    }
}

#[cfg(test)]
#[path = "browser_install_tests.rs"]
mod tests;
