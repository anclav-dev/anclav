//! Where the profiles' and servers' secrets are kept (ADR 0021): the system's
//! Keychain or a password manager, through the [`SecretStore`] port; how one
//! stands, and its typed failures. Moving them between stores: `secret_move`.

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

use crate::ports::{PortResult, ProxyVault, SecretVault, ServerVault};

/// The stores a person can choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StoreKind {
    /// The system's own secret store, always there: the default.
    #[default]
    Keychain,
    OnePassword,
    Bitwarden,
}

impl StoreKind {
    pub const ALL: [Self; 3] = [Self::Keychain, Self::OnePassword, Self::Bitwarden];

    /// The name in settings, the command line and the page.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::OnePassword => "1password",
            Self::Bitwarden => "bitwarden",
        }
    }

    /// Its name for people, in English.
    pub fn title(self) -> &'static str {
        match self {
            Self::Keychain => "the Keychain",
            Self::OnePassword => "1Password",
            Self::Bitwarden => "Bitwarden",
        }
    }
}

impl fmt::Display for StoreKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StoreKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| format!("{s:?} is not a secret store (keychain, 1password or bitwarden)"))
    }
}

/// How a store stands, as far as can be learnt without asking the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreState {
    /// It reads and writes.
    Ready,
    /// Its command-line program is not found: the person installs it.
    NoProgram,
    /// No account is signed in on it (its app's or terminal's sign-in, once).
    SignedOut,
    /// Signed in and locked: it opens with «Unlock».
    Locked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreStatus {
    pub kind: StoreKind,
    /// The command-line program's version; none for the Keychain or when it is missing.
    pub version: Option<String>,
    pub state: StoreState,
}

/// A store's failure, in Anclav's words: never the program's output, which may
/// quote an item. Adapters return it (boxed); use cases make it [`AppError::Store`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StoreError {
    #[error("{} is locked: unlock it, then try again", .0.title())]
    Locked(StoreKind),
    #[error("{} is not signed in: sign in to it once, then try again", .0.title())]
    SignedOut(StoreKind),
    #[error("the command-line program of {} is not installed", .0.title())]
    NoProgram(StoreKind),
    #[error("the master password of {} is not right", .0.title())]
    WrongPassword(StoreKind),
    #[error("{} did not answer in time: confirm in its app, then try again", .0.title())]
    Late(StoreKind),
    /// `1`: what failed, in our English.
    #[error("{}: {}", .0.title(), .1)]
    Failed(StoreKind, String),
}

/// A place the profiles', servers' and proxies' secrets are kept, chosen by the person.
pub trait SecretStore: SecretVault + ServerVault + ProxyVault {
    fn kind(&self) -> StoreKind;
    /// How it stands now; asks nothing of the person.
    fn status(&self) -> StoreStatus;
    /// Opens it for this run of the app. Bitwarden needs the master password,
    /// used for this call only and never kept; the others ask in their own app.
    fn unlock(&self, password: Option<&str>) -> PortResult<()>;
    /// What names the place itself, whatever name the person gave it (a vault's
    /// or folder's id): two stores with the same place are one.
    fn place(&self) -> PortResult<String>;
    /// Removes store-level state left behind after all secrets have moved out
    /// and been verified in the target store (for example, an empty local vault
    /// file and its master key). Best-effort; default is a no-op.
    fn finish_move_out(&self) -> PortResult<()> {
        Ok(())
    }
}
