//! Import-time validation and secret reconciliation for untrusted `.anclav` bundles.

use std::collections::{BTreeMap, BTreeSet};

use crate::bundle::{BUNDLE_MAX_DISK_BYTES, BundleError, PortableProfile};
use crate::endpoint::{Endpoint, EndpointError, EndpointKind, EndpointName, add_endpoint};
use crate::entry::{EntryError, EntryOverride, EntryRoute, validate_entry_for_exit};
use crate::exit_pin::ExitPin;
use crate::ids::VaultId;
use crate::network::ExitError;
use crate::profile::{Profile, ProfileId};
use crate::profile_vault::{VAULT_ENTRIES_MAX, VaultEntryId};
use crate::resources::ResourceLimits;
use crate::secrets::{ExitSecrets, ProfileSecrets, PublicExit};
use crate::server::Location;

const MIB: u64 = 1 << 20;

/// Options controlling how a `.anclav` bundle is imported.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleImportOptions {
    /// Optional explicit display name; if `None`, picks a non-colliding name from the bundle.
    pub name_override: Option<String>,
    /// Explicit approval to unpack up to this many logical bytes.
    pub approved_disk_bytes: Option<u64>,
}

impl BundleImportOptions {
    /// Keep the original decompression limit unless the user approves a larger disk.
    pub const DEFAULT_DISK_LIMIT: u64 = 64 << 30;

    pub fn disk_limit(&self) -> u64 {
        self.approved_disk_bytes
            .unwrap_or(Self::DEFAULT_DISK_LIMIT)
            .min(BUNDLE_MAX_DISK_BYTES)
    }
}

/// Validates an untrusted [`PortableProfile`] and optional [`ProfileSecrets`] on import,
/// clamping resources against `limits` + `actual_disk_bytes`, validating `exit`/`entry`,
/// and reconciling every secret reference with the secrets actually present.
#[expect(clippy::too_many_arguments, reason = "profile materialization inputs")]
pub(crate) fn materialize_profile(
    portable: PortableProfile,
    secrets: Option<ProfileSecrets>,
    id: ProfileId,
    name: String,
    vault_id: Option<VaultId>,
    limits: ResourceLimits,
    actual_disk_bytes: Option<u64>,
    includes_user_data: bool,
) -> Result<(Profile, ProfileSecrets), BundleError> {
    let includes_disk = actual_disk_bytes.is_some();
    let carries_home = includes_disk || includes_user_data;
    let resources = clamp_resources(portable.resources, limits, actual_disk_bytes)?;

    let mut kept = secrets.unwrap_or_default();
    // Never import server gocryptfs keys onto a local profile.
    kept.disk_key = None;

    let (mut exit, exit_secrets) = reconcile_exit(portable.exit, kept.exit)?;
    kept.exit = exit_secrets;
    // A server named by another installation means nothing here: the exit goes
    // to its address, and its server is found or picked again (ADR 0034 §4).
    if let PublicExit::Ssh(ssh) = &mut exit {
        ssh.server = None;
    }

    let exit_pin = if matches!(exit, PublicExit::None) {
        ExitPin::Off
    } else {
        portable
            .exit_pin
            .normalized()
            .map_err(|_| BundleError::InvalidFormat)?
    };

    let (entry, entry_secrets) = reconcile_entry(portable.entry, kept.entry, &exit)?;
    kept.entry = entry_secrets;

    let providers: BTreeSet<_> = portable
        .providers
        .into_iter()
        .filter(|p| kept.providers.contains_key(p))
        .collect();
    kept.providers.retain(|p, _| providers.contains(p));

    let endpoints = reconcile_endpoints(portable.endpoints)?;
    let endpoint_names: BTreeSet<_> = endpoints.iter().map(|e| e.name.clone()).collect();
    let endpoint_keys: BTreeSet<_> = portable
        .endpoint_keys
        .into_iter()
        .filter(|n| endpoint_names.contains(n) && kept.endpoints.contains_key(n))
        .collect();
    kept.endpoints.retain(|n, _| endpoint_keys.contains(n));

    let claude_code_endpoint = portable.claude_code_endpoint.filter(|n| {
        endpoints
            .iter()
            .any(|e| &e.name == n && e.kind == EndpointKind::Anthropic)
    });

    let variables: BTreeSet<_> = portable
        .variables
        .into_iter()
        .filter(|n| kept.variables.contains_key(n))
        .collect();
    kept.variables.retain(|n, _| variables.contains(n));

    validate_imported_vault(&kept.vault)?;

    let profile = Profile {
        id,
        name,
        device: portable.device,
        resources,
        device_revision: portable.device_revision.max(1),
        exit,
        entry,
        exit_pin,
        projects: Vec::new(),
        presets: portable.presets,
        browser: portable.browser,
        components: portable.components,
        vault_id,
        harnesses: if includes_disk {
            portable.harnesses
        } else {
            BTreeMap::new()
        },
        signs_in: portable.signs_in,
        // Without the disk or user data there are no folders for them: the machine is new.
        accounts: if carries_home {
            portable.accounts
        } else {
            BTreeMap::new()
        },
        forget_other_accounts: carries_home && portable.forget_other_accounts,
        providers,
        endpoints,
        endpoint_keys,
        claude_code_endpoint,
        variables,
        location: Location::Local,
        runtime_mode: crate::server::ServerMode::MicroVm,
        encrypted: false,
        journal: portable.journal,
        folder: None,
        host_build_mode: crate::host_build_mode::HostBuildMode::Off,
        persona_enabled: portable.persona_enabled,
        agents_enabled: portable.agents_enabled,
        vault_enabled: portable.vault_enabled,
        // Never import auto-forwarded host ports from an untrusted bundle.
        pinned_ports: Vec::new(),
        ephemeral: false,
        ephemeral_expires_at: None,
        icon: crate::ProfileIcon::normalize(portable.icon),
        color: crate::ProfileColor::normalize(portable.color),
        notes: crate::profile_meta::sanitize_stored_notes(portable.notes),
        tags: crate::profile_meta::sanitize_stored_tags(portable.tags),
        keep_awake: false,
    };
    Ok((profile, kept))
}

