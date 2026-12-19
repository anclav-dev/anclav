//! Pure domain types for computer tools (ADR 0038): custom host-local tools,
//! live permission asks, tool run records, and the persisted `permissions.json`
//! state shared across the desktop app, CLI, and VMM.
//!
//! Host-local paths live exclusively in [`PermissionsState`] (persisted under
//! `ANCLAV_HOME`) and never enter portable `.anclav` profile bundles.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::permission::{AllowedBy, Grant, Permission, Permissions, tool_capability};

/// Maximum number of custom host-local tools stored for one subject.
pub const CUSTOM_TOOLS_MAX: usize = 64;
/// Maximum byte length of a custom tool's display name.
pub const CUSTOM_TOOL_NAME_MAX: usize = 64;
/// Maximum byte length of a custom tool's id (`custom/<name>`).
pub const CUSTOM_TOOL_ID_MAX: usize = "custom/".len() + CUSTOM_TOOL_NAME_MAX;
/// Maximum byte length of a custom tool's host path.
pub const CUSTOM_TOOL_PATH_MAX: usize = 4096;

/// Kind of a user-added computer tool («Add your own»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CustomToolKind {
    Program,
    Library,
    Sdk,
}

/// Validation failure for a [`CustomTool`] entry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CustomToolError {
    #[error("custom tool id must match custom/<name>")]
    InvalidId,
    #[error(
        "custom tool name must be 1..={CUSTOM_TOOL_NAME_MAX} ASCII characters starting with a letter, \
         digit, or underscore (remaining: letters, digits, '.', '_', '+', '-')"
    )]
    InvalidName,
    #[error("custom tool path must be a clean absolute path without control characters or '..' segments")]
    InvalidPath,
    #[error("too many custom tools (at most {CUSTOM_TOOLS_MAX} per profile)")]
    TooMany,
}

/// Stable tool id for a user-added tool (`custom/<name>`).
pub fn custom_tool_id(name: &str) -> String {
    format!("custom/{name}")
}

/// A host-local program, library folder, or SDK folder added by the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTool {
    pub id: String,
    pub kind: CustomToolKind,
    pub name: String,
    pub path: String,
}

impl CustomTool {
    /// Constructs and validates a custom tool with id `custom/<name>`.
    pub fn new(kind: CustomToolKind, name: &str, path: &str) -> Result<Self, CustomToolError> {
        let name = name.trim();
        let path = path.trim();
        let tool = Self {
            id: custom_tool_id(name),
            kind,
            name: name.to_owned(),
            path: path.to_owned(),
        };
        tool.validate()?;
        Ok(tool)
    }

    /// Validates that `name` is a clean plain tool name (`[A-Za-z0-9_][A-Za-z0-9._+-]*`,
    /// at most [`CUSTOM_TOOL_NAME_MAX`] bytes), `path` is a trimmed absolute host path
    /// without control characters or `..` segments, and `id` equals `custom/<name>`.
    pub fn validate(&self) -> Result<(), CustomToolError> {
        if !is_valid_tool_name(&self.name) {
            return Err(CustomToolError::InvalidName);
        }
        if self.path.is_empty()
            || self.path != self.path.trim()
            || self.path.len() > CUSTOM_TOOL_PATH_MAX
            || !self.path.starts_with('/')
            || self.path.chars().any(char::is_control)
            || self.path.split('/').any(|seg| seg == "..")
        {
            return Err(CustomToolError::InvalidPath);
        }
        if self.id != custom_tool_id(&self.name) {
            return Err(CustomToolError::InvalidId);
        }
        Ok(())
    }
}

fn is_valid_tool_name(name: &str) -> bool {
    if name != name.trim() || name.len() > CUSTOM_TOOL_NAME_MAX {
        return false;
    }
    let Some((&first, rest)) = name.as_bytes().split_first() else {
        return false;
    };
    let first_ok = first.is_ascii_alphanumeric() || first == b'_';
    let rest_ok = rest
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'));
    first_ok && rest_ok
}

/// Kind of live permission question waiting on the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolAskKind {
    Run,
    Enable,
}

/// Outcome of one computer-tool run (mirrors `ToolRunResult` in the UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolRunResult {
    Succeeded,
    Failed,
    Denied,
    Stopped,
    TimedOut,
}

