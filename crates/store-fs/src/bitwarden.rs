//! Bitwarden through its command line, `bw` (ADR 0021): one Secure Note per
//! profile, in a folder (Anclav's own by default, made on first use) or an
//! organisation's collection. The person signs in once in a terminal (`bw login`);
//! Anclav unlocks with the master password once per run: the password goes to
//! `bw` on its stdin (`--passwordfile /dev/stdin`) and is not kept; the session key
//! it answers with stays in this process's memory and reaches each `bw` as its
//! `BW_SESSION`, the only other way `bw` takes it being an argument. Items go to
//! `bw` base64-encoded on its stdin, never as an argument.

use std::sync::{Arc, Mutex, PoisonError};

use anclav_app::{
    ProxyVault, SecretStore, SecretVault, ServerVault, StoreError, StoreKind, StoreState, StoreStatus,
};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use serde::de::DeserializeOwned;

type PortResult<T> = Result<T, anclav_app::AdapterError>;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::manager_items::{from_fields, key_of, scope_prefix, title, to_fields};
use crate::manager_program::{Program, ProgramDirs, Ran};
use crate::proxies::PROXY_SERVICE;
use crate::servers::SERVER_SERVICE;
use crate::vault::KEYCHAIN_SERVICE;

const PROGRAM: &str = "bw";
const SESSION_ENV: &str = "BW_SESSION";
/// A Secure Note, and its only kind.
const SECURE_NOTE: u8 = 2;
/// A hidden custom field.
const HIDDEN: u8 = 1;

/// The session key of this run, shared by every Bitwarden store opened in it.
#[derive(Default, Clone)]
pub struct BwSession(Arc<Mutex<Option<Zeroizing<String>>>>);

impl std::fmt::Debug for BwSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BwSession(<redacted>)")
    }
}

impl BwSession {
    fn get(&self) -> Option<Zeroizing<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
    fn set(&self, key: Option<Zeroizing<String>>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = key;
    }
    /// Wipes the cached Bitwarden session token from process memory.
    pub(crate) fn clear(&self) {
        self.set(None);
    }
}

/// Where the items are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BwPlace {
    /// A folder of the person's own vault, by name.
    Folder(String),
    /// An organisation's collection, by id.
    Collection(String),
}

/// [`BwPlace`] by id.
enum Found {
    Folder(String),
    Collection { id: String, org: String },
}

#[derive(Debug, Clone)]
pub struct Bitwarden {
    bw: Program,
    scope: String,
    place: BwPlace,
    session: BwSession,
}

impl Bitwarden {
    pub fn new(scope: String, place: BwPlace, session: BwSession, dirs: ProgramDirs) -> Self {
        Self {
            bw: Program::new(StoreKind::Bitwarden, PROGRAM, dirs),
            scope,
            place,
            session,
        }
    }

    /// Wipes the cached Bitwarden session token from process memory.
    pub(crate) fn clear_cache(&self) {
        self.session.clear();
    }

    fn run(&self, args: &[&str], input: Option<&[u8]>) -> Result<Ran, StoreError> {
        let mut all = vec!["--nointeraction"];
        all.extend_from_slice(args);
        let session = self.session.get();
        match &session {
            Some(key) => self.bw.run(&all, input, &[(SESSION_ENV, key.as_str())], &[]),
            None => self.bw.run(&all, input, &[], &[SESSION_ENV]),
        }
    }

    fn json(&self, args: &[&str], input: Option<&[u8]>) -> Result<Value, StoreError> {
        let ran = self.run(args, input)?;
        if !ran.ok {
            return Err(self.error(&ran));
        }
        serde_json::from_slice(&ran.out)
            .map_err(|_| self.bw.failed("its program answered in an unknown form"))
    }

    fn error(&self, ran: &Ran) -> StoreError {
        let err = ran.err.as_str();
        let kind = StoreKind::Bitwarden;
        if err.contains("not logged in") {
            StoreError::SignedOut(kind)
        } else if err.contains("invalid master password") {
            StoreError::WrongPassword(kind)
        } else if ["locked", "session", "master password"]
            .iter()
            .any(|w| err.contains(w))
        {
            StoreError::Locked(kind)
        } else {
            self.bw.exited(ran)
        }
    }

