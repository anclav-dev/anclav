//! Coding agents' command lines (harnesses): which there are and how Anclav installs
//! one in a machine — a pinned version, a download checked against its vendor's
//! digest, the commands it gives, the keys it reads (ADR 0011). The no-telemetry
//! presets of the same harnesses are in `privacy` (ADR 0007).

mod account;
mod account_launch;
mod account_sets;
mod cache;
mod catalog;
mod launch;
mod permission;
mod plan;
mod progress;
mod sign_in;
mod update;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};

pub use account::{
    ACCOUNT_TEXT_MAX, Account, AccountAnswer, AccountAsk, AccountText, AccountTextError, plan_title,
};
pub use account_sets::{
    ACCOUNT_POINTER, ACCOUNTS_DIR, ACCOUNTS_MAX, AccountSet, AccountSetError, AccountSlot, BootAccounts,
    SLOT_ID_MAX, SLOT_NAME_MAX, SettledSet, SlotId, SlotName,
};
pub use cache::{
    CachedHarnessEntry, CachedHarnessManifest, DigestHasher, HARNESS_ARTIFACT_MAX_BYTES, HARNESS_CACHE_ARCH,
    HARNESS_CACHE_MANIFEST_MAX_BYTES, HARNESS_CHUNK_BYTES, HarnessCacheError, HarnessCacheKey,
    HarnessCacheSummary, HarnessStageAnswer, HarnessStageAsk, HashedDigests, digest_of_sum,
};
pub use launch::{LaunchText, LaunchValue, LaunchVar};
pub use permission::{HarnessPermissions, PermissionMode, PermissionModeError};
pub use plan::{
    Digest, HttpsUrl, InnerPath, Install, LAUNCHER_START, Packing, PlainName, PlanError, VarName,
};
pub use progress::{InstallProgress, InstallStep, PROGRESS_EVERY, content_length, progress_due};
pub use sign_in::{SignIn, SignInFolder};
pub use update::{
    DIRECT_HARNESS_DIR, HARNESS_ROOT, LEGACY_DIRECT_HARNESS_DIR, UpdateCheck, due_updates,
    harness_of_program, in_use_script, parse_in_use, version_order,
};

use crate::endpoint::{Endpoint, claude_code_launch};
use crate::privacy::EnvVar;
use crate::provider::Provider;

/// An AI coding harness: its presets (ADR 0007) and, for
/// the command lines, how it is installed (ADR 0011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Harness {
    ClaudeCode,
    Codex,
    Antigravity,
    Copilot,
    Cursor,
    Kimi,
    #[serde(rename = "opencode")]
    OpenCode,
}

impl Harness {
    pub const ALL: [Self; 7] = [
        Self::ClaudeCode,
        Self::Codex,
        Self::Antigravity,
        Self::Copilot,
        Self::Cursor,
        Self::Kimi,
        Self::OpenCode,
    ];

    /// The id used on the command line and in stored profiles.
    pub const fn id(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Copilot => "copilot",
            Self::Cursor => "cursor",
            Self::Kimi => "kimi",
            Self::OpenCode => "opencode",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex CLI",
            Self::Antigravity => "Antigravity CLI",
            Self::Copilot => "GitHub Copilot CLI",
            Self::Cursor => "Cursor agent",
            Self::Kimi => "Kimi Code",
            Self::OpenCode => "OpenCode",
        }
    }

    /// The harness with this id.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|h| h.id() == id)
    }
}

/// The harnesses a stored profile names, as `Vec<id>`: a tool the catalog no longer
/// has (Gemini CLI, once) is skipped, so the profile still loads.
pub(crate) fn known_ids<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<Harness>, D::Error> {
    let ids = Vec::<String>::deserialize(d)?;
    Ok(ids.iter().filter_map(|id| Harness::from_id(id)).collect())
}

/// The harnesses a stored profile has installed, with their versions; the same skip.
pub(crate) fn known_installs<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<Harness, String>, D::Error> {
    let kept = BTreeMap::<String, String>::deserialize(d)?;
    Ok(kept
        .into_iter()
        .filter_map(|(id, version)| Some((Harness::from_id(&id)?, version)))
        .collect())
}

/// The accounts of each harness a stored profile keeps (ADR 0037): one of a
/// tool the catalog no longer has, of a tool without accounts apart, or that
/// does not fit together is skipped, so the profile still loads.
pub(crate) fn known_account_sets<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<Harness, AccountSet>, D::Error> {
    let kept = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(kept
        .into_iter()
        .filter_map(|(id, set)| {
            let h = Harness::from_id(&id).filter(|h| h.accounts_apart())?;
            Some((h, serde_json::from_value(set).ok()?))
        })
        .collect())
}

