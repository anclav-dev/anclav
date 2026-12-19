//! What a server's check found, and whether machines can run there (ADR 0019).
//!
//! The check is a short POSIX script ([`probe`]) run with `sh -s` (the login
//! shell may be anything); it prints `key=value` lines that [`ServerFacts::parse`]
//! reads. A missing line reads as «not found», so an odd server is refused,
//! never taken for a good one.

use serde::{Deserialize, Serialize};

use crate::server::Arch;
use crate::server_part::{PartVersion, RemoteFolder, folder_line};

/// Execution mode for a remote server profile (ADR 0019, ADR 0032).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerMode {
    /// Hardware-isolated libkrun microVMs via `/dev/kvm` (multi-profile per server).
    #[default]
    MicroVm,
    /// Direct non-root Linux VPS workspace without `/dev/kvm` (strictly 1 profile per VPS).
    DirectHost,
}

impl ServerMode {
    pub const fn is_micro_vm(&self) -> bool {
        matches!(self, Self::MicroVm)
    }

    pub const fn is_direct_host(&self) -> bool {
        matches!(self, Self::DirectHost)
    }
}

/// The check's script after the line that sets `D`, the app's data folder there.
pub const PROBE: &str = r#"
echo "os=$(uname -s)"
echo "machine=$(uname -m)"
echo "kernel=$(uname -r)"
if [ ! -e /dev/kvm ]; then echo kvm=missing
elif [ -r /dev/kvm ] && [ -w /dev/kvm ]; then echo kvm=usable
else echo kvm=denied; fi
W="$D"; while [ ! -d "$W" ]; do W=$(dirname "$W"); done
df -Pk "$W" 2>/dev/null | awk 'NR==2 {printf "total_kib=%s\nused_kib=%s\nfree_kib=%s\n", $2, $3, $4}'
if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
then echo systemd_user=yes; else echo systemd_user=no; fi
if command -v gocryptfs >/dev/null 2>&1 && [ -r /dev/fuse ] && [ -w /dev/fuse ] && (command -v fusermount3 >/dev/null 2>&1 || command -v fusermount >/dev/null 2>&1); then echo gocryptfs=yes; else echo gocryptfs=no; fi
echo "linger=$(loginctl show-user "$(id -u)" -p Linger --value 2>/dev/null)"
if [ -r /proc/swaps ] && [ "$(wc -l < /proc/swaps)" -gt 1 ]; then echo swap=on; elif [ -s /var/lib/swap-off.wipe ]; then echo swap=wipe; else echo swap=off; fi
[ -r "$D/current/VERSION" ] && echo "part=$(head -c 64 "$D/current/VERSION")"
printf 'boot_id=%s\n' "$(cat /proc/sys/kernel/random/boot_id 2>/dev/null || true)"
exit 0
"#;

/// How long the check may run on the server before the app stops waiting:
/// `df` on a home whose NFS server is gone never ends.
pub const PROBE_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The check for a server whose app folder is `folder` (none: the default).
pub fn probe(folder: Option<&RemoteFolder>) -> String {
    format!("{}{PROBE}", folder_line(folder))
}

/// Minimum Linux kernel `(major, minor)` on `arm64` supporting custom KVM `MIDR_EL1` identity.
pub const CPU_IDENTITY_MIN_KERNEL: (u32, u32) = (6, 15);
/// The least free space a server needs for the image and a first microVM profile.
pub const FREE_MIN_GIB: u64 = 10;
/// The least free space a non-KVM VPS needs for a `DirectHost` workspace (ADR 0032).
pub const DIRECT_FREE_MIN_GIB: u64 = 2;
/// Room an update needs per byte of the part's tarball: the tarball, what it
/// unpacks to, and the old version until it goes.
const PART_ROOM: u64 = 4;
const KIB: u64 = 1024;
const GIB: u64 = 1024 * 1024 * 1024;
pub use crate::server_text::{parse_boot_id, parse_kernel_version};

/// Whether the server's user may run virtual machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kvm {
    Usable,
    /// `/dev/kvm` is there, but this user may not open it (not in the `kvm` group).
    Denied,
    /// No `/dev/kvm`: a VPS without nested virtualization, or KVM not loaded.
    Missing,
}

