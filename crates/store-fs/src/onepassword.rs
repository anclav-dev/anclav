//! 1Password through its command line, `op` (ADR 0021): one Secure Note per
//! profile in one vault (Anclav's own by default, made on first use). Sign-in is
//! the 1Password app's (Settings → Developer → Integrate with 1Password CLI): the
//! app asks the person (Touch ID), so Anclav never sees the account's password.
//! Items go to `op` as JSON on its stdin; arguments carry only titles and ids.

use anclav_app::{
    ProxyVault, SecretStore, SecretVault, ServerVault, StoreError, StoreKind, StoreState, StoreStatus,
};
use anclav_domain::{ProfileSecrets, ProxyId, ProxySecrets, ServerId, ServerSecrets, VaultId};
use serde::Serialize;
use serde::de::DeserializeOwned;

type PortResult<T> = Result<T, anclav_app::AdapterError>;
use serde_json::{Value, json};

use crate::manager_items::{from_fields, key_of, scope_prefix, title, to_fields};
use crate::manager_program::{Program, ProgramDirs, Ran};
use crate::proxies::PROXY_SERVICE;
use crate::servers::SERVER_SERVICE;
use crate::vault::KEYCHAIN_SERVICE;

const PROGRAM: &str = "op";
/// A token in the environment would make `op` act as a service account, not as
/// the person through the app.
const NOT_PASSED: [&str; 2] = ["OP_SERVICE_ACCOUNT_TOKEN", "OP_CONNECT_TOKEN"];
const CATEGORY: &str = "Secure Note";

#[derive(Debug, Clone)]
pub struct OnePassword {
    op: Program,
    scope: String,
    vault: String,
    /// The account the items are in, by id, once known: another account signed
    /// in to the app later is never written to instead.
    account: Option<String>,
}

impl OnePassword {
    pub fn new(scope: String, vault: String, account: Option<String>, dirs: ProgramDirs) -> Self {
        Self {
            op: Program::new(StoreKind::OnePassword, PROGRAM, dirs),
            scope,
            vault,
            account,
        }
    }

    fn run(&self, args: &[&str], input: Option<&[u8]>) -> Result<Ran, StoreError> {
        let mut all: Vec<&str> = Vec::with_capacity(args.len() + 2);
        if let Some(account) = &self.account {
            all.extend(["--account", account.as_str()]);
        }
        all.extend_from_slice(args);
        self.op.run(&all, input, &[], &NOT_PASSED)
    }

    /// The id of the account signed in now (`op whoami`), to pin it.
    pub fn account_now(&self) -> Result<String, StoreError> {
        let me = self.json(&["whoami", "--format", "json"], None)?;
        me["account_uuid"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| self.op.failed("it named no account"))
    }

    /// A run that must succeed, its JSON answer.
    fn json(&self, args: &[&str], input: Option<&[u8]>) -> Result<Value, StoreError> {
        let ran = self.run(args, input)?;
        if !ran.ok {
            return Err(self.error(&ran));
        }
        serde_json::from_slice(&ran.out)
            .map_err(|_| self.op.failed("its program answered in an unknown form"))
    }

    /// A run that must succeed; what it prints is not needed.
    fn done(&self, args: &[&str], input: Option<&[u8]>) -> Result<(), StoreError> {
        let ran = self.run(args, input)?;
        if ran.ok { Ok(()) } else { Err(self.error(&ran)) }
    }

    fn error(&self, ran: &Ran) -> StoreError {
        let err = ran.err.as_str();
        let kind = StoreKind::OnePassword;
        if [
            "no account",
            "app integration",
            "connect to 1password app",
            "add an account",
        ]
        .iter()
        .any(|w| err.contains(w))
        {
            StoreError::SignedOut(kind)
        } else if [
            "not currently signed in",
            "not signed in",
            "authoriz",
            "locked",
            "dismissed",
            "session expired",
        ]
        .iter()
        .any(|w| err.contains(w))
        {
            StoreError::Locked(kind)
        } else {
            self.op.exited(ran)
        }
    }

