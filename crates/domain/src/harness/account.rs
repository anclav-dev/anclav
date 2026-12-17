//! Who is signed in to a harness's own account (ADR 0010): what the machine
//! reads of the tool's own files, in the machine, and passes out. Only the
//! account's name and plan leave it, as checked text; a token never does.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{Harness, SettledSet, SlotId};
use crate::files::is_hidden;

/// The longest text the machine may tell of an account, in characters.
pub const ACCOUNT_TEXT_MAX: usize = 120;

/// An account's email, name or plan as the machine told it: one line of
/// visible characters, trimmed, at most [`ACCOUNT_TEXT_MAX`]. The machine is
/// untrusted, so anything else is refused while decoding.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct AccountText(String);

#[derive(Debug, Error)]
#[error("not an account's plain text")]
pub struct AccountTextError;

impl AccountText {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `text` trimmed, when it is fit to show; else nothing.
    pub fn fit(text: &str) -> Option<Self> {
        Self::try_from(text.trim().to_owned()).ok()
    }
}

impl TryFrom<String> for AccountText {
    type Error = AccountTextError;
    fn try_from(s: String) -> Result<Self, AccountTextError> {
        let count = s.chars().count();
        let ok = (1..=ACCOUNT_TEXT_MAX).contains(&count)
            && s.trim() == s
            && !s.chars().any(|c| is_hidden(c) || c == '\t');
        if ok { Ok(Self(s)) } else { Err(AccountTextError) }
    }
}

impl From<AccountText> for String {
    fn from(t: AccountText) -> Self {
        t.0
    }
}

impl fmt::Debug for AccountText {
    // An email is the person's: never in a log by accident.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccountText(…)")
    }
}

/// A harness the machine found signed in, with what its files say of whom:
/// an email or a name, and a plan, each when the tool keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub harness: Harness,
    pub who: Option<AccountText>,
    pub plan: Option<AccountText>,
}

/// What the host asks the machine about the harnesses' accounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AccountAsk {
    /// Which of `harnesses` are signed in, and to whom.
    Read { harnesses: Vec<Harness> },
    /// Signs `harness` out of the account in use: its sign-in is forgotten in
    /// the machine; refused while a session runs it.
    SignOut {
        harness: Harness,
        /// The account whose sign-in goes (ADR 0037); none: the one the
        /// launcher uses now.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<SlotId>,
    },
    /// Makes the accounts of the harnesses in `sets` the machine's (ADR 0037):
    /// their folders made and the pointer set (a set with no accounts: the
    /// tool's own place). Harnesses not in `sets` are left as they are.
    Settle {
        sets: Vec<SettledSet>,
        /// Whether folders of accounts not in `sets` go (a sign-out of an
        /// account, or a copy's first start); without it nothing is removed.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        forget: bool,
    },
    /// Wipes what earlier removals left to wipe; asked by the machine itself.
    Sweep,
}

/// The machine's answer to an [`AccountAsk`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum AccountAnswer {
    /// The ones signed in, and any whose sign-in files could not be checked;
    /// the others are confirmed signed out.
    Accounts {
        accounts: Vec<Account>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unreadable: Vec<Harness>,
    },
    SignedOut,
    Settled,
    /// Refused: the person set `harness`'s folder variable in the machine,
    /// so another account would not be used.
    OwnFolder {
        harness: Harness,
    },
    /// Refused: a session runs `harness`, which could write its sign-in back.
    InUse {
        harness: Harness,
    },
}

/// The first letter of a plan the tool keeps as a word (`max`, `plus`,
/// `chatgpt_team`) in upper case and `_` as spaces, as its vendor writes it.
pub fn plan_title(word: &str) -> Option<AccountText> {
    let spaced = word.trim().replace('_', " ");
    let mut chars = spaced.chars();
    let first = chars.next()?;
    AccountText::fit(&format!("{}{}", first.to_uppercase(), chars.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_visible_line_passes_as_account_text() {
        assert!(AccountText::fit("  chris@example.com ").is_some());
        for bad in [
            "",
            "a\nb",
            "a\u{202e}b",
            "a\tb",
            "x\u{200b}",
            &"a".repeat(ACCOUNT_TEXT_MAX + 1),
        ] {
            assert!(AccountText::fit(bad).is_none(), "{bad:?}");
        }
        let json = "{\"harness\":\"codex\",\"who\":\"evil\u{202e}\",\"plan\":null}";
        assert!(
            serde_json::from_str::<Account>(json).is_err(),
            "refused while decoding"
        );
        let who = AccountText::fit("chris@example.com").unwrap();
        assert!(!format!("{who:?}").contains("chris"), "not in a log");
    }

    #[test]
    fn plans_read_as_their_vendor_writes_them() {
        assert_eq!(plan_title("max").unwrap().as_str(), "Max");
        assert_eq!(plan_title("chatgpt_team").unwrap().as_str(), "Chatgpt team");
        assert!(plan_title(" ").is_none());
    }
}
