//! What a command's failure looks like to the page: a kind it can react to (offer
//! an import, say the machine must stop first), a code for what happened with its
//! values, and the field it is about. The page words it in the person's language
//! (`web/src/shared/core-errors.ts`); no sentence of the core is shown as it is.
//! Mirrors `CoreErrorData` in `web/src/shared/core-error-types.ts`. How the core's own
//! errors become codes is in `error_codes.rs`.

#[path = "error_code.rs"]
mod code;

use std::collections::BTreeMap;

use anclav_app::AdapterError;
use serde::Serialize;

pub use code::Code;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    NotFound,
    /// A profile with this name exists.
    Exists,
    /// A value the person typed is not valid; the code says which and why.
    Invalid,
    /// The machine runs; stop it first.
    Running,
    /// The machine is stopped; start it first.
    NotRunning,
    DiskShrink,
    /// No image, or one machines cannot start from: the page offers an import.
    NoImage,
    /// The machine runs on an older version of Anclav: the page offers a restart.
    Outdated,
    /// Nothing can leave the machine (no exit, or one that does not connect):
    /// the page offers the profile's Network view.
    Offline,
    /// The secret store is locked (or its master password was not right): the
    /// page offers «Unlock» (ADR 0021).
    Locked,
    Failed,
}

/// The field a refused value was typed into, so the page can mark it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Name,
    Hostname,
    User,
    Midr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandError {
    pub kind: ErrorKind,
    pub code: Code,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<&'static str, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
}

impl CommandError {
    pub fn new(code: Code) -> Self {
        Self {
            kind: code.kind(),
            code,
            params: BTreeMap::new(),
            field: None,
        }
    }

    /// One more value for the page's words.
    #[must_use]
    pub fn with(mut self, name: &'static str, value: impl ToString) -> Self {
        self.params.insert(name, value.to_string());
        self
    }

    /// Technical detail for «Copy details» and `app.log` (never shown as UI copy).
    #[must_use]
    pub fn detail(self, detail: impl ToString) -> Self {
        self.with("detail", detail)
    }

    /// About what was typed into `field`.
    #[must_use]
    pub fn on(mut self, field: Field) -> Self {
        self.field = Some(field);
        self
    }

    /// A failure the person cannot act on, with the core's own words.
    pub fn failed(detail: impl ToString) -> Self {
        Self::new(Code::Failed).with("detail", detail)
    }

    /// The page asked for something that does not exist (a bug of the app).
    pub fn internal(detail: impl ToString) -> Self {
        Self::new(Code::Internal).with("detail", detail)
    }
}

/// For the log: the code and its values.
impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.code)?;
        for (name, value) in &self.params {
            write!(f, " {name}={value}")?;
        }
        Ok(())
    }
}

impl From<AdapterError> for CommandError {
    fn from(e: AdapterError) -> Self {
        crate::error_codes::store_code(&*e).unwrap_or_else(|| Self::failed(e))
    }
}

impl From<std::io::Error> for CommandError {
    fn from(e: std::io::Error) -> Self {
        Self::failed(e)
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_gets_a_code_its_values_and_the_field() {
        let e = CommandError::new(Code::DiskShrink)
            .with("have", 64)
            .with("want", 32);
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["kind"], "diskShrink");
        assert_eq!(json["code"], "diskShrink");
        assert_eq!(json["params"]["have"], "64");
        assert!(json.get("field").is_none());
        let typed = serde_json::to_value(CommandError::new(Code::Hostname).on(Field::Hostname)).unwrap();
        assert_eq!(
            (typed["kind"].as_str(), typed["field"].as_str()),
            (Some("invalid"), Some("hostname"))
        );
        assert!(typed.get("params").is_none());
        assert_eq!(e.to_string(), "DiskShrink have=64 want=32");
    }
}
