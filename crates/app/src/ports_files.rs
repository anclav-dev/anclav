//! Files of this computer that a transfer of the machine's files reads or
//! writes (ADR 0017).

use std::io::Read;
use std::path::Path;

use super::PortResult;

pub trait HostFiles {
    /// A new file at `at`, a place the person chose: written beside it and put
    /// there by [`HostFile::keep`]; dropped before that, nothing is left.
    fn create(&self, at: &Path) -> PortResult<Box<dyn HostFile>>;
    /// A regular file the person chose to upload: its size and its bytes.
    fn open(&self, at: &Path) -> PortResult<(u64, Box<dyn Read + Send>)>;
}

/// A download as it arrives.
pub trait HostFile: Send {
    fn write(&mut self, bytes: &[u8]) -> PortResult<()>;
    /// Complete: put in its place, marked as downloaded from the internet.
    fn keep(self: Box<Self>) -> PortResult<()>;
}
