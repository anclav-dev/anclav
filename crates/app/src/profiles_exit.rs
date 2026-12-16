//! Exit, exit-pin, and saved-proxy binding methods on [`super::ProfileService`].

use anclav_domain::{
    EntryOverride, Exit, ExitPin, Profile, ProfileId, ProxyId, PublicExit, validate_entry_for_exit,
};

use super::{ProfileService, changed};
use crate::error::{AppError, StepExt};
use crate::ports::{HostInfo, ProfileStore, ProxyStore, ProxyVault, SecretVault};
use crate::stored::{kept, load, resolve_exit, update, vault_key, whole_exit};

impl<S: ProfileStore, H: HostInfo, V: SecretVault> ProfileService<'_, S, H, V> {
    /// Replaces the exit; a running machine keeps its old one until it restarts. The
    /// device is untouched, so nothing is provisioned again. The secrets go to the
    /// vault first, so a stored profile never names secrets that are not kept.
    pub fn set_exit(&self, id: &ProfileId, exit: &Exit) -> Result<Profile, AppError> {
        let (public, secrets) = exit.split();
        changed(update(self.store, id, |profile| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "custom network exits",
                });
            }
            if let EntryOverride::Custom(route) = &profile.entry {
                validate_entry_for_exit(route, &public).map_err(|source| AppError::Entry {
                    id: Some(id.clone()),
                    source,
                })?;
            }
            if profile.vault_id.is_some() || !secrets.is_empty() {
                // A profile from before vault ids gets one; it is saved after the secrets.
                let key = vault_key(profile);
                // The providers' keys share the item.
                let mut kept = self.vault.get(&key).step("read the profile's secrets")?;
                kept.exit = secrets;
                self.vault.set(&key, &kept).step("keep the exit's secrets")?;
            }
            if profile.exit != public {
                reset_exit_pin_for_new_exit(&mut profile.exit_pin, &public);
            }
            profile.exit = public;
            Ok(())
        }))
    }

    /// Replaces the profile's fail-closed exit IP / country pin after validating
    /// and normalizing it.
    pub fn set_exit_pin(&self, id: &ProfileId, pin: ExitPin) -> Result<Profile, AppError> {
        let pin = pin.normalized()?;
        changed(update(self.store, id, |profile| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "exit pinning",
                });
            }
            profile.exit_pin = pin;
            Ok(())
        }))
    }

    /// Binds a saved proxy from the shared library to this profile; clears any
    /// inline exit secret previously stored under the profile's vault key.
    /// Holds `proxies.lock()` before the profile lock (`proxy_lock -> profile_lock`)
    /// so a concurrent delete never leaves a dangling reference.
    pub fn set_saved_exit(
        &self,
        id: &ProfileId,
        proxy_id: &ProxyId,
        proxies: &impl ProxyStore,
    ) -> Result<Profile, AppError> {
        if load(self.store, id)?.is_direct_host() {
            return Err(AppError::DirectHostUnsupported {
                feature: "saved proxy exits",
            });
        }
        let _proxy_lock = proxies.lock().step("lock saved proxies")?;
        if proxies.load(proxy_id).step("load saved proxy")?.is_none() {
            return Err(AppError::ProxyNotFound(proxy_id.clone()));
        }
        changed(update(self.store, id, |profile| {
            if profile.is_direct_host() {
                return Err(AppError::DirectHostUnsupported {
                    feature: "saved proxy exits",
                });
            }
            if let Some(key) = &profile.vault_id {
                let mut kept = self.vault.get(key).step("read the profile's secrets")?;
                if !kept.exit.is_empty() {
                    kept.exit = anclav_domain::ExitSecrets::default();
                    self.vault
                        .set(key, &kept)
                        .step("clear the inline exit's secrets")?;
                }
            }
            let next = PublicExit::Saved { id: proxy_id.clone() };
            if profile.exit != next {
                reset_exit_pin_for_new_exit(&mut profile.exit_pin, &next);
            }
            profile.exit = next;
            Ok(())
        }))
    }

    /// The profile's exit with its secrets, for a machine to use.
    pub fn exit(&self, profile: &Profile) -> Result<Exit, AppError> {
        whole_exit(profile, kept(self.vault, profile)?.exit)
    }

    /// The profile's exit resolved through the shared proxy library when needed.
    pub fn exit_with(&self, profile: &Profile, proxies: &impl ProxyStore) -> Result<Exit, AppError>
    where
        V: ProxyVault,
    {
        resolve_exit(profile, self.vault, proxies)
    }
}

/// Resets stale pinned expectations when the profile's exit changes: disables
/// the pin when switching to `Exit::None`, or preserves the pin mode (`Ip` /
/// `Country`) while clearing `expected` so the new exit re-pins cleanly.
fn reset_exit_pin_for_new_exit(pin: &mut ExitPin, new_exit: &PublicExit) {
    if matches!(new_exit, PublicExit::None) {
        *pin = ExitPin::Off;
    } else if let ExitPin::Ip { expected } | ExitPin::Country { expected } = pin {
        *expected = None;
    }
}

