//! Several accounts of one harness in a profile (ADR 0037). Each account is the
//! tool's own folder, chosen through the variable the tool reads to move it
//! (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`, …): the first is the tool's own place in
//! the home, each other one a folder of its own in the machine. A pointer file
//! there names the one in use, and the command's launcher reads it at every
//! launch, so new sessions take the chosen account and running ones keep the
//! one they started with. Nothing is ever moved under a running tool.
//!
//! The host keeps only the person's names for the accounts and which one is in
//! use; the machine sees numbers, never those names.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{Harness, SignInFolder};
use crate::files::is_hidden;

/// The most accounts one harness has in a profile.
pub const ACCOUNTS_MAX: usize = 3;
/// The highest account number: two digits, as the launcher matches them.
pub const SLOT_ID_MAX: u8 = 99;
/// Where the accounts' folders are, under the home: one folder per harness,
/// one per account in it, and the pointer.
pub const ACCOUNTS_DIR: &str = ".local/state/agent-accounts";
/// The file in a harness's accounts folder naming the account in use.
pub const ACCOUNT_POINTER: &str = "active";
/// The longest name of an account, in characters.
pub const SLOT_NAME_MAX: usize = 40;

/// An account's number in the machine; 1 is the tool's own place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct SlotId(u8);

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AccountSetError {
    #[error("an account number is 1 to {SLOT_ID_MAX}")]
    SlotId,
    #[error("an account's name is one line of 1 to {SLOT_NAME_MAX} visible characters")]
    Name,
    #[error("a harness has at most {ACCOUNTS_MAX} accounts in a profile")]
    Full,
    #[error("another account of this harness has that name")]
    NameTaken,
    #[error("this harness has no such account in the profile")]
    NoSuchSlot,
    #[error("the accounts of a harness do not fit together")]
    Invalid,
}

impl SlotId {
    /// The tool's own place in the home.
    pub const FIRST: Self = Self(1);

    pub const fn get(self) -> u8 {
        self.0
    }

    pub const fn is_first(self) -> bool {
        self.0 == 1
    }

    /// The number a pointer file holds, when it is one.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim();
        if digits.is_empty() || digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // Only the plain form: `02` is no account, as the launcher's match says.
        let n = digits.parse::<u8>().ok()?;
        (n.to_string() == digits)
            .then(|| Self::try_from(n).ok())
            .flatten()
    }
}

impl TryFrom<u8> for SlotId {
    type Error = AccountSetError;
    fn try_from(n: u8) -> Result<Self, AccountSetError> {
        if (1..=SLOT_ID_MAX).contains(&n) {
            Ok(Self(n))
        } else {
            Err(AccountSetError::SlotId)
        }
    }
}

impl From<SlotId> for u8 {
    fn from(s: SlotId) -> Self {
        s.0
    }
}

impl std::fmt::Display for SlotId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The person's name for an account ("Work"): kept on this computer only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SlotName(String);

impl SlotName {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn same(&self, other: &Self) -> bool {
        self.0.to_lowercase() == other.0.to_lowercase()
    }
}

impl TryFrom<String> for SlotName {
    type Error = AccountSetError;
    fn try_from(s: String) -> Result<Self, AccountSetError> {
        let s = s.trim().to_owned();
        let ok =
            (1..=SLOT_NAME_MAX).contains(&s.chars().count()) && !s.chars().any(|c| is_hidden(c) || c == '\t');
        if ok {
            Ok(Self(s))
        } else {
            Err(AccountSetError::Name)
        }
    }
}

impl From<SlotName> for String {
    fn from(n: SlotName) -> Self {
        n.0
    }
}

/// One account of a harness: its number in the machine and the person's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSlot {
    pub id: SlotId,
    pub name: SlotName,
}

/// A harness's accounts in a profile and the one in use: at least one, at most
/// [`ACCOUNTS_MAX`], numbers and names each once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawSet")]
pub struct AccountSet {
    slots: Vec<AccountSlot>,
    active: SlotId,
}

#[derive(Deserialize)]
struct RawSet {
    slots: Vec<AccountSlot>,
    active: SlotId,
}

impl TryFrom<RawSet> for AccountSet {
    type Error = AccountSetError;
    fn try_from(raw: RawSet) -> Result<Self, AccountSetError> {
        let set = Self {
            slots: raw.slots,
            active: raw.active,
        };
        let unique = set.slots.iter().enumerate().all(|(i, a)| {
            set.slots[..i]
                .iter()
                .all(|b| b.id != a.id && !b.name.same(&a.name))
        });
        let fits = (1..=ACCOUNTS_MAX).contains(&set.slots.len()) && unique && set.has(set.active);
        if fits {
            Ok(set)
        } else {
            Err(AccountSetError::Invalid)
        }
    }
}

impl AccountSet {
    /// The set made when a second account is added: the account of the tool's
    /// own place is kept as `first`; `second` is the one in use from now on.
    pub fn begin(first: SlotName, second: SlotName) -> Result<(Self, SlotId), AccountSetError> {
        let mut set = Self {
            slots: vec![AccountSlot {
                id: SlotId::FIRST,
                name: first,
            }],
            active: SlotId::FIRST,
        };
        let added = set.add(second)?;
        Ok((set, added))
    }

