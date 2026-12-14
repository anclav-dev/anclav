//! What the host really gives a profile's machine: its cores, memory and disk.
//! These are limits, not a persona: the guest sees them as they are, and so does
//! everything it runs (the browser reports the cores). Everything the machine
//! says about itself that is made up lives in [`crate::Device`].

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod stored;

/// A GiB in MiB: what an older profile's `disk_gib` is read with.
const MIB_PER_GIB: u32 = 1024;

const MIN_MEMORY_MIB: u32 = 512;
const MIN_DISK_MIB: u32 = 8 * MIB_PER_GIB;

const DEFAULT_CORES: u8 = 4;
const DEFAULT_MEMORY_MIB: u32 = 4096;
const DEFAULT_DISK_MIB: u32 = 64 * MIB_PER_GIB;

/// Clean core defaults offered by [`Resources::recommended`], capped at 8 so
/// several virtual machines coexist comfortably on one host.
const RECOMMENDED_CORE_STEPS: [u8; 5] = [1, 2, 4, 6, 8];
/// Clean memory defaults in GiB offered by [`Resources::recommended`].
const RECOMMENDED_MEMORY_GIB: [u32; 8] = [1, 2, 3, 4, 6, 8, 12, 16];
/// Clean sparse disk defaults in GiB offered by [`Resources::recommended`].
const RECOMMENDED_DISK_GIB: [u32; 5] = [16, 32, 64, 128, 256];
/// Share of a volume's free space considered comfortable for sparse disks.
const FREE_DISK_MARGIN_PERCENT: u64 = 90;
const BYTES_PER_MIB: u64 = 1024 * 1024;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ResourceError {
    #[error("cores must be between 1 and {max}")]
    Cores { max: u8 },
    #[error("memory must be between {min} and {max} MiB")]
    Memory { min: u32, max: u32 },
    #[error("disk must be between {min} and {max} MiB")]
    Disk { min: u32, max: u32 },
}

/// The machine's cores, memory and disk, memory and disk in whole MiB. Missing
/// fields read as the defaults; a file from before the disk was kept in MiB
/// (`disk_gib`) is read in GiB and written back as `disk_mib`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "stored::StoredResources")]
pub struct Resources {
    pub cores: u8,
    pub memory_mib: u32,
    pub disk_mib: u32,
}

impl Default for Resources {
    fn default() -> Self {
        Self {
            cores: DEFAULT_CORES,
            memory_mib: DEFAULT_MEMORY_MIB,
            disk_mib: DEFAULT_DISK_MIB,
        }
    }
}

/// What the host can give one machine: all of its cores and memory, and a disk
/// as large as the volume holding the machines' data, are accepted.
/// `comfortable_memory_mib` is the share of memory the host can give without
/// slowing down; `comfortable_disk_mib` is the free space of the volume less a
/// margin (a disk is sparse, so only what the machine writes is taken). A
/// larger value is allowed, with a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    pub max_cores: u8,
    pub max_memory_mib: u32,
    pub comfortable_memory_mib: u32,
    pub max_disk_mib: u32,
    pub comfortable_disk_mib: u32,
}

/// What a valid size still costs the host: said to the person, never refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceWarning {
    /// More memory than the host can give without slowing down.
    MemoryAboveComfortable { comfortable_mib: u32 },
    /// Every core of the host: the machine may take the whole processor.
    AllCores,
    /// A disk larger than the host has free: a machine that fills it runs the
    /// host out of space.
    DiskAboveFree { free_mib: u32 },
}

impl std::fmt::Display for ResourceWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MemoryAboveComfortable { comfortable_mib } => write!(
                f,
                "more memory than this computer can give without slowing down (up to {comfortable_mib} MiB is comfortable)"
            ),
            Self::AllCores => f.write_str("the machine may take this computer's whole processor"),
            Self::DiskAboveFree { free_mib } => write!(
                f,
                "more disk than this computer has free (about {free_mib} MiB): if the machine fills it, the space runs out"
            ),
        }
    }
}

