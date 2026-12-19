//! The computer's tools run for a machine in a cage ([ADR 0030], [ADR 0037]).
//!
//! This crate contains the host-side building blocks for running the
//! computer's tools on behalf of a Linux guest without exposing host secrets,
//! host identity, or host network access:
//!
//! - [`discover`]: Looking through this computer for its tools, grouped into sets (ADR 0037).
//! - [`tools`]: Which programs the machine may run here: the computer's developer tools, by name.
//! - [`args`]: General argument rules that hold for any program (no paths outside the project).
//! - [`policy`]: `Script-Gated` classifier and deterministic SHA-256 [`TrustDigest`].
//! - [`seatbelt`]: Injection-safe offline macOS Seatbelt SBPL profile generator.
//! - [`redact`]: Longest-first, word-boundary-safe log and output privacy redactor.
//! - [`snapshot`]: Symlink/hardlink/special-file-checked APFS copy-on-write snapshots.
//! - [`port`] & [`runner`]: [`BuildRunner`] port and [`LocalSandboxedMac`] offline runner.
//! - [`linux_runner`]: [`LocalSandboxedLinux`], the same over bubblewrap and Landlock.
//! - [`cage`]: which cage this computer can give ([`detect_cage`]).
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

pub mod args;
mod bwrap;
pub mod cage;
mod cage_exec;
mod cargo_home;
pub mod discover;
mod discover_catalogue;
mod discover_macos;
mod discover_version;
pub mod env;
pub mod error;
pub mod full_runner;
mod linux_plan;
pub mod linux_runner;
pub mod policy;
mod policy_cargo;
mod policy_classify;
mod policy_hash;
pub mod port;
pub mod redact;
pub mod runner;
mod runner_drain;
mod runner_env;
mod runner_place;
mod runner_place_links;
mod runner_place_record;
mod runner_proc;
mod runner_run;
mod runner_tree;
pub mod seatbelt;
mod seatbelt_identity;
mod seatbelt_paths;
mod seatbelt_sysctl;
pub mod snapshot;
mod snapshot_copy;
pub mod tools;

pub use args::validate_args;
pub use bwrap::CageHelper;
pub use cage::{BWRAP_PATHS, Cage, detect_cage, find_bwrap};
pub use cage_exec::CAGE_EXEC_FLAG;
#[cfg(target_os = "linux")]
pub use cage_exec::landlock_exec_main;
pub use discover::{FoundTool, Probe, ToolKind, ToolSetId, custom_tool, discover, select_enabled_tools};
pub use env::{
    HostEnv, SCRATCH_BASE, build_tool_search_path, ensure_private_scratch_root, merged_tool_search_path,
    read_host_hostname,
};
pub use error::HostBuildError;
pub use full_runner::{FULL_MAX_OUTPUT_BYTES, LocalFullMac, LocalFullMacConfig};
pub use linux_plan::check_tool_root;
pub use linux_runner::{LocalSandboxedLinux, LocalSandboxedLinuxConfig};
pub use policy::{
    TrustBaseline, TrustDecision, TrustDigest, TrustSnapshot, evaluate_directory, evaluate_entries,
    is_build_script, normalize_relative_path,
};
pub use port::{BuildOutcome, BuildRequest, BuildRunner};
pub use redact::{LogRedactor, RedactConfig};
pub use runner::{LocalSandboxedMac, LocalSandboxedMacConfig};
pub use runner_place_record::{PLACE_RECORDS, sweep_stale_places};
pub use seatbelt::{SeatbeltConfig, generate_profile};
pub use snapshot::{ProjectSnapshot, create_snapshot, validate_no_symlink_escapes};
pub use tools::{DeveloperTools, Program};
