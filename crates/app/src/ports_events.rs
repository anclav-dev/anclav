//! Where a profile's events are kept (ADR 0026).

use anclav_domain::{MachineEvent, ProfileId};

use crate::ports::PortResult;

/// A profile's events, oldest first, as one small file the adapter replaces
/// whole; and the clock they are stamped with.
pub trait EventLog {
    /// Seconds since the Unix epoch.
    fn now(&self) -> u64;
    /// Nothing for a profile with no events yet (or none any more).
    fn read(&self, id: &ProfileId) -> PortResult<Vec<MachineEvent>>;
    fn write(&self, id: &ProfileId, events: &[MachineEvent]) -> PortResult<()>;
}