impl ToolRunResult {
    /// Plain wire word for this outcome (`camelCase`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Denied => "denied",
            Self::Stopped => "stopped",
            Self::TimedOut => "timedOut",
        }
    }

    /// Parses the wire word back into [`Self`].
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "denied" => Some(Self::Denied),
            "stopped" => Some(Self::Stopped),
            "timedOut" => Some(Self::TimedOut),
            _ => None,
        }
    }
}

/// A live question the machine is waiting on: run a program, or enable a tool
/// that is not yet enabled for its profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolAsk {
    pub id: String,
    pub profile_id: String,
    pub kind: ToolAskKind,
    pub tool_id: String,
    pub tool_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_scripts: Option<Vec<String>>,
    /// SHA-256 digest of the project's build scripts scanned when this ask was raised,
    /// so approving on «Allow always» refuses drifted scripts (TOCTOU guard).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandboxed: Option<bool>,
    /// Longest grant this ask may offer besides «once» (`None` serializes as `null`).
    #[serde(default)]
    pub longest: Option<Grant>,
    /// Unix epoch seconds when the ask was raised.
    pub asked_at: u64,
    /// Seconds the machine still waits before treating the ask as denied.
    pub waits_for: u64,
}

/// One line of a profile's computer-tool runs journal (backed by ADR 0026 events).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolRun {
    pub id: String,
    pub tool_name: String,
    pub project: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Unix epoch seconds.
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub result: ToolRunResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_by: Option<AllowedBy>,
}

/// Full persisted shape of `<ANCLAV_HOME>/permissions.json` (ADR 0038):
/// per-subject capability grants plus host-local custom tool paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionsState {
    #[serde(flatten)]
    pub permissions: Permissions,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_tools: BTreeMap<String, Vec<CustomTool>>,
}

impl PermissionsState {
    /// Effective permission of `capability` for `subject` (off, ask when unset).
    pub fn get(&self, subject: &str, capability: &str) -> Permission {
        self.permissions.get(subject, capability)
    }

    /// Updates `capability` for `subject`, dropping default off-and-ask entries.
    pub fn set(&mut self, subject: &str, capability: &str, permission: Permission) {
        self.permissions.set(subject, capability, permission);
    }

    /// Capabilities currently enabled for `subject`.
    pub fn enabled(&self, subject: &str) -> BTreeSet<String> {
        self.permissions.enabled(subject)
    }

    /// Host-local custom tools registered for `subject`.
    pub fn custom_tools(&self, subject: &str) -> &[CustomTool] {
        self.custom_tools.get(subject).map_or(&[], Vec::as_slice)
    }

    /// Validates and inserts (or replaces by `tool.id`) a custom tool for `subject`.
    pub fn add_custom_tool(&mut self, subject: &str, tool: CustomTool) -> Result<(), CustomToolError> {
        tool.validate()?;
        let list = self.custom_tools.entry(subject.to_owned()).or_default();
        if let Some(existing) = list.iter_mut().find(|item| item.id == tool.id) {
            *existing = tool;
            return Ok(());
        }
        if list.len() >= CUSTOM_TOOLS_MAX {
            return Err(CustomToolError::TooMany);
        }
        list.push(tool);
        Ok(())
    }

    /// Removes the custom tool with `tool_id` for `subject` and clears its stored
    /// permission so a future custom tool reusing that id cannot inherit a grant.
    pub fn remove_custom_tool(&mut self, subject: &str, tool_id: &str) -> bool {
        let Some(list) = self.custom_tools.get_mut(subject) else {
            return false;
        };
        let before = list.len();
        list.retain(|item| item.id != tool_id);
        if list.len() == before {
            return false;
        }
        if list.is_empty() {
            self.custom_tools.remove(subject);
        }
        self.permissions
            .set(subject, &tool_capability(tool_id), Permission::default());
        true
    }

    /// Removes all permissions and custom tools belonging to `subject`
    /// (called on profile deletion or plugin removal). Returns `true` if anything
    /// was removed.
    pub fn forget_subject(&mut self, subject: &str) -> bool {
        let had_perms = self.permissions.subjects.remove(subject).is_some();
        let had_tools = self.custom_tools.remove(subject).is_some();
        had_perms || had_tools
    }

    /// Whether no permissions and no custom tools are stored.
    pub fn is_empty(&self) -> bool {
        self.permissions.is_empty() && self.custom_tools.is_empty()
    }
}

#[cfg(test)]
#[path = "computer_tools_tests.rs"]
mod tests;
