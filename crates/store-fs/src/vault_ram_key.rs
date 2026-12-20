//! Host-supplied RAM-only master key support for `Vault` (used by the WSL2
//! `anclav-daemon` when the Windows shell delivers an unsealed DPAPI key).

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use crate::layout::Layout;
use crate::manager_program::ProgramDirs;
use crate::opened_store::OverrideKey;
use crate::scope::Scope;
use crate::vault_choice::Vault;
use crate::vault_crypto::{MASTER_KEY_LEN, RamMasterKey};
use crate::wsl_key_client::{WslSocketMasterKey, vault_key_socket_path, wsl_engine_detected};

impl Vault {
    /// Opens a production vault from `layout`, automatically wiring the fail-closed
    /// WSL2 DPAPI socket master-key provider when running inside `anclav-engine`.
    pub(crate) fn from_env_vault(layout: &Layout, scope: Scope, dirs: ProgramDirs) -> Self {
        let vault = Self::with(layout, scope, true, None, dirs);
        if wsl_engine_detected() {
            vault.install_wsl_socket_master_key(vault_key_socket_path(layout.home()));
        }
        vault
    }

    /// Installs a fail-closed WSL2 socket master-key provider pointing at `socket_path`.
    pub fn install_wsl_socket_master_key(&self, socket_path: PathBuf) {
        *self
            .opener
            .keys
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(OverrideKey {
            provider: Arc::new(WslSocketMasterKey::new(socket_path)),
            is_ram_key: false,
        });
        self.invalidate_active_store();
    }

    #[cfg(test)]
    pub(crate) fn with_wsl_socket_for_tests(
        layout: &Layout,
        dirs: ProgramDirs,
        socket_path: PathBuf,
    ) -> Self {
        let vault = Self::with(layout, Scope::own("0000000000000000"), false, None, dirs);
        vault.install_wsl_socket_master_key(socket_path);
        vault
    }

    /// Installs an in-memory 32-byte master key (never persisted to disk) and
    /// forces the active local store to reopen against it on next access.
    pub fn set_ram_master_key(&self, key: [u8; MASTER_KEY_LEN]) {
        *self
            .opener
            .keys
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(OverrideKey {
            provider: Arc::new(RamMasterKey::new(key)),
            is_ram_key: true,
        });
        self.invalidate_active_store();
    }

    /// Returns `true` when an explicit DPAPI override provider (`RamMasterKey` or
    /// `WslSocketMasterKey`) is installed.
    #[must_use]
    pub fn has_ram_master_key(&self) -> bool {
        self.opener
            .keys
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Returns `true` ONLY when a mutable in-memory [`RamMasterKey`] is installed
    /// (returns `false` for read-only `WslSocketMasterKey` or OS keyring/keyfile).
    #[must_use]
    pub fn is_ram_master_key(&self) -> bool {
        self.opener
            .keys
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|ov| ov.is_ram_key)
    }

    /// Wipes any installed RAM-only master key provider (zeroizing keys on drop)
    /// and invalidates the active store and caches. Inside the WSL2 `anclav-engine`,
    /// restores the fail-closed socket provider so it never falls back to a keyfile.
    pub fn clear_ram_master_key(&self) {
        let replacement = wsl_engine_detected().then(|| OverrideKey {
            provider: Arc::new(WslSocketMasterKey::new(vault_key_socket_path(
                &self.opener.home,
            ))),
            is_ram_key: false,
        });
        *self
            .opener
            .keys
            .write()
            .unwrap_or_else(PoisonError::into_inner) = replacement;
        self.invalidate_active_store();
    }
}

#[cfg(test)]
mod tests {
    use anclav_app::SecretVault;
    use anclav_domain::{ProfileSecrets, VaultId};
    use rand::SeedableRng;
    use zeroize::Zeroizing;

    use crate::staged_transfers_crypto::{StagedTransferKey, StagedTransferKeyProvider};
    use crate::store_settings::MasterKeyBackend;
    use crate::vault_crypto::{MasterKeyProvider, RamMasterKey};
    use crate::{Layout, ProgramDirs, Vault};

