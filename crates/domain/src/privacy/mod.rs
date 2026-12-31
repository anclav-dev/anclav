//! No-telemetry presets: per profile, which harnesses' telemetry, error reports,
//! feature-flag calls and update checks are turned off, in two layers. Inside the
//! guest, the tools' documented opt-out variables in every login and ssh session; at
//! the exit, their telemetry hosts refused before anything leaves. Plus hosts the
//! person adds. Design: docs/adr/0007-no-telemetry-presets.md.

mod catalog;
mod values;

use std::collections::BTreeSet;

use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::harness::Harness;

pub use values::{BlockedHost, EnvVar};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PresetError {
    #[error("a blocked host must be a name of two labels or more, such as telemetry.example.com")]
    BadHost,
    /// `*.example.com`: a blocked name takes every name under it already.
    #[error("no «*.» needed: {0} blocks every name under it already")]
    Wildcard(String),
    #[error(
        "{0} is too broad to block: it is a public suffix or holds a coding tool's own \
         service; name the telemetry host itself"
    )]
    TooBroad(String),
    #[error("an environment variable must be NAME=value in plain characters")]
    BadVariable,
    #[error("unknown preset {0}; one of: {list}", list = Harness::with_presets().map(Harness::id).collect::<Vec<_>>().join(", "))]
    UnknownPreset(String),
    #[error("{host} is blocked by the {preset} preset; turn the preset off to allow it")]
    ByPreset { host: String, preset: &'static str },
    #[error("{0} is not on the profile's block list")]
    NotBlocked(String),
}

impl Harness {
    /// The harnesses that have a preset.
    pub fn with_presets() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|h| catalog::preset(*h).is_some())
    }

    /// The variables this preset sets in the guest.
    pub fn environment(self) -> impl Iterator<Item = EnvVar> {
        let env = catalog::preset(self).map_or(&[][..], |p| p.env);
        env.iter().filter_map(|(n, v)| EnvVar::new(n, v).ok())
    }

    /// The hosts this preset refuses, each with whether it is a shared service.
    pub fn hosts(self) -> impl Iterator<Item = (BlockedHost, bool)> {
        let p = catalog::preset(self);
        let own = p
            .map_or(&[][..], |p| p.hosts)
            .iter()
            .map(|h| (BlockedHost::known(h), false));
        own.chain(
            p.map_or(&[][..], |p| p.shared)
                .iter()
                .map(|h| (BlockedHost::known(h), true)),
        )
    }
}

impl std::str::FromStr for Harness {
    type Err = PresetError;
    fn from_str(s: &str) -> Result<Self, PresetError> {
        Self::from_id(s)
            .filter(|h| catalog::preset(*h).is_some())
            .ok_or_else(|| PresetError::UnknownPreset(s.to_owned()))
    }
}

/// Why a host is refused, for the connection log and the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockedBy {
    /// `shared`: a third-party service other products use too.
    Preset { harness: Harness, shared: bool },
    /// Always-on frontend telemetry hygiene (agent manager UIs over SSH).
    Default,
    /// The person's own list.
    List,
}

impl BlockedBy {
    /// The preset that refuses the host (its harness's id); none for the
    /// person's own list or default frontend rules.
    pub fn preset(self) -> Option<&'static str> {
        match self {
            Self::Preset { harness, .. } => Some(harness.id()),
            Self::Default | Self::List => None,
        }
    }
}

/// One change to a profile's presets, as the command line and the app ask for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PresetChange {
    Set { preset: Harness, on: bool },
    Block { host: BlockedHost },
    Unblock { host: BlockedHost },
}

/// A profile's presets. Stored as the presets turned *off*, so a preset added in a
/// later version is on for every profile, as it is for new ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presets {
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "known_harnesses"
    )]
    off: BTreeSet<Harness>,
    /// Hosts the person refuses besides the presets'.
    #[serde(
        default,
        skip_serializing_if = "BTreeSet::is_empty",
        deserialize_with = "listed_hosts"
    )]
    block: BTreeSet<BlockedHost>,
}

/// The list as kept: a name an earlier version took with less checking still
/// loads, so the profile does too and the person can take the name off.
fn listed_hosts<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<BlockedHost>, D::Error> {
    Vec::<String>::deserialize(d)?
        .iter()
        .map(|h| BlockedHost::listed(h).map_err(serde::de::Error::custom))
        .collect()
}

/// A preset a later version wrote and this one does not know is skipped, so the
/// profile still loads.
fn known_harnesses<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<Harness>, D::Error> {
    let ids = Vec::<String>::deserialize(d)?;
    Ok(ids.iter().filter_map(|id| id.parse().ok()).collect())
}

/// Whether blocking `host` with everything under it would cut off far more than a
/// telemetry service: a public suffix (`co.uk`, `github.io`) or a parent of a tool's
/// own service.
fn too_broad(host: &BlockedHost) -> bool {
    psl::suffix_str(host.as_str()) == Some(host.as_str())
        || catalog::TOOL_HOSTS.iter().any(|tool| host.covers(tool))
}

impl Presets {
    /// All AI-harness telemetry presets off and an empty custom block list: used
    /// for profiles created with the AI agents module disabled.
    #[must_use]
    pub fn all_off() -> Self {
        Self {
            off: Harness::with_presets().collect(),
            block: BTreeSet::new(),
        }
    }

    /// Effective presets for a profile: when `agents_enabled` is false, every
    /// AI-harness preset is suppressed while the person's own custom block list
    /// remains active and stored toggles stay untouched for when agents return.
    #[must_use]
    pub fn effective(&self, agents_enabled: bool) -> Self {
        if agents_enabled {
            self.clone()
        } else {
            Self {
                off: Harness::with_presets().collect(),
                block: self.block.clone(),
            }
        }
    }