#[cfg(test)]
mod tests {
    use anclav_domain::{EntryError, EntryOverride, EntryRoute, Exit, PublicExit, TorConfig};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::fakes::{FakeHost, FakeStore, FakeVault};

    #[test]
    fn set_exit_rejects_tor_when_custom_entry_hop_is_configured() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let mut p = svc.create("TorEntry", &mut StdRng::seed_from_u64(42)).unwrap();
        p.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
        store.save(&p).unwrap();

        let err = svc.set_exit(&p.id, &Exit::Tor(TorConfig::default())).unwrap_err();
        assert!(
            matches!(
                err,
                AppError::Entry {
                    source: EntryError::IncompatibleWithTorExit,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(svc.get(&p.id).unwrap().exit, PublicExit::None);
        assert!(vault.keys().unwrap().is_empty());
    }

    #[test]
    fn direct_host_rejects_persona_user_change_exit_saved_exit_and_exit_pin() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let mut rng = StdRng::seed_from_u64(43);
        let p = svc
            .create_in_folder_with_options(
                "DirectGuard",
                svc.draw(&mut rng),
                svc.new_resources(),
                anclav_domain::Location::Server(
                    anclav_domain::ServerId::try_from("0123456789abcdef").unwrap(),
                ),
                None,
                crate::profiles::NewProfileOptions {
                    runtime_mode: anclav_domain::ServerMode::DirectHost,
                    ..crate::profiles::NewProfileOptions::default()
                },
            )
            .unwrap();
        assert!(p.is_direct_host());

        assert!(matches!(
            svc.set_persona_enabled(&p.id, true),
            Err(AppError::DirectHostUnsupported { .. })
        ));
        assert!(!svc.set_persona_enabled(&p.id, false).unwrap().persona_enabled);

        let mut changed_user = p.device.clone();
        changed_user.user = anclav_domain::UserName::try_from("otheruser").unwrap();
        assert!(matches!(
            svc.update_device(&p.id, changed_user, &host),
            Err(AppError::DirectHostUnsupported { .. })
        ));

        let mut same_user = p.device.clone();
        same_user.hostname = anclav_domain::Hostname::try_from("vps-renamed").unwrap();
        assert_eq!(
            svc.update_device(&p.id, same_user, &host)
                .unwrap()
                .profile
                .device
                .hostname
                .as_str(),
            "vps-renamed"
        );

        assert!(matches!(
            svc.set_exit(&p.id, &Exit::None),
            Err(AppError::DirectHostUnsupported { .. })
        ));
        assert!(matches!(
            svc.set_exit_pin(&p.id, ExitPin::Country { expected: None }),
            Err(AppError::DirectHostUnsupported { .. })
        ));
        let pid = ProxyId::generate(&mut rng);
        assert!(matches!(
            svc.set_saved_exit(&p.id, &pid, &crate::NoProxies),
            Err(AppError::DirectHostUnsupported { .. })
        ));
        let ssh_exit = sample_ssh_exit();
        assert!(matches!(
            svc.set_exit(&p.id, &ssh_exit),
            Err(AppError::DirectHostUnsupported { .. })
        ));
    }

    fn sample_ssh_exit() -> Exit {
        let host_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let private_key = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
            b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
            QyNTUxOQAAACBfakeSecretKeyMaterialDoNotLeak0123456789ABCDEF=\n\
            -----END OPENSSH PRIVATE KEY-----\n";
        let ssh = anclav_domain::SshExit::new(
            "jump.example.com",
            2222,
            "deploy",
            host_key,
            anclav_domain::ProxyNames::Proxy,
            private_key.into(),
            Some("pass-123".into()),
        )
        .unwrap();
        Exit::Ssh(Box::new(ssh))
    }

    #[test]
    fn set_exit_ssh_stores_secrets_in_vault_and_rejects_custom_entry() {
        let (store, host, vault) = (FakeStore::default(), FakeHost, FakeVault::default());
        let svc = ProfileService::new(&store, &host, &vault);
        let p = svc.create("SshExit", &mut StdRng::seed_from_u64(44)).unwrap();
        let ssh_exit = sample_ssh_exit();

        let saved = svc.set_exit(&p.id, &ssh_exit).unwrap();
        assert!(matches!(saved.exit, PublicExit::Ssh(ref s) if s.has_passphrase));
        assert_eq!(svc.exit(&saved).unwrap(), ssh_exit);

        let mut with_entry = svc
            .create("SshWithEntry", &mut StdRng::seed_from_u64(45))
            .unwrap();
        with_entry.entry = EntryOverride::Custom(EntryRoute::Tor { port: 9050 });
        store.save(&with_entry).unwrap();
        let err = svc.set_exit(&with_entry.id, &ssh_exit).unwrap_err();
        assert!(
            matches!(
                err,
                AppError::Entry {
                    source: EntryError::IncompatibleWithSshExit,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(svc.get(&with_entry.id).unwrap().exit, PublicExit::None);
    }
}