/// What the check read on the server.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is one yes or no the check read on its own"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerFacts {
    /// `uname -s`: `Linux` for a server machines can run on.
    pub os: String,
    /// `uname -m`.
    pub machine: String,
    /// `uname -r`.
    pub kernel: String,
    pub kvm: Kvm,
    /// Free space in the user's home; `None` when `df` said nothing.
    pub free_bytes: Option<u64>,
    /// Used space on the filesystem holding the app's data folder; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_bytes: Option<u64>,
    /// Total size of the filesystem holding the app's data folder; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// The user's systemd manager answers (machines run as its services).
    pub systemd_user: bool,
    /// `gocryptfs` and `/dev/fuse`, needed by encrypted profiles only.
    pub gocryptfs: bool,
    /// The user's services outlive their sessions (`loginctl enable-linger`):
    /// without it machines would stop when the app's connection ends.
    #[serde(default)]
    pub linger: bool,
    /// Swap is on: the VMM's memory, with the secrets, may be written to disk.
    #[serde(default)]
    pub swap: bool,
    /// Swap is off, but a swap-off was cut short before its swap files were wiped.
    #[serde(default)]
    pub swap_wipe: bool,
    /// The remote part's version in place there; `None` before an install.
    #[serde(default)]
    pub part: Option<PartVersion>,
    /// The server kernel's current boot id (`/proc/sys/kernel/random/boot_id`);
    /// changes on every reboot (ADR 0019, Phase 6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boot_id: Option<String>,
}

/// Why machines cannot run on a server; each is said with its fix in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum ServerProblem {
    NotLinux,
    /// A CPU family other than `x86_64` and `arm64`.
    Arch,
    NoKvm,
    KvmDenied,
    NoSystemdUser,
    LowDisk {
        free_gib: u64,
    },
    /// Services stop with the session; the install turns lingering on when
    /// the server lets the user do it.
    NoLinger,
}

impl ServerProblem {
    /// Installing the remote part fixes it (or says what the person must do).
    pub fn install_fixes(self) -> bool {
        matches!(self, Self::NoLinger)
    }
}

/// Which part of the way to a server failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerHop {
    /// The proxy (cannot be reached, or refused the login).
    Route,
    /// The server itself (behind the route, if there is one).
    Server,
}

/// A server's state as its last check left it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum ServerHealth {
    #[default]
    Unchecked,
    /// The app did not get in; `reason`: ssh's (or the route's) words.
    Unreachable {
        hop: ServerHop,
        reason: String,
    },
    Checked {
        facts: ServerFacts,
    },
}

impl ServerHealth {
    /// Machines can run there: checked, and at least one mode (`MicroVm` or `DirectHost`) is ready.
    pub fn usable(&self) -> bool {
        self.default_mode().is_some()
    }

    /// Default execution mode supported by this checked server.
    pub fn default_mode(&self) -> Option<ServerMode> {
        match self {
            Self::Checked { facts } => facts.default_mode(),
            Self::Unchecked | Self::Unreachable { .. } => None,
        }
    }

    /// Whether the checked server supports `mode`.
    pub fn supports(&self, mode: ServerMode) -> bool {
        matches!(self, Self::Checked { facts } if facts.supports(mode))
    }

    /// Raw kernel release string (`uname -r`) from the last check, if present.
    pub fn kernel_version(&self) -> Option<String> {
        match self {
            Self::Checked { facts } => facts.kernel_version(),
            Self::Unchecked | Self::Unreachable { .. } => None,
        }
    }

    /// Whether the checked server supports custom hardware ARM64 KVM `MIDR_EL1` CPU identity
    /// (Linux kernel `>= 6.15` on `arm64` with usable `/dev/kvm`).
    pub fn supports_cpu_identity(&self) -> bool {
        matches!(self, Self::Checked { facts } if facts.supports_cpu_identity())
    }
}

