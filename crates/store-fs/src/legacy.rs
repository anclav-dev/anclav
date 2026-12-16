//! Profiles from earlier versions: their secrets in `profile.json` (older), or in a
//! Keychain item named by the profile's id alone (later). Each gets a vault id and
//! its secrets move under it, once; the file is written again without them. Run
//! only by commands that need secrets; a profile that cannot be moved (a locked
//! Keychain, an unreadable file) is left as it is and reported, never fatal.

use std::fs;

use anclav_app::SecretVault;
use anclav_domain::{Exit, ExitSecrets, ProfileId, ProfileSecrets, PublicExit, VaultId};
use serde_json::Value;

use crate::json;
use crate::layout::Layout;
use crate::vault_choice::Vault;

const PROFILE_FILE: &str = "profile.json";
/// Fields of an exit that only an older `profile.json` holds.
const SECRET_FIELDS: [&str; 4] = ["password", "private_key", "preshared_key", "passphrase"];

/// What moving the secrets did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SecretsMoved {
    /// Profiles whose secrets were found in their `profile.json` (so in backups too).
    pub from_files: usize,
    /// Profiles that got a vault id.
    pub profiles: usize,
    /// One line per profile left as it was.
    pub warnings: Vec<String>,
}

enum Found {
    InFile(PublicExit, ExitSecrets),
    Unscoped(ExitSecrets),
}

fn find(id: &ProfileId, profile: &Value, vault: &Vault) -> Result<Option<Found>, String> {
    let exit = profile.get("exit");
    if exit.is_some_and(|e| SECRET_FIELDS.iter().any(|f| e.get(f).is_some())) {
        let exit: Exit = serde_json::from_value(exit.cloned().unwrap_or(Value::Null))
            .map_err(|_| format!("profile {id}: its stored exit is unreadable; left as it is"))?;
        let (public, secrets) = exit.split();
        return Ok(Some(Found::InFile(public, secrets)));
    }
    if profile.get("vault_id").is_some() {
        return Ok(None);
    }
    vault
        .unscoped(id.as_str())
        .map(|s| Some(Found::Unscoped(s.exit)))
        .map_err(|e| format!("profile {id}: {e}; its secrets stay where they are for now"))
}

fn move_one(
    id: &ProfileId,
    path: &std::path::Path,
    vault: &Vault,
    done: &mut SecretsMoved,
) -> Result<(), String> {
    let Ok(Some(mut profile)) = json::read::<Value>(path) else {
        return Ok(());
    };
    let Some(found) = find(id, &profile, vault)? else {
        return Ok(());
    };
    let key = profile
        .get("vault_id")
        .and_then(|v| serde_json::from_value::<VaultId>(v.clone()).ok())
        .unwrap_or_else(|| VaultId::generate(&mut rand::rng()));
    let secrets = match &found {
        Found::InFile(_, s) | Found::Unscoped(s) => s,
    };
    if !secrets.is_empty() {
        let secrets = ProfileSecrets {
            exit: secrets.clone(),
            ..ProfileSecrets::default()
        };
        vault
            .set(&key, &secrets)
            .map_err(|e| format!("profile {id}: {e}; its secrets stay where they are for now"))?;
    }
    if let Found::InFile(public, _) = &found {
        profile["exit"] = serde_json::to_value(public).map_err(|e| e.to_string())?;
        done.from_files += 1;
    }
    profile["vault_id"] = Value::String(key.to_string());
    json::write(path, &profile).map_err(|e| format!("profile {id}: {e}"))?;
    if matches!(found, Found::Unscoped(_)) {
        // Only now that the profile names the new item.
        vault
            .forget_unscoped(id.as_str())
            .map_err(|e| format!("profile {id}: {e}"))?;
    }
    done.profiles += 1;
    Ok(())
}

/// The one-time warning after secrets were found on disk: in `from_files` profile
/// files and `specs` run files of an earlier version (both now cleaned).
pub fn secrets_were_on_disk(from_files: usize, specs: usize) -> Option<String> {
    (from_files + specs > 0).then(|| {
        format!(
            "WARNING: an earlier version kept proxy passwords or WireGuard keys in files              ({from_files} profile file(s), {specs} machine spec file(s)); they are now in the              Keychain and the files are cleaned, but older backups may still hold them:              consider changing those passwords and keys"
        )
    })
}

/// Moves what earlier versions kept to `vault`, profile by profile.
pub fn prepare_secrets(layout: &Layout, vault: &Vault) -> SecretsMoved {
    let mut done = SecretsMoved::default();
    let Ok(entries) = fs::read_dir(layout.profiles()) else {
        return done;
    };
    for entry in entries.flatten() {
        let Ok(id) = ProfileId::try_from(entry.file_name().to_string_lossy().into_owned()) else {
            continue;
        };
        if let Err(w) = move_one(&id, &entry.path().join(PROFILE_FILE), vault, &mut done) {
            done.warnings.push(w);
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_app::ProfileStore;

    const PRIVATE: &str = "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=";

    #[test]
    fn secrets_in_an_old_profile_move_to_the_vault_under_a_new_id() {
        let dir = tempfile::tempdir().unwrap();
        let layout = Layout::new(dir.path());
        let vault = Vault::for_tests(&layout, crate::ProgramDirs::only(Vec::new()));
        let id = ProfileId::try_from("old").unwrap();
        let profile = crate::profiles::tests::profile("old");
        crate::FsProfiles::new(layout.clone()).save(&profile).unwrap();
        let path = layout.profile(&id).join(PROFILE_FILE);
        let mut old: Value = json::read(&path).unwrap().unwrap();
        let conf = format!(
            "[Interface]\nPrivateKey = {PRIVATE}\nAddress = 10.66.0.2/32\n[Peer]\nPublicKey = {PRIVATE}\n\
             Endpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0\n"
        );
        let whole = Exit::WireGuard(Box::new(anclav_domain::WireGuard::from_conf(&conf).unwrap()));
        old["exit"] = serde_json::to_value(&whole).unwrap();
        json::write(&path, &old).unwrap();
        // A broken profile next to it is reported, not fatal.
        fs::create_dir_all(dir.path().join("profiles/broken")).unwrap();
        let mut bad = old.clone();
        bad["exit"]["private_key"] = Value::String("not a key".into());
        json::write(&dir.path().join("profiles/broken").join(PROFILE_FILE), &bad).unwrap();

        let done = prepare_secrets(&layout, &vault);
        assert_eq!((done.from_files, done.profiles), (1, 1));
        assert_eq!(done.warnings.len(), 1, "{:?}", done.warnings);
        assert!(!done.warnings[0].contains("not a key"), "{:?}", done.warnings);
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("private_key") && text.contains("peer_public_key"),
            "{text}"
        );
        let stored = crate::FsProfiles::new(layout.clone()).load(&id).unwrap().unwrap();
        let key = stored.vault_id.clone().unwrap();
        assert_eq!(stored.exit.join(vault.get(&key).unwrap().exit).unwrap(), whole);
        assert_eq!(prepare_secrets(&layout, &vault).profiles, 0, "once");
    }
}