    /// `bw` takes an object as base64 of its JSON.
    fn encoded(value: &Value) -> Result<Zeroizing<Vec<u8>>, serde_json::Error> {
        let text = Zeroizing::new(serde_json::to_vec(value)?);
        Ok(Zeroizing::new(STANDARD.encode(&*text).into_bytes()))
    }

    /// A run that must succeed; what it prints is not needed.
    fn done(&self, args: &[&str], input: Option<&[u8]>) -> Result<(), StoreError> {
        let ran = self.run(args, input)?;
        if ran.ok { Ok(()) } else { Err(self.error(&ran)) }
    }

    /// Where the items are, by id: the folder (made when `make`; none before it
    /// is), or the collection and its organisation.
    fn found_place(&self, make: bool) -> Result<Option<Found>, StoreError> {
        match &self.place {
            BwPlace::Folder(name) => {
                let folders = self.json(&["list", "folders", "--search", name], None)?;
                let found = folders
                    .as_array()
                    .and_then(|f| f.iter().find(|f| f["name"].as_str() == Some(name)))
                    .and_then(|f| f["id"].as_str().map(str::to_owned));
                if found.is_some() || !make {
                    return Ok(found.map(Found::Folder));
                }
                let request = Self::encoded(&json!({ "name": name }))
                    .map_err(|_| self.bw.failed("a folder could not be written"))?;
                let created = self.json(&["create", "folder"], Some(&request))?;
                Ok(created["id"].as_str().map(|id| Found::Folder(id.to_owned())))
            }
            BwPlace::Collection(id) => {
                let c = self.json(&["get", "collection", id], None)?;
                let org = c["organizationId"]
                    .as_str()
                    .ok_or_else(|| self.bw.failed("the collection belongs to no organisation"))?;
                Ok(Some(Found::Collection {
                    id: id.clone(),
                    org: org.to_owned(),
                }))
            }
        }
    }

    /// This scope's items of a kind (`service`) where they are kept, values included.
    fn items(&self, service: &str) -> Result<Vec<Value>, StoreError> {
        let prefix = scope_prefix(service, &self.scope);
        let filter = match self.found_place(false)? {
            Some(Found::Folder(id)) => ("--folderid", id),
            Some(Found::Collection { id, .. }) => ("--collectionid", id),
            None => return Ok(Vec::new()),
        };
        let items = self.json(&["list", "items", "--search", &prefix, filter.0, &filter.1], None)?;
        Ok(items
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| i["name"].as_str().is_some_and(|n| n.starts_with(&prefix)))
            .collect())
    }

    /// The item of a kind (`service`) with this id.
    fn item(&self, service: &str, id: &str) -> Result<Option<Value>, StoreError> {
        let name = title(service, &self.scope, id);
        Ok(self
            .items(service)?
            .into_iter()
            .find(|i| i["name"].as_str() == Some(&name)))
    }

    /// An item's secrets; the default when there is none.
    fn read<T: DeserializeOwned + Default>(&self, service: &str, id: &str) -> PortResult<T> {
        let Some(item) = self.item(service, id)? else {
            return Ok(T::default());
        };
        let fields = item["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
        Ok(from_fields(
            fields
                .iter()
                .filter_map(|f| Some((f["name"].as_str()?, f["value"].as_str()?))),
        )
        .ok_or_else(|| self.bw.failed("an item of anclav is not one it wrote"))?)
    }

    /// Keeps `secrets` as an item; `empty` ones remove it.
    /// What was written is read back: an item `bw` did not change as asked is a
    /// failure.
    fn write<T: Serialize + DeserializeOwned + Default + PartialEq>(
        &self,
        service: &str,
        id: &str,
        secrets: &T,
        empty: bool,
    ) -> PortResult<()> {
        let found = self.item(service, id)?;
        if empty {
            if let Some(id) = found.as_ref().and_then(|i| i["id"].as_str()) {
                self.done(&["delete", "item", id, "--permanent"], None)?;
            }
            return Ok(());
        }
        let fields: Vec<Value> = to_fields(secrets)?
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value.as_str(), "type": HIDDEN}))
            .collect();
        if let Some(mut item) = found {
            let id = item["id"].as_str().map(str::to_owned).unwrap_or_default();
            item["fields"] = Value::Array(fields);
            self.done(&["edit", "item", &id], Some(&Self::encoded(&item)?))?;
        } else {
            let (folder, collections, org) = match self.found_place(true)? {
                Some(Found::Folder(id)) => (Some(id), Vec::new(), None),
                Some(Found::Collection { id, org }) => (None, vec![id], Some(org)),
                None => return Err(Box::new(self.bw.failed("the folder could not be made"))),
            };
            let item = json!({
                "type": SECURE_NOTE,
                "name": title(service, &self.scope, id),
                "notes": null,
                "secureNote": {"type": 0},
                "folderId": folder,
                "organizationId": org,
                "collectionIds": collections,
                "fields": fields,
            });
            self.done(&["create", "item"], Some(&Self::encoded(&item)?))?;
        }
        if self.read::<T>(service, id)? == *secrets {
            Ok(())
        } else {
            Err(Box::new(self.bw.failed("it did not keep the item as written")))
        }
    }
}