fn clamp_resources(
    raw: crate::resources::Resources,
    limits: ResourceLimits,
    actual_disk_bytes: Option<u64>,
) -> Result<crate::resources::Resources, BundleError> {
    let Some(disk_bytes) = actual_disk_bytes else {
        return Ok(raw.within(limits));
    };
    if disk_bytes > BUNDLE_MAX_DISK_BYTES {
        return Err(BundleError::TooLarge);
    }
    let actual_disk_mib = u32::try_from(disk_bytes.div_ceil(MIB)).unwrap_or(u32::MAX);
    let effective_limits = limits.keeping_disk(actual_disk_mib);
    let mut clamped = raw.within(effective_limits);
    clamped.disk_mib = clamped.disk_mib.max(actual_disk_mib);
    Ok(clamped)
}

fn reconcile_exit(
    raw_exit: PublicExit,
    raw_secrets: ExitSecrets,
) -> Result<(PublicExit, ExitSecrets), BundleError> {
    let candidate = match raw_exit {
        PublicExit::Saved { .. } => PublicExit::None,
        other => other,
    };
    if !candidate.has_secrets() {
        candidate
            .clone()
            .join(ExitSecrets::default())
            .map_err(|_| BundleError::InvalidFormat)?;
        return Ok((candidate, ExitSecrets::default()));
    }
    match candidate.clone().join(raw_secrets.clone()) {
        Ok(_) => Ok((candidate, raw_secrets)),
        Err(ExitError::SecretMissing(_)) => {
            let downgraded = match candidate {
                PublicExit::WireGuard(_) | PublicExit::Ssh(_) => PublicExit::None,
                PublicExit::Http(mut p) => {
                    p.user = None;
                    PublicExit::Http(p)
                }
                PublicExit::Socks5(mut p) => {
                    p.user = None;
                    PublicExit::Socks5(p)
                }
                other => other,
            };
            downgraded
                .clone()
                .join(ExitSecrets::default())
                .map_err(|_| BundleError::InvalidFormat)?;
            Ok((downgraded, ExitSecrets::default()))
        }
        Err(_) => Err(BundleError::InvalidFormat),
    }
}

fn reconcile_entry(
    raw_entry: EntryOverride,
    raw_secrets: ExitSecrets,
    exit: &PublicExit,
) -> Result<(EntryOverride, ExitSecrets), BundleError> {
    let EntryOverride::Custom(route) = raw_entry else {
        return Ok((raw_entry, ExitSecrets::default()));
    };
    if matches!(route, EntryRoute::SshServer { .. }) {
        return Ok((EntryOverride::Inherit, ExitSecrets::default()));
    }
    let (resolved, kept_secrets) = if route.has_secrets() {
        match route.clone().join(raw_secrets.clone()) {
            Ok(_) => (EntryOverride::Custom(route), raw_secrets),
            Err(EntryError::SecretMissing(_)) => (EntryOverride::Inherit, ExitSecrets::default()),
            Err(_) => return Err(BundleError::InvalidFormat),
        }
    } else {
        route
            .clone()
            .join(ExitSecrets::default())
            .map_err(|_| BundleError::InvalidFormat)?;
        (EntryOverride::Custom(route), ExitSecrets::default())
    };
    if let EntryOverride::Custom(ref active_route) = resolved {
        validate_entry_for_exit(active_route, exit).map_err(|_| BundleError::InvalidFormat)?;
    }
    Ok((resolved, kept_secrets))
}

