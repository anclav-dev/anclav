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
    /// Changes the profile's events as they are kept now and keeps the result,
    /// while no other thread or process changes them (the app records what it
    /// sees while the command line records the person's start), so no event
    /// is lost to another's write. A profile deleted meanwhile gets nothing
    /// back, its folder included.
    fn update(&self, id: &ProfileId, change: &mut dyn FnMut(&mut Vec<MachineEvent>)) -> PortResult<()>;
}