    pub fn slots(&self) -> &[AccountSlot] {
        &self.slots
    }

    pub const fn active(&self) -> SlotId {
        self.active
    }

    pub fn has(&self, id: SlotId) -> bool {
        self.slots.iter().any(|s| s.id == id)
    }

    /// Adds an account under the lowest free number and puts it in use.
    pub fn add(&mut self, name: SlotName) -> Result<SlotId, AccountSetError> {
        if self.slots.len() >= ACCOUNTS_MAX {
            return Err(AccountSetError::Full);
        }
        if self.slots.iter().any(|s| s.name.same(&name)) {
            return Err(AccountSetError::NameTaken);
        }
        let id = (1..=SLOT_ID_MAX)
            .filter_map(|n| SlotId::try_from(n).ok())
            .find(|id| !self.has(*id))
            .ok_or(AccountSetError::Full)?;
        self.slots.push(AccountSlot { id, name });
        self.active = id;
        Ok(id)
    }

    pub fn switch(&mut self, to: SlotId) -> Result<(), AccountSetError> {
        if !self.has(to) {
            return Err(AccountSetError::NoSuchSlot);
        }
        self.active = to;
        Ok(())
    }

    pub fn rename(&mut self, id: SlotId, name: SlotName) -> Result<(), AccountSetError> {
        if self.slots.iter().any(|s| s.id != id && s.name.same(&name)) {
            return Err(AccountSetError::NameTaken);
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or(AccountSetError::NoSuchSlot)?;
        slot.name = name;
        Ok(())
    }

    /// The set without the account in use: the first one left is in use then;
    /// none when it was the last.
    pub fn without_active(mut self) -> Option<Self> {
        self.slots.retain(|s| s.id != self.active);
        let next = self.slots.first()?.id;
        self.active = next;
        Some(self)
    }

    /// What the machine is told of it: numbers only.
    pub fn settled(&self, harness: Harness) -> SettledSet {
        SettledSet {
            harness,
            slots: self.slots.iter().map(|s| s.id).collect(),
            active: self.active,
            remove: Vec::new(),
        }
    }
}

/// A harness's accounts as the machine keeps them: their numbers and the one
/// in use, never the person's names. No numbers: the tool's own place only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettledSet {
    pub harness: Harness,
    pub slots: Vec<SlotId>,
    pub active: SlotId,
    /// Accounts whose folders go now (leaving them): named, never inferred.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<SlotId>,
}

/// What a run boot makes of the machine's accounts before its sessions start
/// (ADR 0037): the sets to settle (a harness without one: its own place), and
/// whether folders not in them go (only for a copy that took none of the
/// other accounts).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootAccounts {
    pub sets: Vec<SettledSet>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forget: bool,
}

impl BootAccounts {
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty() && !self.forget
    }
}

impl SettledSet {
    /// `harness` with the tool's own place only.
    pub const fn none(harness: Harness) -> Self {
        Self {
            harness,
            slots: Vec::new(),
            active: SlotId::FIRST,
            remove: Vec::new(),
        }
    }

    /// The same, removing the folder of account `slot` too.
    #[must_use]
    pub fn removing(mut self, slot: SlotId) -> Self {
        if !slot.is_first() {
            self.remove.push(slot);
        }
        self
    }
}

impl Harness {
    /// Whether this harness may have several accounts in a profile (ADR 0037).
    pub fn accounts_apart(self) -> bool {
        self.sign_in().accounts_apart
    }

    /// The folder its own variable moves, when it uses an environment variable
    /// to separate accounts; `None` for flag-based harnesses (Antigravity) or
    /// harnesses without accounts apart.
    pub fn account_home(self) -> Option<SignInFolder> {
        let sign_in = self.sign_in();
        sign_in.folder.filter(|_| sign_in.accounts_apart)
    }

    /// Environment variables that, if set by the person (in the profile's
    /// variables or the machine's shell startup files), override this harness's
    /// account folder and prevent switching to another account.
    pub const fn account_own_vars(self) -> &'static [&'static str] {
        match self {
            Self::ClaudeCode => &["CLAUDE_CONFIG_DIR"],
            Self::Codex => &["CODEX_HOME"],
            Self::Copilot => &["COPILOT_HOME"],
            Self::Kimi => &["KIMI_CODE_HOME"],
            Self::Cursor => &["XDG_CONFIG_HOME", "CURSOR_CONFIG_DIR"],
            Self::OpenCode => &["XDG_DATA_HOME", "OPENCODE_DB"],
            Self::Antigravity => &[],
        }
    }

    /// The folder of account `slot` under the home; none for the first, which
    /// is the tool's own place, or for a harness without accounts apart.
    pub fn account_dir(self, slot: SlotId) -> Option<String> {
        self.accounts_apart()
            .then(|| !slot.is_first())
            .filter(|ok| *ok)
            .map(|_| format!("{}/{slot}", self.accounts_dir()))
    }

    /// The harness's folder of accounts under the home.
    pub fn accounts_dir(self) -> String {
        format!("{ACCOUNTS_DIR}/{}", self.id())
    }
}

#[cfg(test)]
#[path = "account_sets_tests.rs"]
mod tests;
