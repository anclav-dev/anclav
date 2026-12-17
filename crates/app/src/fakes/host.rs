//! The host the services are tested against.

use anclav_domain::ResourceLimits;

use crate::ports::{HostFacts, HostInfo, HostValue};

#[derive(Debug)]
pub struct FakeHost;

impl HostInfo for FakeHost {
    fn limits(&self) -> ResourceLimits {
        ResourceLimits {
            max_cores: 8,
            max_memory_mib: 16384,
            comfortable_memory_mib: 12288,
            max_disk_mib: 2048 * 1024,
            comfortable_disk_mib: 1024 * 1024,
        }
    }
    fn login_name(&self) -> String {
        "alice".into()
    }
}

/// A host named «studio» whose person logs in as «alice».
impl HostFacts for FakeHost {
    fn markers(&self) -> Vec<(HostValue, String)> {
        vec![
            (HostValue::Name, "studio".into()),
            (HostValue::User, "alice".into()),
        ]
    }
    fn root_disk_bytes(&self) -> Option<u64> {
        None
    }
}