/// A harness as the catalog installs it.
#[derive(Debug)]
pub struct Package {
    pub version: &'static str,
    pub artifact: Artifact,
    pub artifact_x86_64: Artifact,
    /// Command names and the file each runs, inside the unpacked package.
    pub commands: &'static [(&'static str, &'static str)],
    /// The providers whose keys it reads from its environment.
    pub providers: &'static [Provider],
    /// The hosts it cannot work without, its API and its sign-in, which the
    /// profile's exit must let through (ADR 0022). Each is a tool host no
    /// preset refuses; a provider's API comes with its key (`Provider::api_host`).
    pub needs: &'static [&'static str],
    /// Variables of every session while it is installed: its own updater off (its
    /// files are root's, so it could not replace itself anyway), and where it
    /// keeps its sign-in when it would guess.
    pub env: &'static [(&'static str, &'static str)],
    /// How it signs in to its own account, and where it keeps its token.
    pub sign_in: SignIn,
    /// When it calls the machine's page opener for its sign-in.
    pub opens: Opens,
}

/// When a harness calls the page opener (`BROWSER`, `xdg-open`) for its sign-in.
/// In the machine the profile's browser is always reachable through it, from any
/// session (ADR 0010); a tool that guesses otherwise from the session runs with
/// the guess made true, so its sign-in comes to that browser too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    Always,
    /// Not in an ssh session (`SSH_CONNECTION`, `SSH_CLIENT`, `SSH_TTY`): every
    /// session of the machine is one. Runs without them.
    NotOverSsh,
}

/// What an ssh session sets that tools read as "the person is elsewhere".
const SSH_SESSION_VARS: [&str; 3] = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"];

#[derive(Debug)]
pub struct Artifact {
    pub url: &'static str,
    pub sum: Sum,
    pub pack: Pack,
}