impl SecretVault for Bitwarden {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        self.read(KEYCHAIN_SERVICE, key.as_str())
    }

    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        self.write(KEYCHAIN_SERVICE, key.as_str(), secrets, secrets.is_empty())
    }

    fn keys(&self) -> PortResult<Vec<VaultId>> {
        Ok(self
            .items(KEYCHAIN_SERVICE)?
            .iter()
            .filter_map(|i| key_of(&self.scope, i["name"].as_str()?))
            .collect())
    }
}

impl ServerVault for Bitwarden {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        self.read(SERVER_SERVICE, id.as_str())
    }

    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        self.write(SERVER_SERVICE, id.as_str(), secrets, secrets.is_empty())
    }
}

impl ProxyVault for Bitwarden {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        self.read(PROXY_SERVICE, id.as_str())
    }

    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        self.write(PROXY_SERVICE, id.as_str(), secrets, secrets.is_empty())
    }
}

impl SecretStore for Bitwarden {
    fn kind(&self) -> StoreKind {
        StoreKind::Bitwarden
    }

    fn status(&self) -> StoreStatus {
        let status = |version, state| StoreStatus {
            kind: StoreKind::Bitwarden,
            version,
            state,
        };
        let Ok(version) = self.bw.version() else {
            return status(None, StoreState::NoProgram);
        };
        let state = match self.json(&["status"], None) {
            Ok(s) => match s["status"].as_str() {
                Some("unlocked") => StoreState::Ready,
                Some("locked") => StoreState::Locked,
                _ => StoreState::SignedOut,
            },
            Err(StoreError::SignedOut(_)) => StoreState::SignedOut,
            Err(_) => StoreState::Locked,
        };
        status(Some(version), state)
    }

    /// The folder's or collection's id: one place however it is named.
    fn place(&self) -> PortResult<String> {
        Ok(match self.found_place(false)? {
            Some(Found::Folder(id)) => format!("bitwarden:folder:{id}"),
            Some(Found::Collection { id, .. }) => format!("bitwarden:collection:{id}"),
            None => match &self.place {
                BwPlace::Folder(name) | BwPlace::Collection(name) => format!("bitwarden:none:{name}"),
            },
        })
    }

    /// `bw unlock --raw` with the master password on its stdin; then `bw sync`, so
    /// what other devices changed is read.
    fn unlock(&self, password: Option<&str>) -> PortResult<()> {
        let Some(password) = password else {
            return Err(Box::new(StoreError::Locked(StoreKind::Bitwarden)));
        };
        let input = Zeroizing::new(format!("{password}\n").into_bytes());
        self.session.set(None);
        let ran = self.run(&["unlock", "--raw", "--passwordfile", "/dev/stdin"], Some(&input))?;
        if !ran.ok {
            return Err(Box::new(match self.error(&ran) {
                StoreError::Locked(kind) => StoreError::WrongPassword(kind),
                e => e,
            }));
        }
        let key = Zeroizing::new(ran.text().trim().to_owned());
        if key.is_empty() {
            return Err(Box::new(self.bw.failed("it unlocked but gave no session")));
        }
        self.session.set(Some(key));
        let synced = self.run(&["sync"], None)?;
        if synced.ok {
            Ok(())
        } else {
            Err(Box::new(self.error(&synced)))
        }
    }
}
