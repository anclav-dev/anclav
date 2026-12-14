//! The person's fonts as `MachineDisks` hands them (ADR 0013).

use std::path::PathBuf;

/// The fonts a Windows or macOS persona shows, from the person's own, as a
/// read-only disk every profile of that system shares (ADR 0013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontDisk {
    pub path: PathBuf,
    /// The family names its fonts hold.
    pub families: Vec<String>,
}