pub(crate) fn sanitize_exit(exit: PublicExit, include_secrets: bool) -> PublicExit {
    match exit {
        PublicExit::Saved { .. } => PublicExit::None,
        PublicExit::WireGuard(_) | PublicExit::Ssh(_) if !include_secrets => PublicExit::None,
        PublicExit::Http(mut p) if !include_secrets => {
            p.user = None;
            PublicExit::Http(p)
        }
        PublicExit::Socks5(mut p) if !include_secrets => {
            p.user = None;
            PublicExit::Socks5(p)
        }
        other => other,
    }
}

pub(crate) fn sanitize_entry(entry: &EntryOverride, include_secrets: bool) -> EntryOverride {
    match entry {
        EntryOverride::Custom(EntryRoute::SshServer { .. }) => EntryOverride::Inherit,
        EntryOverride::Custom(route) if !include_secrets && route.has_secrets() => EntryOverride::Inherit,
        other => other.clone(),
    }
}

fn is_local_or_lan(endpoint: &Endpoint) -> bool {
    endpoint.local_route().is_some() || matches!(endpoint.kind, EndpointKind::Local | EndpointKind::Lan)
}

/// Strips host-local and LAN model endpoints on export and reconciles references.
pub(crate) fn portable_endpoints(
    raw: &[Endpoint],
    raw_keys: &BTreeSet<EndpointName>,
    raw_claude_code: Option<&EndpointName>,
    include_secrets: bool,
) -> (Vec<Endpoint>, BTreeSet<EndpointName>, Option<EndpointName>) {
    let endpoints: Vec<Endpoint> = raw.iter().filter(|e| !is_local_or_lan(e)).cloned().collect();
    let names: BTreeSet<&EndpointName> = endpoints.iter().map(|e| &e.name).collect();
    let keys = if include_secrets {
        raw_keys.iter().filter(|n| names.contains(n)).cloned().collect()
    } else {
        BTreeSet::new()
    };
    let claude_code = raw_claude_code
        .filter(|n| {
            endpoints
                .iter()
                .any(|e| &e.name == *n && e.kind == EndpointKind::Anthropic)
        })
        .cloned();
    (endpoints, keys, claude_code)
}

/// Strips host-local/LAN endpoints from untrusted bundles and enforces `ENDPOINTS_MAX` + uniqueness.
fn reconcile_endpoints(raw: Vec<Endpoint>) -> Result<Vec<Endpoint>, BundleError> {
    let mut kept = Vec::new();
    for endpoint in raw {
        if is_local_or_lan(&endpoint) {
            continue;
        }
        kept = add_endpoint(&kept, endpoint).map_err(|err| match err {
            EndpointError::TooMany => BundleError::TooLarge,
            _ => BundleError::InvalidFormat,
        })?;
    }
    Ok(kept)
}

fn validate_imported_vault(entries: &[crate::profile_vault::VaultEntry]) -> Result<(), BundleError> {
    if entries.len() > VAULT_ENTRIES_MAX {
        return Err(BundleError::TooLarge);
    }
    let mut seen: BTreeSet<&VaultEntryId> = BTreeSet::new();
    for entry in entries {
        if !seen.insert(&entry.id) {
            return Err(BundleError::InvalidFormat);
        }
        entry.validate().map_err(|_| BundleError::InvalidFormat)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Resources;

    #[test]
    fn bundle_accepts_recommended_disks_and_rejects_one_byte_over_the_limit() {
        let limits = ResourceLimits {
            max_cores: 4,
            max_memory_mib: 4096,
            comfortable_memory_mib: 2048,
            max_disk_mib: 1024 * 1024,
            comfortable_disk_mib: 1024 * 1024,
        };
        let largest = Resources::recommended(limits).disk_mib;
        assert_eq!(u64::from(largest) * MIB, BUNDLE_MAX_DISK_BYTES);
        for size in [128 * 1024, 256 * 1024] {
            let bytes = u64::from(size) * MIB;
            let imported = clamp_resources(Resources::default(), limits, Some(bytes)).unwrap();
            assert_eq!(imported.disk_mib, size);
        }
        assert_eq!(
            clamp_resources(Resources::default(), limits, Some(BUNDLE_MAX_DISK_BYTES + 1)),
            Err(BundleError::TooLarge)
        );
    }
}