    /// The item, or the vault it would be in, is not there: nothing is kept.
    /// Any other failure is one.
    fn missing(ran: &Ran) -> bool {
        !ran.ok && (ran.err.contains("isn't an item") || ran.err.contains("isn't a vault"))
    }

    /// The item's id, when there is one.
    fn find(&self, name: &str) -> Result<Option<String>, StoreError> {
        let ran = self.run(
            &["item", "get", name, "--vault", &self.vault, "--format", "json"],
            None,
        )?;
        if Self::missing(&ran) {
            return Ok(None);
        }
        if !ran.ok {
            return Err(self.error(&ran));
        }
        let item: Value = serde_json::from_slice(&ran.out)
            .map_err(|_| self.op.failed("its program answered in an unknown form"))?;
        Ok(item["id"].as_str().map(str::to_owned))
    }

    fn ensure_vault(&self) -> Result<(), StoreError> {
        let ran = self.run(&["vault", "get", &self.vault, "--format", "json"], None)?;
        if ran.ok {
            return Ok(());
        }
        if !Self::missing(&ran) {
            return Err(self.error(&ran));
        }
        self.done(&["vault", "create", &self.vault], None)
    }

    /// The item named `name`, as secrets; the default when there is none.
    fn read<T: DeserializeOwned + Default>(&self, name: &str) -> PortResult<T> {
        let ran = self.run(
            &[
                "item",
                "get",
                name,
                "--vault",
                &self.vault,
                "--reveal",
                "--format",
                "json",
            ],
            None,
        )?;
        if Self::missing(&ran) {
            return Ok(T::default());
        }
        if !ran.ok {
            return Err(Box::new(self.error(&ran)));
        }
        let item: Value = serde_json::from_slice(&ran.out)
            .map_err(|_| self.op.failed("its program answered in an unknown form"))?;
        let fields = item["fields"].as_array().map(Vec::as_slice).unwrap_or_default();
        Ok(from_fields(
            fields
                .iter()
                .filter_map(|f| Some((f["label"].as_str()?, f["value"].as_str()?))),
        )
        .ok_or_else(|| self.op.failed("an item of anclav is not one it wrote"))?)
    }

    /// Keeps `secrets` as the item named `name`; `empty` ones remove it. What was
    /// written is read back: an item `op` did not change as asked is a failure.
    fn write<T: Serialize + DeserializeOwned + Default + PartialEq>(
        &self,
        name: &str,
        secrets: &T,
        empty: bool,
    ) -> PortResult<()> {
        let found = self.find(name)?;
        if empty {
            if let Some(id) = found {
                let ran = self.run(&["item", "delete", &id, "--vault", &self.vault], None)?;
                if !ran.ok && !Self::missing(&ran) {
                    return Err(Box::new(self.error(&ran)));
                }
            }
            return Ok(());
        }
        let fields: Vec<Value> = to_fields(secrets)?
            .iter()
            .map(|(label, value)| json!({"id": label, "label": label, "type": "CONCEALED", "value": value.as_str()}))
            .collect();
        let item = zeroize::Zeroizing::new(serde_json::to_vec(&json!({
            "title": name,
            "category": "SECURE_NOTE",
            "fields": fields,
        }))?);
        if let Some(id) = found {
            self.done(&["item", "edit", &id, "--vault", &self.vault], Some(&item))?;
        } else {
            self.ensure_vault()?;
            self.done(&["item", "create", "--vault", &self.vault, "-"], Some(&item))?;
        }
        if self.read::<T>(name)? == *secrets {
            Ok(())
        } else {
            Err(Box::new(self.op.failed("it did not keep the item as written")))
        }
    }
}

impl SecretVault for OnePassword {
    fn get(&self, key: &VaultId) -> PortResult<ProfileSecrets> {
        self.read(&title(KEYCHAIN_SERVICE, &self.scope, key.as_str()))
    }

