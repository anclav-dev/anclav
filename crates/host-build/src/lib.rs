//! Sandboxed macOS host build bridge engine ([ADR 0030]).
//!
//! This crate contains the Phase 1 host-side building blocks for running macOS
//! builds on behalf of a Linux guest without exposing host secrets, host
//! identity, or host network access:
//!
//! - [`args`]: Strict per-`BuildTool` CLI argument allowlist/denylist validation.
//! - [`policy`]: `Script-Gated` classifier and deterministic SHA-256 [`TrustDigest`].
//! - [`seatbelt`]: Injection-safe offline macOS Seatbelt SBPL profile generator.
//! - [`redact`]: Longest-first, word-boundary-safe log and output privacy redactor.
//! - [`snapshot`]: Symlink/hardlink/special-file-checked APFS copy-on-write snapshots.
//! - [`port`] & [`runner`]: [`BuildRunner`] port and [`LocalSandboxedMac`] offline runner.
//!
//! [ADR 0030]: ../../docs/adr/0030-host-build-bridge.md

pub mod args;
mod args_clippy;
mod args_mac;
mod args_node;
mod args_swift;
mod args_xcode;
mod args_xcrun;
pub mod env;
pub mod error;
pub mod full_runner;
pub mod policy;
mod policy_cargo;
mod policy_classify;
mod policy_hash;
pub mod port;
pub mod redact;
pub mod runner;
mod runner_proc;
pub mod seatbelt;
mod seatbelt_paths;
pub mod snapshot;
mod snapshot_copy;

pub use args::validate_tool_args;
pub use args_mac::validate_full_tool_args;
pub use env::{HostEnv, build_tool_search_path, ensure_private_scratch_root, read_host_hostname};
pub use error::HostBuildError;
pub use full_runner::{FULL_MAX_OUTPUT_BYTES, LocalFullMac, LocalFullMacConfig};
pub use policy::{
    TrustBaseline, TrustDecision, TrustDigest, TrustSnapshot, evaluate_directory, evaluate_entries,
    is_build_script, normalize_relative_path,
};
pub use port::{BuildOutcome, BuildRequest, BuildRunner, BuildTool};
pub use redact::{LogRedactor, RedactConfig};
pub use runner::{LocalSandboxedMac, LocalSandboxedMacConfig};
pub use seatbelt::{SeatbeltConfig, generate_profile};
pub use snapshot::{ProjectSnapshot, create_snapshot, validate_no_symlink_escapes};