impl ServerFacts {
    /// Reads [`PROBE`]'s output; lines it does not know are skipped.
    pub fn parse(output: &str) -> Self {
        let get = |key: &str| {
            output
                .lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.trim().to_owned())
                .unwrap_or_default()
        };
        Self {
            os: get("os"),
            machine: get("machine"),
            kernel: get("kernel"),
            kvm: match get("kvm").as_str() {
                "usable" => Kvm::Usable,
                "denied" => Kvm::Denied,
                _ => Kvm::Missing,
            },
            free_bytes: get("free_kib").parse::<u64>().ok().map(|k| k.saturating_mul(KIB)),
            used_bytes: get("used_kib").parse::<u64>().ok().map(|k| k.saturating_mul(KIB)),
            total_bytes: get("total_kib")
                .parse::<u64>()
                .ok()
                .map(|k| k.saturating_mul(KIB)),
            systemd_user: get("systemd_user") == "yes",
            gocryptfs: get("gocryptfs") == "yes",
            linger: get("linger") == "yes",
            swap: get("swap") == "on",
            swap_wipe: get("swap") == "wipe",
            part: PartVersion::try_from(get("part")).ok(),
            boot_id: parse_boot_id(&get("boot_id")),
        }
    }

    pub fn arch(&self) -> Option<Arch> {
        Arch::from_uname(&self.machine)
    }

    /// Trimmed kernel release string (`uname -r`), or `None` when absent.
    pub fn kernel_version(&self) -> Option<String> {
        let trimmed = self.kernel.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// Parsed `(major, minor)` Linux kernel version from [`Self::kernel`].
    pub fn parsed_kernel_version(&self) -> Option<(u32, u32)> {
        parse_kernel_version(&self.kernel)
    }

    /// Whether this server supports custom ARM64 KVM `MIDR_EL1` identity (`Linux >= 6.15` on `arm64`).
    /// Standard LTS kernels (6.1 / 6.6 / 6.12) remain usable for neutral KVM isolation.
    pub fn supports_cpu_identity(&self) -> bool {
        self.os == "Linux"
            && self.kvm == Kvm::Usable
            && self.arch() == Some(Arch::Arm64)
            && self
                .parsed_kernel_version()
                .is_some_and(|ver| ver >= CPU_IDENTITY_MIN_KERNEL)
    }

    /// What keeps KVM microVMs from running there; empty: `MicroVm` works.
    pub fn problems(&self) -> Vec<ServerProblem> {
        let mut found = Vec::new();
        if self.os != "Linux" {
            found.push(ServerProblem::NotLinux);
        }
        if self.arch().is_none() {
            found.push(ServerProblem::Arch);
        }
        match self.kvm {
            Kvm::Usable => {}
            Kvm::Denied => found.push(ServerProblem::KvmDenied),
            Kvm::Missing => found.push(ServerProblem::NoKvm),
        }
        if !self.systemd_user {
            found.push(ServerProblem::NoSystemdUser);
        }
        let free = self.free_bytes.unwrap_or(0);
        if free < FREE_MIN_GIB * GIB {
            found.push(ServerProblem::LowDisk { free_gib: free / GIB });
        }
        if !self.linger {
            found.push(ServerProblem::NoLinger);
        }
        found
    }

    /// What keeps a `DirectHost` workspace from running on this VPS (no `/dev/kvm` needed).
    pub fn direct_problems(&self) -> Vec<ServerProblem> {
        let mut found = Vec::new();
        if self.os != "Linux" {
            found.push(ServerProblem::NotLinux);
        }
        if self.arch().is_none() {
            found.push(ServerProblem::Arch);
        }
        if !self.systemd_user {
            found.push(ServerProblem::NoSystemdUser);
        }
        let free = self.free_bytes.unwrap_or(0);
        if free < DIRECT_FREE_MIN_GIB * GIB {
            found.push(ServerProblem::LowDisk { free_gib: free / GIB });
        }
        if !self.linger {
            found.push(ServerProblem::NoLinger);
        }
        found
    }

    /// Preferred runtime mode for this server (`MicroVm` when `/dev/kvm` works,
    /// falling back to `DirectHost` on non-KVM Linux VPS).
    pub fn default_mode(&self) -> Option<ServerMode> {
        if self.problems().is_empty() {
            Some(ServerMode::MicroVm)
        } else if self.direct_problems().is_empty() {
            Some(ServerMode::DirectHost)
        } else {
            None
        }
    }

    /// Whether this server supports running profiles in `mode`.
    pub fn supports(&self, mode: ServerMode) -> bool {
        match mode {
            ServerMode::MicroVm => self.problems().is_empty(),
            ServerMode::DirectHost => self.direct_problems().is_empty(),
        }
    }

    /// The remote part may be installed: either `MicroVm` or `DirectHost` has
    /// nothing missing besides what the install itself fixes (`NoLinger`).
    pub fn installable(&self) -> bool {
        self.problems().into_iter().all(ServerProblem::install_fixes)
            || self
                .direct_problems()
                .into_iter()
                .all(ServerProblem::install_fixes)
    }

    /// Whether a server that has a part already can take another one of
    /// `part_bytes` (its tarball and what it unpacks to): an update is never
    /// held back by the room machines need, or a server short of it could
    /// neither update nor start.
    pub fn updatable(&self, part_bytes: u64) -> bool {
        self.part.is_some()
            && self.os == "Linux"
            && self.arch().is_some()
            && self.systemd_user
            && self.free_bytes.unwrap_or(0) >= part_bytes.saturating_mul(PART_ROOM)
    }
}

#[cfg(test)]
#[path = "server_health_tests.rs"]
mod tests;