/// The sizes a machine may take, as a person chooses them: what the host can
/// give, and for a profile whose disk exists, no smaller disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizeRange {
    pub max_cores: u8,
    pub min_memory_mib: u32,
    pub max_memory_mib: u32,
    pub comfortable_memory_mib: u32,
    pub min_disk_mib: u32,
    pub comfortable_disk_mib: u32,
    pub max_disk_mib: u32,
}

impl SizeRange {
    /// Hardware-aware default resources derived from this range.
    #[must_use]
    pub fn recommended(self) -> Resources {
        Resources::recommended(ResourceLimits {
            max_cores: self.max_cores,
            max_memory_mib: self.max_memory_mib,
            comfortable_memory_mib: self.comfortable_memory_mib,
            max_disk_mib: self.max_disk_mib,
            comfortable_disk_mib: self.comfortable_disk_mib,
        })
    }
}

impl ResourceLimits {
    /// Every size [`Resources::validate`] accepts on this host.
    pub fn sizes(self) -> SizeRange {
        SizeRange {
            max_cores: self.max_cores,
            min_memory_mib: MIN_MEMORY_MIB,
            max_memory_mib: self.max_memory_mib,
            comfortable_memory_mib: self.comfortable_memory_mib,
            min_disk_mib: MIN_DISK_MIB,
            comfortable_disk_mib: self.comfortable_disk_mib,
            max_disk_mib: self.max_disk_mib.max(MIN_DISK_MIB),
        }
    }

    /// Caps comfortable free disk to 90% of `free_bytes` (for a remote server
    /// whose probed free space is smaller than this computer's).
    #[must_use]
    pub fn capping_free_disk_bytes(self, free_bytes: u64) -> Self {
        let free_mib = free_bytes / BYTES_PER_MIB;
        let comfortable =
            u32::try_from(free_mib.saturating_mul(FREE_DISK_MARGIN_PERCENT) / 100).unwrap_or(u32::MAX);
        Self {
            comfortable_disk_mib: self.comfortable_disk_mib.min(comfortable),
            ..self
        }
    }
}

impl ResourceLimits {
    /// Whether this much memory is more than the host gives comfortably.
    pub fn memory_above_comfortable(self, memory_mib: u32) -> bool {
        memory_mib > self.comfortable_memory_mib
    }

    /// Whether this disk is larger than the host has free (less a margin).
    pub fn disk_above_free(self, disk_mib: u32) -> bool {
        disk_mib > self.comfortable_disk_mib
    }

    /// These limits for a disk that exists already: it stays valid at its
    /// own size even if the volume is smaller now (an edit of the cores must
    /// not be refused for it).
    #[must_use]
    pub fn keeping_disk(self, disk_mib: u32) -> Self {
        Self {
            max_disk_mib: self.max_disk_mib.max(disk_mib),
            ..self
        }
    }

    /// Whether this many cores are all of the host's.
    pub fn is_all_cores(self, cores: u8) -> bool {
        cores >= self.max_cores
    }
}

impl Resources {
    /// Hardware-aware default resources for a new machine on a host with
    /// `limits`: balanced so multiple VMs coexist smoothly and no resource
    /// warning triggers by default whenever the host has comfortable headroom.
    #[must_use]
    pub fn recommended(limits: ResourceLimits) -> Self {
        Self {
            cores: recommended_cores(limits),
            memory_mib: recommended_memory_mib(limits),
            disk_mib: recommended_disk_mib(limits),
        }
    }

    /// What these (valid) sizes cost the host, to tell the person.
    pub fn warnings(&self, limits: ResourceLimits) -> Vec<ResourceWarning> {
        let mut found = Vec::new();
        if limits.memory_above_comfortable(self.memory_mib) {
            found.push(ResourceWarning::MemoryAboveComfortable {
                comfortable_mib: limits.comfortable_memory_mib,
            });
        }
        if limits.is_all_cores(self.cores) {
            found.push(ResourceWarning::AllCores);
        }
        if limits.disk_above_free(self.disk_mib) {
            found.push(ResourceWarning::DiskAboveFree {
                free_mib: limits.comfortable_disk_mib,
            });
        }
        found
    }

