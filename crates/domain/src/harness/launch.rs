//! Variables a harness's launcher sets for its command (ADR 0016): plain text, or
//! another variable of the session, so that a key is named there and never written.

use serde::{Deserialize, Serialize};

use super::plan::{PlanError, VarName};

const TEXT_MAX: usize = 512;

/// A variable a launcher sets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchVar {
    pub name: VarName,
    pub value: LaunchValue,
}

/// Plain text, or another variable's value as the session has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum LaunchValue {
    Text(LaunchText),
    From(VarName),
}

impl LaunchValue {
    /// Text made of values checked as plain where they were made (a URL, a model).
    pub(crate) fn text(s: &str) -> Self {
        debug_assert!(LaunchText::try_from(s.to_owned()).is_ok(), "{s}");
        Self::Text(LaunchText(s.to_owned()))
    }

    /// As the right side of a shell assignment.
    pub(crate) fn shell(&self) -> String {
        match self {
            Self::Text(t) => format!("'{}'", t.0),
            Self::From(v) => format!("\"${}\"", v.as_str()),
        }
    }
}

/// Printable ASCII safe inside single quotes (no `'`, `\`, `$`, `` ` ``, or control chars).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LaunchText(String);

impl TryFrom<String> for LaunchText {
    type Error = PlanError;
    fn try_from(s: String) -> Result<Self, PlanError> {
        let ok = (1..=TEXT_MAX).contains(&s.len())
            && s.bytes()
                .all(|b| (0x20..=0x7e).contains(&b) && !matches!(b, b'\'' | b'\\' | b'$' | b'`' | b'"'));
        if ok { Ok(Self(s)) } else { Err(PlanError::Text(s)) }
    }
}

impl From<LaunchText> for String {
    fn from(t: LaunchText) -> Self {
        t.0
    }
}