/// The digest the vendor publishes.
#[derive(Debug, Clone, Copy)]
pub enum Sum {
    Sha256(&'static str),
    /// Hex (npm's base64 integrity converted once, when the entry was made).
    Sha512(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub enum Pack {
    File(&'static str),
    /// One executable compressed with zstd.
    Zstd(&'static str),
    TarGz,
}

impl Harness {
    /// How Anclav installs it.
    pub fn package(self) -> &'static Package {
        catalog::package(self)
    }

    /// The catalog's pinned vendor digest for this harness (arm64 default).
    pub fn catalog_digest(self) -> Digest {
        digest_of_sum(self.package().artifact.sum)
    }

    /// The catalog's pinned vendor digest for this harness on `arch`.
    pub fn catalog_digest_for(self, arch: &str) -> Digest {
        digest_of_sum(self.package().artifact_for(arch).sum)
    }

    /// Builds an install/relink plan targeting `installed_version` (or catalog
    /// version when `None`) for target CPU architecture `arch`.
    pub fn install_plan_for_version_and_arch(
        self,
        installed_version: Option<&str>,
        credential: Credential,
        via: Option<&Endpoint>,
        permission_mode: PermissionMode,
        arch: &str,
    ) -> Result<Vec<Install>, PlanError> {
        let p = self.package();
        let mut own = p.install_for_arch(self.id(), arch)?;
        if let Some(ver) = installed_version {
            own.version = PlainName::try_from(ver.to_owned())?;
        }
        own.accounts = credential == Credential::SignIn && self.accounts_apart();
        match (credential, via) {
            (Credential::SignIn, _) => {
                own.without = p
                    .providers
                    .iter()
                    .flat_map(|pr| pr.variables())
                    .map(|v| VarName::try_from((*v).to_owned()))
                    .collect::<Result<_, _>>()?;
            }
            (Credential::Key, Some(endpoint)) => (own.without, own.with) = claude_code_launch(endpoint),
            (Credential::Key, None) => {}
        }
        own.permission_mode = permission_mode;
        p.opener_environment(&mut own)?;
        Ok(vec![own])
    }
}

impl Package {
    /// Selects the catalog artifact for `arch` (`x86_64`/`amd64`/`linux-x86_64`/`linux-x64`
    /// selects `artifact_x86_64`; `aarch64`/`arm64`/`linux-arm64` selects `artifact`).
    pub fn artifact_for(&self, arch: &str) -> &Artifact {
        if cache::is_x86_64_arch(arch) {
            &self.artifact_x86_64
        } else {
            &self.artifact
        }
    }

    /// Builds the base [`Install`] record for `arch`.
    pub fn install_for_arch(&self, id: &str, arch: &str) -> Result<Install, PlanError> {
        let name = |s: &str| PlainName::try_from(s.to_owned());
        let a = self.artifact_for(arch);
        let packing = match a.pack {
            Pack::File(n) => Packing::File { name: name(n)? },
            Pack::Zstd(n) => Packing::Zstd { name: name(n)? },
            Pack::TarGz => Packing::TarGz,
        };
        let digest = digest_of_sum(a.sum);
        Ok(Install {
            id: name(id)?,
            version: name(self.version)?,
            url: HttpsUrl::try_from(a.url.to_owned())?,
            digest,
            packing,
            commands: self
                .commands
                .iter()
                .map(|(c, target)| Ok((name(c)?, InnerPath::try_from((*target).to_owned())?)))
                .collect::<Result<_, PlanError>>()?,
            without: Vec::new(),
            with: Vec::new(),
            permission_mode: PermissionMode::Ask,
            accounts: false,
        })
    }

    /// Its commands' environment that makes it call the page opener.
    fn opener_environment(&self, own: &mut Install) -> Result<(), PlanError> {
        match self.opens {
            Opens::Always => {}
            Opens::NotOverSsh => {
                for v in SSH_SESSION_VARS {
                    own.without.push(VarName::try_from(v.to_owned())?);
                }
            }
        }
        Ok(())
    }
}

/// How a harness proves who it is in a profile: the providers' keys, or a sign-in
/// to its own account. One or the other: a key in the environment would override
/// a stored sign-in in some harnesses (and the reverse in others).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Credential {
    Key,
    SignIn,
}

impl Harness {
    /// Its credential in a profile where `signs_in` lists the harnesses signed in
    /// to; one that reads no key always signs in.
    pub fn credential(self, signs_in: &BTreeSet<Self>) -> Credential {
        let reads_keys = !self.package().providers.is_empty();
        if reads_keys && !signs_in.contains(&self) {
            Credential::Key
        } else {
            Credential::SignIn
        }
    }
}

/// What installing (or updating) `harness` asks of the machine. A harness that signs
/// in runs without the keys' variables, and every harness so that its sign-in
/// reaches the profile's browser ([`Opens`]). `via`: the endpoint the profile points
/// the whole tool at (Claude Code's choice, ADR 0016), for a harness that uses keys.
/// A list on the wire: the guest agent installs packages in order.
pub fn install_plan(
    harness: Harness,
    credential: Credential,
    via: Option<&Endpoint>,
) -> Result<Vec<Install>, PlanError> {
    install_plan_with_permission(harness, credential, via, PermissionMode::Ask)
}

/// Like [`install_plan`], with a per-harness [`PermissionMode`] applied by the launcher.
pub fn install_plan_with_permission(
    harness: Harness,
    credential: Credential,
    via: Option<&Endpoint>,
    permission_mode: PermissionMode,
) -> Result<Vec<Install>, PlanError> {
    install_plan_for_version(harness, None, credential, via, permission_mode)
}

/// Builds an install/relink plan targeting `installed_version` when provided (so
/// relinking an already-installed version rewrites launchers without triggering a
/// network download of a newer catalog version), or the catalog version when `None`.
pub fn install_plan_for_version(
    harness: Harness,
    installed_version: Option<&str>,
    credential: Credential,
    via: Option<&Endpoint>,
    permission_mode: PermissionMode,
) -> Result<Vec<Install>, PlanError> {
    harness.install_plan_for_version_and_arch(
        installed_version,
        credential,
        via,
        permission_mode,
        HARNESS_CACHE_ARCH,
    )
}

/// The package folders that go with `harness`.
pub fn removal(harness: Harness) -> Result<Vec<PlainName>, PlanError> {
    Ok(vec![PlainName::try_from(harness.id().to_owned())?])
}

/// Variables of every session for these installed harnesses.
pub fn environment(installed: impl IntoIterator<Item = Harness>) -> Vec<EnvVar> {
    let mut vars: Vec<EnvVar> = installed
        .into_iter()
        .map(Harness::package)
        .flat_map(|p| p.env.iter().filter_map(|(n, v)| EnvVar::new(n, v).ok()))
        .collect();
    vars.sort();
    vars.dedup();
    vars
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
