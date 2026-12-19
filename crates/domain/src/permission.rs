//! One permission model for whatever asks to act on this computer (ADR 0038):
//! a profile's machine asking for one of the computer's tools today, a plugin
//! later — the same grants, the same questions to the person, the same answers.
//!
//! Like a phone's: each capability of each subject is allowed «ask every time»,
//! «for this session» (until the subject stops: the machine, the plugin's run) or
//! «always». How far a «yes» may reach depends on where the action runs: inside a
//! cage any grant; outside one (as the person) never «always»; on a computer with
//! no cage only «ask every time». Pure: the stores and the questions live with
//! their callers.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// How a capability's use is allowed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grant {
    /// Every use asks the person.
    #[default]
    Ask,
    /// Asks once; then allowed until the subject stops.
    Session,
    /// Allowed without asking.
    Always,
}

impl Grant {
    /// Plain wire word for this grant.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Session => "session",
            Self::Always => "always",
        }
    }
}

/// The person's answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Once,
    Session,
    Always,
    Deny,
}

/// Where an action runs, which bounds how far a «yes» may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Isolation {
    /// In a cage (offline, a copy of the project, nothing of the person's).
    Caged,
    /// As the person, by their choice (the bridge's Unrestricted mode).
    Uncaged,
    /// This computer has no cage, so nothing may be allowed ahead.
    NoCage,
}

impl Isolation {
    /// The longest «yes» possible here besides «once».
    pub const fn longest(self) -> Option<Grant> {
        match self {
            Self::Caged => Some(Grant::Always),
            Self::Uncaged => Some(Grant::Session),
            Self::NoCage => None,
        }
    }

    /// `grant` as it may work here: capped at [`Self::longest`].
    pub const fn cap(self, grant: Grant) -> Grant {
        match (self.longest(), grant) {
            (None | Some(Grant::Ask), _) => Grant::Ask,
            (Some(Grant::Session), Grant::Always) => Grant::Session,
            (Some(_), g) => g,
        }
    }

    /// Whether `answer` is one this question may get.
    pub const fn accepts(self, answer: Answer) -> bool {
        match answer {
            Answer::Once | Answer::Deny => true,
            Answer::Session => !matches!(self, Self::NoCage),
            Answer::Always => matches!(self, Self::Caged),
        }
    }
}

/// How a use was allowed (for the journal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AllowedBy {
    Always,
    Session,
    Once,
}

impl AllowedBy {
    /// Plain wire word for how a run was allowed.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Session => "session",
            Self::Once => "once",
        }
    }

    /// Parses the wire word back into [`Self`].
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "always" => Some(Self::Always),
            "session" => Some(Self::Session),
            "once" => Some(Self::Once),
            _ => None,
        }
    }
}

/// What to do with one use of a capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow(AllowedBy),
    /// Ask the person; the question offers «once» and at most `longest`.
    Ask {
        longest: Option<Grant>,
    },
}

/// Decides one use: `grant` as stored, `isolation` where it would run,
/// `in_session` when a «for this session» was already given, `changed` when
/// what the use runs changed since the person last said «always» (a project's
/// build scripts): that asks again whatever the grant.
pub const fn decide(grant: Grant, isolation: Isolation, in_session: bool, changed: bool) -> Decision {
    let ask = Decision::Ask {
        longest: isolation.longest(),
    };
    if changed {
        return ask;
    }
    match isolation.cap(grant) {
        Grant::Always => Decision::Allow(AllowedBy::Always),
        Grant::Session if in_session => Decision::Allow(AllowedBy::Session),
        Grant::Session | Grant::Ask => ask,
    }
}

/// What an answer changes: the grant to store from now on (if any), whether the
/// session now allows the capability, and how this use was allowed (`None`: denied).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answered {
    pub store: Option<Grant>,
    pub session: bool,
    pub allowed: Option<AllowedBy>,
}

/// Applies `answer` given where the action runs; an answer the question could
/// not offer counts as «once» (never more than was asked).
pub const fn answered(answer: Answer, isolation: Isolation) -> Answered {
    let answer = if isolation.accepts(answer) {
        answer
    } else {
        Answer::Once
    };
    match answer {
        Answer::Deny => Answered {
            store: None,
            session: false,
            allowed: None,
        },
        Answer::Once => Answered {
            store: None,
            session: false,
            allowed: Some(AllowedBy::Once),
        },
        Answer::Session => Answered {
            store: Some(Grant::Session),
            session: true,
            allowed: Some(AllowedBy::Session),
        },
        Answer::Always => Answered {
            store: Some(Grant::Always),
            session: true,
            allowed: Some(AllowedBy::Always),
        },
    }
}

/// One capability of a subject: whether it is on and how its uses are allowed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permission {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub grant: Grant,
}

/// Every subject's permissions (`subject id → capability id → permission`): the
/// shape kept on disk by the store. Subject ids are `profile:<id>` (and later
/// `plugin:<id>`), capability ids `tool:<tool id>` (and later a plugin's).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub subjects: BTreeMap<String, BTreeMap<String, Permission>>,
}

impl Permissions {
    /// The permission of `capability` for `subject` (off, ask, when never set).
    pub fn get(&self, subject: &str, capability: &str) -> Permission {
        self.subjects
            .get(subject)
            .and_then(|caps| caps.get(capability))
            .copied()
            .unwrap_or_default()
    }

    /// Sets it; a permission back to off-and-ask is dropped, so nothing grows for nothing.
    pub fn set(&mut self, subject: &str, capability: &str, permission: Permission) {
        let caps = self.subjects.entry(subject.to_owned()).or_default();
        if permission == Permission::default() {
            caps.remove(capability);
        } else {
            caps.insert(capability.to_owned(), permission);
        }
        if caps.is_empty() {
            self.subjects.remove(subject);
        }
    }

    /// The capabilities `subject` has on.
    pub fn enabled(&self, subject: &str) -> BTreeSet<String> {
        self.subjects
            .get(subject)
            .map(|caps| {
                caps.iter()
                    .filter(|(_, p)| p.enabled)
                    .map(|(c, _)| c.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Forgets a subject (a deleted profile or removed plugin).
    pub fn forget(&mut self, subject: &str) {
        self.subjects.remove(subject);
    }

    /// Whether no non-default permissions are stored for any subject.
    pub fn is_empty(&self) -> bool {
        self.subjects.is_empty()
    }
}

/// The subject id of a profile's machine.
pub fn profile_subject(profile_id: &str) -> String {
    format!("profile:{profile_id}")
}

/// The subject id of a plugin.
pub fn plugin_subject(plugin_id: &str) -> String {
    format!("plugin:{plugin_id}")
}

/// The capability id of a computer tool.
pub fn tool_capability(tool_id: &str) -> String {
    format!("tool:{tool_id}")
}

#[cfg(test)]
#[path = "permission_tests.rs"]
mod tests;
