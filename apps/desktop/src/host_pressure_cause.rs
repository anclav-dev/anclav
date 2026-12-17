//! Whose load it is: anclav's own machines or the rest of this computer.
//!
//! A pressure level alone says the computer is struggling, not why. While the
//! processor or the memory is under pressure, the running local machines'
//! share of the whole resource tells the person whether stopping a machine
//! helps at all.
//!
//! Why a share of the whole resource is the right measure:
//! - CPU pressure means the processor is saturated (macOS / Linux without PSI:
//!   1-minute load of at least 1.5 runnable threads per core; Linux PSI: at
//!   least 25 % of the last minute stalled), so the machines' share of all
//!   logical cores approximates their part of the busy processor.
//! - Memory pressure means physical memory is nearly full (macOS
//!   `kern.memorystatus_vm_pressure_level`, Linux `MemAvailable` / PSI), so the
//!   machines' footprint share of physical memory approximates their part of
//!   the memory in use.
//!
//! Hysteresis: the machines' CPU share is averaged over one poll interval
//! (about 15 s, `UsageMeter` deltas) while the load average spans a minute, so
//! a busy machine's share wobbles by several points between polls; each
//! boundary has a separate enter and stay value so the message never flips
//! back and forth on such jitter. Memory moves slowly, so its gaps are smaller.

use super::band;
use super::view::{LoadShareView, PressureCause, PressureLevel};

/// The machines' share boundaries, in percent of the whole resource.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CauseBands {
    /// `(enter, stay)`: at or above `enter` the machines are the main cause;
    /// once they are, they stay so while at or above `stay`.
    machines: (f64, f64),
    /// `(enter, stay)`: below `enter` other programs are the cause; once they
    /// are, they stay so while below `stay`.
    others: (f64, f64),
}

/// Processor: the machines are the main cause when they take at least half of
/// all cores (the larger part of a saturated processor); other programs when
/// stopping every machine would free less than about a sixth of it.
pub(crate) const CPU_CAUSE: CauseBands = CauseBands {
    machines: (50.0, 40.0),
    others: (15.0, 20.0),
};

/// Memory: the system and its own services usually hold a quarter to a third
/// of physical memory, so machines holding 40 % are its largest single holder;
/// below 15 % stopping them all frees too little to end the pressure.
pub(crate) const MEMORY_CAUSE: CauseBands = CauseBands {
    machines: (40.0, 32.0),
    others: (15.0, 20.0),
};

impl CauseBands {
    /// The next share view for one resource at `level`, given the previous one.
    ///
    /// Calm resets it, so each pressure episode starts fresh; an unknown share
    /// (a machine whose CPU use has not been read twice yet) keeps the last
    /// known view instead of guessing.
    pub(crate) fn track(
        self,
        level: PressureLevel,
        prev: Option<LoadShareView>,
        share: Option<f64>,
    ) -> Option<LoadShareView> {
        if level == PressureLevel::None {
            return None;
        }
        let Some(share) = share.filter(|s| s.is_finite()).map(|s| s.clamp(0.0, 100.0)) else {
            return prev;
        };
        let prev_cause = prev.map(|p| p.cause);
        let machines_min = band(
            prev_cause == Some(PressureCause::Machines),
            self.machines.1,
            self.machines.0,
        );
        let others_max = band(
            prev_cause == Some(PressureCause::OtherPrograms),
            self.others.1,
            self.others.0,
        );
        let cause = if share >= machines_min {
            PressureCause::Machines
        } else if share < others_max {
            PressureCause::OtherPrograms
        } else {
            PressureCause::Mixed
        };
        Some(LoadShareView {
            cause,
            machines_percent: share,
        })
    }
}

/// The level a resource weighs with when ranking the machines worth stopping:
/// none when other programs carry its load, since stopping a machine does not
/// relieve it.
pub(crate) fn ranking_level(level: PressureLevel, share: Option<LoadShareView>) -> PressureLevel {
    if share.is_some_and(|s| s.cause == PressureCause::OtherPrograms) {
        PressureLevel::None
    } else {
        level
    }
}

#[cfg(test)]
#[path = "host_pressure_cause_tests.rs"]
mod tests;
