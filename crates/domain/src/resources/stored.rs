//! How a file holds [`Resources`]: the disk in either unit it was ever kept in.

use serde::Deserialize;

use super::{DEFAULT_DISK_MIB, MIB_PER_GIB, Resources};

/// What a file holds of [`Resources`]: the disk in either unit it was ever kept in.
#[derive(Deserialize)]
#[serde(default)]
pub(super) struct StoredResources {
    cores: u8,
    memory_mib: u32,
    disk_mib: Option<u32>,
    disk_gib: Option<u32>,
}

impl Default for StoredResources {
    fn default() -> Self {
        let now = Resources::default();
        Self {
            cores: now.cores,
            memory_mib: now.memory_mib,
            disk_mib: None,
            disk_gib: None,
        }
    }
}

impl From<StoredResources> for Resources {
    fn from(s: StoredResources) -> Self {
        let disk_mib = s
            .disk_mib
            .or_else(|| s.disk_gib.map(|gib| gib.saturating_mul(MIB_PER_GIB)))
            .unwrap_or(DEFAULT_DISK_MIB);
        Self {
            cores: s.cores,
            memory_mib: s.memory_mib,
            disk_mib,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u32 = MIB_PER_GIB;

    #[test]
    fn a_file_from_before_the_disk_was_in_mib_reads_it_in_gib_and_writes_mib() {
        let old: Resources = serde_json::from_str(r#"{"cores":2,"memory_mib":2048,"disk_gib":96}"#).unwrap();
        assert_eq!(old.disk_mib, 96 * GIB);
        assert_eq!((old.cores, old.memory_mib), (2, 2048));
        let written = serde_json::to_value(old).unwrap();
        assert_eq!(written["disk_mib"], 96 * GIB);
        assert!(written.get("disk_gib").is_none());
        // Both present: the newer field wins; none: the default.
        let both: Resources = serde_json::from_str(r#"{"disk_gib":8,"disk_mib":9000}"#).unwrap();
        assert_eq!(both.disk_mib, 9000);
        let none: Resources = serde_json::from_str("{}").unwrap();
        assert_eq!(none, Resources::default());
        assert_eq!(serde_json::from_value::<Resources>(written).unwrap(), old);
    }
}