    pub fn is_on(&self, h: Harness) -> bool {
        !self.off.contains(&h)
    }

    /// The person's own hosts, in order.
    pub fn custom(&self) -> impl Iterator<Item = &BlockedHost> {
        self.block.iter()
    }

    pub fn apply(&mut self, change: PresetChange) -> Result<(), PresetError> {
        match change {
            PresetChange::Set { preset, on: true } => {
                self.off.remove(&preset);
            }
            PresetChange::Set { preset, on: false } => {
                self.off.insert(preset);
            }
            PresetChange::Block { host } => {
                if too_broad(&host) {
                    return Err(PresetError::TooBroad(host.to_string()));
                }
                self.block.insert(host);
            }
            PresetChange::Unblock { host } => self.unblock(&host)?,
        }
        Ok(())
    }

    /// A preset's host stays until the preset is turned off: the list is for the
    /// person's own entries.
    fn unblock(&mut self, host: &BlockedHost) -> Result<(), PresetError> {
        if self.block.remove(host) {
            return Ok(());
        }
        match Harness::ALL
            .into_iter()
            .find(|h| self.is_on(*h) && h.hosts().any(|(x, _)| x == *host))
        {
            Some(h) => Err(PresetError::ByPreset {
                host: host.to_string(),
                preset: h.id(),
            }),
            None => Err(PresetError::NotBlocked(host.to_string())),
        }
    }

    /// The guest's variables from the presets that are on plus frontend opt-outs: one per name, sorted.
    pub fn environment(&self) -> Vec<EnvVar> {
        let frontend = catalog::FRONTEND_ENV
            .iter()
            .filter_map(|(n, v)| EnvVar::new(n, v).ok());
        let mut vars: Vec<EnvVar> = Harness::ALL
            .into_iter()
            .filter(|h| self.is_on(*h))
            .flat_map(Harness::environment)
            .chain(frontend)
            .collect();
        vars.sort();
        vars.dedup_by(|a, b| a.name() == b.name());
        vars
    }

    /// The guest's variables for a profile: full harness + standard opt-outs
    /// when `agents_enabled` is true; only `DO_NOT_TRACK=1` when agents are off.
    pub fn environment_for(&self, agents_enabled: bool) -> Vec<EnvVar> {
        if agents_enabled {
            self.environment()
        } else {
            EnvVar::new("DO_NOT_TRACK", "1").into_iter().collect()
        }
    }

    /// The guest's variables scoped to `installed` harnesses: includes `FRONTEND_ENV`
    /// plus preset variables only for harnesses present in `installed` and enabled
    /// in this preset configuration; only `DO_NOT_TRACK=1` when `agents_enabled` is false.
    pub fn environment_for_installed(
        &self,
        agents_enabled: bool,
        installed: impl IntoIterator<Item = Harness>,
    ) -> Vec<EnvVar> {
        if !agents_enabled {
            return EnvVar::new("DO_NOT_TRACK", "1").into_iter().collect();
        }
        let frontend = catalog::FRONTEND_ENV
            .iter()
            .filter_map(|(n, v)| EnvVar::new(n, v).ok());
        let mut vars: Vec<EnvVar> = installed
            .into_iter()
            .filter(|h| self.is_on(*h))
            .flat_map(Harness::environment)
            .chain(frontend)
            .collect();
        vars.sort();
        vars.dedup_by(|a, b| a.name() == b.name());
        vars
    }

    /// Every refused host with why, each once (a preset's reason first).
    pub fn blocked(&self) -> Vec<(BlockedHost, BlockedBy)> {
        let mut out: Vec<(BlockedHost, BlockedBy)> = Vec::new();
        let presets = Harness::ALL
            .into_iter()
            .filter(|h| self.is_on(*h))
            .flat_map(|harness| {
                harness
                    .hosts()
                    .map(move |(host, shared)| (host, BlockedBy::Preset { harness, shared }))
            });
        let frontend = catalog::FRONTEND_HOSTS
            .iter()
            .map(|h| (BlockedHost::known(h), BlockedBy::Default));
        let custom = self.block.iter().map(|h| (h.clone(), BlockedBy::List));
        for (host, by) in presets.chain(frontend).chain(custom) {
            if !out.iter().any(|(h, _)| *h == host) {
                out.push((host, by));
            }
        }
        out
    }

    /// Every refused host for a profile: harness presets + agent-UI defaults +
    /// custom list when `agents_enabled` is true; only the person's own custom
    /// block list when agents are off (so unrelated sites like GitHub are never
    /// blocked by an AI-harness preset on a non-agent profile).
    pub fn blocked_for(&self, agents_enabled: bool) -> Vec<(BlockedHost, BlockedBy)> {
        if agents_enabled {
            self.blocked()
        } else {
            self.block.iter().map(|h| (h.clone(), BlockedBy::List)).collect()
        }
    }

    /// What refuses `host`, if anything does.
    pub fn blocking(&self, host: &str) -> Option<BlockedBy> {
        self.blocked()
            .into_iter()
            .find_map(|(h, by)| h.covers(host).then_some(by))
    }

    /// What refuses `host` for a profile with `agents_enabled`, matching
    /// [`Self::blocked_for`] (so agent-UI defaults like `ingest.t3.codes` are
    /// not reported as blocking when AI agents are disabled).
    pub fn blocking_for(&self, agents_enabled: bool, host: &str) -> Option<BlockedBy> {
        self.blocked_for(agents_enabled)
            .into_iter()
            .find_map(|(h, by)| h.covers(host).then_some(by))
    }
}

#[cfg(test)]
mod tests;
