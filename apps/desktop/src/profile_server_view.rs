//! Hosting-server disk and server-part metadata flattened onto `ProfileDetail`.

use anclav_domain::{Arch, PartVersion, Profile, Server, ServerHealth};
use serde::Serialize;

use crate::core::Core;

/// Remote server facts surfaced alongside a server profile's detail view.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ServerProfileInfo {
    #[serde(rename = "serverId", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "serverDiskUsedBytes", skip_serializing_if = "Option::is_none")]
    pub disk_used_bytes: Option<u64>,
    #[serde(rename = "serverDiskTotalBytes", skip_serializing_if = "Option::is_none")]
    pub disk_total_bytes: Option<u64>,
    #[serde(rename = "serverDiskFreeBytes", skip_serializing_if = "Option::is_none")]
    pub disk_free_bytes: Option<u64>,
    #[serde(rename = "serverPartUpdate", skip_serializing_if = "Option::is_none")]
    pub part_update: Option<String>,
    #[serde(rename = "serverPartInstalled", skip_serializing_if = "Option::is_none")]
    pub part_installed: Option<String>,
    #[serde(rename = "serverInstallable", skip_serializing_if = "Option::is_none")]
    pub installable: Option<bool>,
}

impl ServerProfileInfo {
    /// Builds server metadata for `profile`, returning empty defaults for local profiles.
    pub(crate) fn for_profile(core: &Core, profile: &Profile) -> Self {
        let Some(sid) = profile.location.server() else {
            return Self::default();
        };
        let Ok(server) = core.servers().get(sid) else {
            return Self {
                id: Some(sid.to_string()),
                ..Self::default()
            };
        };
        Self::from_server(&server, |arch| core.parts.version_and_size(arch).ok().flatten())
    }

    pub(crate) fn from_server(
        server: &Server,
        carried: impl FnOnce(Arch) -> Option<(PartVersion, Option<u64>)>,
    ) -> Self {
        let arch = server.arch.or_else(|| match &server.health {
            ServerHealth::Checked { facts } => facts.arch(),
            _ => None,
        });
        let carried = arch.and_then(carried);
        let carried_size = carried.as_ref().and_then(|(_, size)| *size);
        let (used, total, free, installed) = match &server.health {
            ServerHealth::Checked { facts } => (
                facts.used_bytes,
                facts.total_bytes,
                facts.free_bytes,
                facts.part.as_ref().map(ToString::to_string),
            ),
            ServerHealth::Unchecked | ServerHealth::Unreachable { .. } => (None, None, None, None),
        };
        Self {
            id: Some(server.id.to_string()),
            disk_used_bytes: used,
            disk_total_bytes: total,
            disk_free_bytes: free,
            part_update: crate::servers::part_update(server, |_| carried.map(|(v, _)| v)),
            part_installed: installed,
            installable: Some(crate::servers::can_install_or_update(server, carried_size)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{
        KeyName, SSH_PORT, ServerFacts, ServerHost, ServerId, ServerKey, ServerName, ServerUser,
    };

    fn checked_server(probe: &str) -> Server {
        let mut server = Server::new(
            ServerId::try_from("0123456789abcdef").unwrap(),
            ServerName::try_from("hetzner-vps").unwrap(),
            ServerHost::try_from("203.0.113.7").unwrap(),
            SSH_PORT,
            ServerUser::try_from("anclav").unwrap(),
            ServerKey::Own(KeyName::try_from("id_ed25519").unwrap()),
        );
        server.health = ServerHealth::Checked {
            facts: ServerFacts::parse(probe),
        };
        server
    }

    #[test]
    fn extracts_disk_stats_and_part_update_from_checked_server() {
        let server = checked_server(
            "os=Linux\nmachine=x86_64\nkernel=6.12.0\nkvm=missing\n\
             total_kib=83886080\nused_kib=20971520\nfree_kib=62914560\n\
             systemd_user=yes\nlinger=yes\npart=0.3.7+abc\n",
        );
        let info = ServerProfileInfo::from_server(&server, |_| {
            Some((
                PartVersion::try_from("0.3.9+def").unwrap(),
                Some(50 * 1024 * 1024),
            ))
        });
        assert_eq!(info.id.as_deref(), Some("0123456789abcdef"));
        assert_eq!(info.disk_used_bytes, Some(20_971_520 * 1024));
        assert_eq!(info.disk_total_bytes, Some(83_886_080 * 1024));
        assert_eq!(info.disk_free_bytes, Some(62_914_560 * 1024));
        assert_eq!(info.part_installed.as_deref(), Some("0.3.7+abc"));
        assert_eq!(info.part_update.as_deref(), Some("0.3.9+def"));
        assert_eq!(info.installable, Some(true));
    }

    #[test]
    fn allows_in_place_part_update_on_low_disk_server_when_part_fits() {
        // 1 GiB free is below the 2 GiB Direct VPS / 10 GiB KVM fresh-install floor,
        // yet fits a 50 MiB server-part update (`4 * 50 MiB = 200 MiB`).
        let server = checked_server(
            "os=Linux\nmachine=x86_64\nkernel=6.12.0\nkvm=usable\n\
             free_kib=1048576\nsystemd_user=yes\nlinger=yes\npart=0.3.7+abc\n",
        );
        let info = ServerProfileInfo::from_server(&server, |_| {
            Some((
                PartVersion::try_from("0.3.9+def").unwrap(),
                Some(50 * 1024 * 1024),
            ))
        });
        assert_eq!(info.part_update.as_deref(), Some("0.3.9+def"));
        assert_eq!(info.installable, Some(true));
    }
}
