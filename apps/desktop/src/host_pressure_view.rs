//! Wire view types returned by the `host_pressure` command.

use serde::Serialize;

/// Host pressure severity for a single resource dimension.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureLevel {
    #[default]
    None,
    Elevated,
    Severe,
}

/// Whose load presses on the processor or the memory: anclav's own machines,
/// other programs on this computer, or both in comparable parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureCause {
    Machines,
    Mixed,
    OtherPrograms,
}

/// What part of one whole resource (all logical cores, or all physical memory)
/// the running local machines take, and the cause that share points to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadShareView {
    pub cause: PressureCause,
    /// `0.0..=100.0` percent of this computer's whole resource.
    pub machines_percent: f64,
}

/// One running local machine contributing to current host pressure.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeavyMachineView {
    pub id: String,
    pub name: String,
    pub memory_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_percent: Option<f64>,
}

/// Unix-millisecond timestamps when each resource dimension entered `Severe`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SevereSinceView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<u64>,
}

/// Snapshot of current host resource pressure returned by `host_pressure`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostPressureView {
    pub memory: PressureLevel,
    pub cpu: PressureLevel,
    pub disk: PressureLevel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_free_bytes: Option<u64>,
    /// The machines' part of the processor load; present while `cpu` is not
    /// `None` and the machines' CPU use has been read at least once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_share: Option<LoadShareView>,
    /// The machines' part of the memory in use; present while `memory` is not `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_share: Option<LoadShareView>,
    pub heaviest_profiles: Vec<HeavyMachineView>,
    pub severe_since: SevereSinceView,
}