    #[test]
    fn ram_master_key_encrypts_and_decrypts_vault_without_keyfile() {
        let dir = tempfile::tempdir().expect("tempdir");
        let layout = Layout::new(dir.path());
        let key = [0x42u8; 32];

        let vault = Vault::with_ram_key_for_tests(&layout, ProgramDirs::only(Vec::new()), key);
        assert!(vault.has_ram_master_key());
        assert!(vault.is_ram_master_key());
        assert_eq!(vault.local_backend_label(), "Windows DPAPI (vault.enc)");
        let err = vault
            .set_master_key_backend(MasterKeyBackend::Keyfile)
            .expect_err("DPAPI backend switch must be refused");
        assert!(err.to_string().contains("Windows DPAPI"));

        let mut rng = rand::rngs::StdRng::seed_from_u64(77);
        let vid = VaultId::generate(&mut rng);
        let mut secrets = ProfileSecrets::default();
        secrets.exit.proxy_password = Some("s3cr3t-win-dpapi".into());
        vault.set(&vid, &secrets).expect("save secret");

        // Staged transfer key derives from the RAM master key without creating a disk keyfile.
        let staged = vault.staged_transfer_key().expect("staged key");
        let expected = StagedTransferKey::derive_from_master(&key, &vault.scope()).expect("derive");
        assert_eq!(staged.as_bytes(), expected.as_bytes());
        assert!(!dir.path().join("vault").exists());

        // Reopen a fresh Vault handle with the exact same RAM key and verify roundtrip.
        let vault2 = Vault::with_ram_key_for_tests(&layout, ProgramDirs::only(Vec::new()), key);
        let loaded = vault2.get(&vid).expect("load secret");
        assert_eq!(loaded.exit.proxy_password.as_deref(), Some("s3cr3t-win-dpapi"));

        // A wrong RAM key must fail authenticated decryption.
        let wrong = Vault::with_ram_key_for_tests(&layout, ProgramDirs::only(Vec::new()), [0x99; 32]);
        assert!(wrong.get(&vid).is_err(), "wrong RAM key must fail decrypt");

        // Clearing the RAM key removes the provider and invalidates caches.
        vault.clear_ram_master_key();
        assert!(!vault.has_ram_master_key());
        assert!(!vault.is_ram_master_key());

        // WSL socket override reports DPAPI backend (`has_ram_master_key`) but NOT mutable `is_ram_master_key`.
        vault.install_wsl_socket_master_key(dir.path().join("run").join("vault-key.sock"));
        assert!(vault.has_ram_master_key());
        assert!(!vault.is_ram_master_key());
    }

    #[test]
    fn ram_master_key_tracks_per_account_keys_and_default_fallback() {
        let provider = RamMasterKey::new([0x11; 32]);
        assert_eq!(
            provider.load("scope-a.master").expect("load default").as_deref(),
            Some(&[0x11; 32])
        );

        let key_a = Zeroizing::new([0x22; 32]);
        provider.store("scope-a.master", &key_a).expect("store a");
        assert_eq!(
            provider.load("scope-a.master").expect("load a").as_deref(),
            Some(&[0x22; 32])
        );
        // Default key updated to latest stored key.
        assert_eq!(
            provider.load("scope-b.master").expect("load fallback").as_deref(),
            Some(&[0x22; 32])
        );

        let key_b = Zeroizing::new([0x33; 32]);
        provider.store("scope-b.master", &key_b).expect("store b");
        assert_eq!(
            provider.load("scope-a.master").expect("a intact").as_deref(),
            Some(&[0x22; 32])
        );
        assert_eq!(
            provider.load("scope-b.master").expect("b intact").as_deref(),
            Some(&[0x33; 32])
        );

        // Deleting a named account removes only that account, keeping default_key intact.
        provider.delete("scope-a.master").expect("delete a");
        assert_eq!(
            provider.load("scope-a.master").expect("fallback after delete").as_deref(),
            Some(&[0x33; 32])
        );

        // Deleting empty account wipes default_key.
        provider.delete("").expect("delete default");
        assert!(provider.load("scope-a.master").expect("none after default wipe").is_none());
        assert_eq!(
            provider.load("scope-b.master").expect("b still in map").as_deref(),
            Some(&[0x33; 32])
        );
    }
}