    /// These sizes, brought within what the host can give (a new profile's
    /// defaults on a smaller host).
    #[must_use]
    pub fn within(self, limits: ResourceLimits) -> Self {
        Self {
            cores: self.cores.clamp(1, limits.max_cores.max(1)),
            memory_mib: self
                .memory_mib
                .clamp(MIN_MEMORY_MIB, limits.max_memory_mib.max(MIN_MEMORY_MIB)),
            disk_mib: self
                .disk_mib
                .clamp(MIN_DISK_MIB, limits.max_disk_mib.max(MIN_DISK_MIB)),
        }
    }

    /// Checks the sizes against what the host can give.
    pub fn validate(&self, limits: ResourceLimits) -> Result<(), ResourceError> {
        if self.cores == 0 || self.cores > limits.max_cores {
            return Err(ResourceError::Cores {
                max: limits.max_cores,
            });
        }
        if !(MIN_MEMORY_MIB..=limits.max_memory_mib).contains(&self.memory_mib) {
            return Err(ResourceError::Memory {
                min: MIN_MEMORY_MIB,
                max: limits.max_memory_mib,
            });
        }
        let max_disk = limits.max_disk_mib.max(MIN_DISK_MIB);
        if !(MIN_DISK_MIB..=max_disk).contains(&self.disk_mib) {
            return Err(ResourceError::Disk {
                min: MIN_DISK_MIB,
                max: max_disk,
            });
        }
        Ok(())
    }
}

fn recommended_cores(limits: ResourceLimits) -> u8 {
    let max_cores = limits.max_cores.max(1);
    let safe_max = if max_cores > 1 { max_cores - 1 } else { 1 };
    let floor = if max_cores >= 4 { 2 } else { 1 };
    let target = (max_cores / 2).max(floor).min(safe_max);
    RECOMMENDED_CORE_STEPS
        .into_iter()
        .rev()
        .find(|&step| step <= target)
        .unwrap_or(1)
}

fn recommended_memory_mib(limits: ResourceLimits) -> u32 {
    let max_mem = limits.max_memory_mib.max(MIN_MEMORY_MIB);
    let safe_mem = limits.comfortable_memory_mib.min(max_mem);
    let target = (max_mem / 4).min(safe_mem);
    if let Some(gib) = RECOMMENDED_MEMORY_GIB
        .into_iter()
        .rev()
        .find(|&gib| gib * MIB_PER_GIB <= target)
    {
        return gib * MIB_PER_GIB;
    }
    if MIB_PER_GIB <= safe_mem {
        MIB_PER_GIB
    } else {
        safe_mem.clamp(MIN_MEMORY_MIB, max_mem)
    }
}

fn recommended_disk_mib(limits: ResourceLimits) -> u32 {
    let max_disk = limits.max_disk_mib.max(MIN_DISK_MIB);
    let safe_disk = limits.comfortable_disk_mib.min(max_disk);
    if safe_disk < MIN_DISK_MIB {
        return MIN_DISK_MIB;
    }
    let target = safe_disk / 2;
    if let Some(gib) = RECOMMENDED_DISK_GIB
        .into_iter()
        .rev()
        .find(|&gib| gib * MIB_PER_GIB <= target)
    {
        return gib * MIB_PER_GIB;
    }
    let smallest = RECOMMENDED_DISK_GIB[0] * MIB_PER_GIB;
    if smallest <= safe_disk {
        smallest
    } else {
        ((safe_disk / MIB_PER_GIB) * MIB_PER_GIB).max(MIN_DISK_MIB)
    }
}

#[cfg(test)]
mod tests;