    fn set(&self, key: &VaultId, secrets: &ProfileSecrets) -> PortResult<()> {
        self.write(
            &title(KEYCHAIN_SERVICE, &self.scope, key.as_str()),
            secrets,
            secrets.is_empty(),
        )
    }

    fn keys(&self) -> PortResult<Vec<VaultId>> {
        let ran = self.run(
            &[
                "item",
                "list",
                "--vault",
                &self.vault,
                "--categories",
                CATEGORY,
                "--format",
                "json",
            ],
            None,
        )?;
        if Self::missing(&ran) {
            return Ok(Vec::new());
        }
        if !ran.ok {
            return Err(Box::new(self.error(&ran)));
        }
        let items: Value = serde_json::from_slice(&ran.out)
            .map_err(|_| self.op.failed("its program answered in an unknown form"))?;
        let prefix = scope_prefix(KEYCHAIN_SERVICE, &self.scope);
        Ok(items
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|i| i["title"].as_str())
            .filter(|t| t.starts_with(&prefix))
            .filter_map(|t| key_of(&self.scope, t))
            .collect())
    }
}

impl ServerVault for OnePassword {
    fn get(&self, id: &ServerId) -> PortResult<ServerSecrets> {
        self.read(&title(SERVER_SERVICE, &self.scope, id.as_str()))
    }

    fn set(&self, id: &ServerId, secrets: &ServerSecrets) -> PortResult<()> {
        self.write(
            &title(SERVER_SERVICE, &self.scope, id.as_str()),
            secrets,
            secrets.is_empty(),
        )
    }
}

impl ProxyVault for OnePassword {
    fn get(&self, id: &ProxyId) -> PortResult<ProxySecrets> {
        self.read(&title(PROXY_SERVICE, &self.scope, id.as_str()))
    }

    fn set(&self, id: &ProxyId, secrets: &ProxySecrets) -> PortResult<()> {
        self.write(
            &title(PROXY_SERVICE, &self.scope, id.as_str()),
            secrets,
            secrets.is_empty(),
        )
    }
}

impl SecretStore for OnePassword {
    fn kind(&self) -> StoreKind {
        StoreKind::OnePassword
    }

    fn status(&self) -> StoreStatus {
        let status = |version, state| StoreStatus {
            kind: StoreKind::OnePassword,
            version,
            state,
        };
        let Ok(version) = self.op.version() else {
            return status(None, StoreState::NoProgram);
        };
        let accounts = self.json(&["account", "list", "--format", "json"], None);
        if accounts
            .as_ref()
            .map_or(true, |a| a.as_array().is_none_or(Vec::is_empty))
        {
            return status(Some(version), StoreState::SignedOut);
        }
        let state = match self.run(&["whoami", "--format", "json"], None) {
            Ok(ran) if ran.ok => StoreState::Ready,
            Ok(ran) if matches!(self.error(&ran), StoreError::SignedOut(_)) => StoreState::SignedOut,
            _ => StoreState::Locked,
        };
        status(Some(version), state)
    }

    /// The vault's id: one vault however it is named.
    fn place(&self) -> PortResult<String> {
        let ran = self.run(&["vault", "get", &self.vault, "--format", "json"], None)?;
        if Self::missing(&ran) {
            return Ok(format!("1password:none:{}", self.vault));
        }
        if !ran.ok {
            return Err(Box::new(self.error(&ran)));
        }
        let vault: Value = serde_json::from_slice(&ran.out)
            .map_err(|_| self.op.failed("its program answered in an unknown form"))?;
        let id = vault["id"]
            .as_str()
            .ok_or_else(|| self.op.failed("the vault has no id"))?;
        Ok(format!("1password:{id}"))
    }

    /// `op signin`: the 1Password app asks the person; no password passes here.
    fn unlock(&self, _: Option<&str>) -> PortResult<()> {
        let ran = self.run(&["signin"], None)?;
        if ran.ok {
            Ok(())
        } else {
            Err(Box::new(self.error(&ran)))
        }
    }
}
