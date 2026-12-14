//! Per-tool CLI argument validation for allowlisted host build tools ([ADR 0030]).
//!
//! Arguments arrive over `vsock:7003` from an untrusted guest VM. Even inside an
//! offline Seatbelt sandbox, each allowlisted tool accepts flags that can bypass
//! `Script-Gated` policy (for example `cargo --config build.rustc=...`, `swift -e`,
//! `npm --script-shell=...`, or `xcodebuild CC=...`). This module enforces a strict
//! per-tool subcommand allowlist and flag denylist before execution.

use std::path::{Component, Path};

use crate::args_clippy::validate_clippy_tail;
use crate::args_mac::{validate_codesign_args, validate_common_args, validate_open_args};
use crate::args_node::validate_node_args;
pub(crate) use crate::args_swift::{SWIFT_VALUE_FLAGS, validate_swift_args};
use crate::args_xcode::validate_xcodebuild_args;
use crate::args_xcrun::validate_xcrun_args_restricted;
use crate::error::HostBuildError;
use crate::policy::path_enters_skipped_dir;
use crate::port::BuildTool;

/// Maximum number of arguments accepted per build request.
pub(crate) const MAX_ARGS: usize = 128;
/// Maximum byte length of a single build argument.
pub(crate) const MAX_ARG_BYTES: usize = 4096;

const CARGO_ALLOWED_SUBCOMMANDS: &[&str] = &["check", "build", "test", "clippy", "metadata"];
const CARGO_GLOBAL_BOOL_FLAGS: &[&str] = &[
    "-v",
    "-vv",
    "-vvv",
    "--verbose",
    "-q",
    "--quiet",
    "--locked",
    "--offline",
    "--frozen",
];
const CARGO_OPTIONAL_VALUE_FLAGS: &[&str] = &["--bin", "--example", "--test", "--bench"];
const CARGO_REQUIRED_VALUE_FLAGS: &[&str] = &[
    "-p",
    "--package",
    "--features",
    "-F",
    "--profile",
    "-j",
    "--jobs",
    "--color",
    "--message-format",
];
const CARGO_PATH_FLAGS: &[&str] = &["--manifest-path", "--target-dir", "--artifact-dir", "--out-dir"];

/// Validates `args` against the strict allowlist/denylist for `tool`.
pub fn validate_tool_args(tool: BuildTool, args: &[String]) -> Result<(), HostBuildError> {
    validate_common_args(args)?;

    match tool {
        BuildTool::Cargo => validate_cargo_args(args),
        BuildTool::Swift => validate_swift_args(args),
        BuildTool::Npm | BuildTool::Pnpm => validate_node_args(tool, args),
        BuildTool::Xcodebuild => validate_xcodebuild_args(args),
        BuildTool::Xcrun => validate_xcrun_args_restricted(args),
        BuildTool::Codesign => validate_codesign_args(args),
        BuildTool::Open => validate_open_args(args),
    }
}

fn validate_cargo_args(args: &[String]) -> Result<(), HostBuildError> {
    let mut subcommand: Option<&str> = None;
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            let tail = &args[i + 1..];
            if subcommand == Some("clippy") {
                validate_clippy_tail(tail)?;
            } else {
                for item in tail {
                    if contains_rustc_override(item) {
                        return Err(reject(item, "rustc override argument is forbidden"));
                    }
                }
            }
            break;
        }

        if subcommand.is_none() && arg.starts_with('+') {
            return Err(reject(arg, "cargo toolchain override is forbidden"));
        }

        if matches_flag(arg, "--config")
            || arg == "-Z"
            || arg.starts_with("-Z")
            || arg == "-C"
            || arg.starts_with("-C")
            || is_forbidden_cargo_short_cluster(arg)
            || matches_flag(arg, "--build-plan")
            || contains_rustc_override(arg)
        {
            return Err(reject(arg, "forbidden cargo configuration or unstable flag"));
        }

        if subcommand.is_none() && arg.starts_with('-') {
            if CARGO_GLOBAL_BOOL_FLAGS.contains(&arg.as_str()) {
                i += 1;
                continue;
            }
            if matches_flag(arg, "--color") {
                let val = extract_flag_value(args, i, "--color")?;
                if val.starts_with('-') {
                    return Err(reject(val, "cargo --color value must not start with '-'"));
                }
                i += if arg.contains('=') { 1 } else { 2 };
                continue;
            }
            return Err(reject(arg, "flag is not allowed before cargo subcommand"));
        }

        if matches_flag(arg, "--target") {
            let val = extract_flag_value(args, i, "--target")?;
            validate_cargo_target_triple(val)?;
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if let Some((flag, val)) = split_path_flag(args, i, CARGO_PATH_FLAGS)? {
            validate_snapshot_relative_path(val, flag)?;
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if !arg.starts_with('-') {
            if subcommand.is_none() {
                if !CARGO_ALLOWED_SUBCOMMANDS.contains(&arg.as_str()) {
                    return Err(reject(arg, "cargo subcommand is not on the allowlist"));
                }
                subcommand = Some(arg.as_str());
            }
            i += 1;
            continue;
        }

        if CARGO_OPTIONAL_VALUE_FLAGS.contains(&arg.as_str()) {
            if let Some(next) = args.get(i + 1)
                && !next.starts_with('-')
            {
                if contains_rustc_override(next) {
                    return Err(reject(next, "rustc override argument is forbidden"));
                }
                i += 2;
            } else {
                i += 1;
            }
        } else if CARGO_REQUIRED_VALUE_FLAGS.contains(&arg.as_str()) {
            let val = require_non_flag_value(args, i)?;
            if contains_rustc_override(val) {
                return Err(reject(val, "rustc override argument is forbidden"));
            }
            i += 2;
        } else {
            i += 1;
        }
    }

    if subcommand.is_none() {
        return Err(reject("", "cargo requires an allowlisted subcommand"));
    }
    Ok(())
}

fn is_forbidden_cargo_short_cluster(arg: &str) -> bool {
    if !arg.starts_with('-') || arg.starts_with("--") {
        return false;
    }
    if arg.starts_with("-p") || arg.starts_with("-F") || arg.starts_with("-j") {
        return false;
    }
    arg[1..].contains(['Z', 'C'])
}

fn validate_cargo_target_triple(val: &str) -> Result<(), HostBuildError> {
    if val.is_empty()
        || val.starts_with('-')
        || val.ends_with('-')
        || !val.contains('-')
        || !val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(reject(val, "cargo --target must be a valid target triple"));
    }
    Ok(())
}

pub(crate) fn require_non_flag_value(args: &[String], idx: usize) -> Result<&str, HostBuildError> {
    let flag = &args[idx];
    let val = args
        .get(idx + 1)
        .map(String::as_str)
        .ok_or_else(|| reject(flag, "flag requires a value"))?;
    if val.is_empty() || val.starts_with('-') {
        return Err(reject(val, "flag value must not be empty or start with '-'"));
    }
    Ok(val)
}

fn contains_rustc_override(arg: &str) -> bool {
    let upper = arg.to_ascii_uppercase();
    upper.starts_with("--RUSTC")
        || upper.contains("RUSTC_WRAPPER")
        || upper.contains("RUSTC_WORKSPACE_WRAPPER")
        || upper.contains("CARGO_BUILD_RUSTC")
        || upper.starts_with("RUSTC=")
}

pub(crate) fn matches_flag(arg: &str, flag: &str) -> bool {
    arg == flag || arg.strip_prefix(flag).is_some_and(|rest| rest.starts_with('='))
}

pub(crate) fn split_path_flag<'a>(
    args: &'a [String],
    idx: usize,
    flags: &[&'static str],
) -> Result<Option<(&'static str, &'a str)>, HostBuildError> {
    let arg = &args[idx];
    for &flag in flags {
        if matches_flag(arg, flag) {
            let val = extract_flag_value(args, idx, flag)?;
            return Ok(Some((flag, val)));
        }
    }
    Ok(None)
}

pub(crate) fn extract_flag_value<'a>(
    args: &'a [String],
    idx: usize,
    flag: &str,
) -> Result<&'a str, HostBuildError> {
    let arg = &args[idx];
    if let Some(rest) = arg.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
        if rest.is_empty() {
            return Err(reject(arg, "flag path value must not be empty"));
        }
        return Ok(rest);
    }
    args.get(idx + 1)
        .map(String::as_str)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| reject(arg, "flag requires a path argument"))
}

pub(crate) fn validate_snapshot_relative_path(raw: &str, flag: &str) -> Result<(), HostBuildError> {
    if raw.is_empty() || raw.starts_with('-') || raw.contains('\\') || raw.contains('\0') {
        return Err(reject(
            raw,
            "path flag must be a clean relative path inside snapshot",
        ));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(HostBuildError::InvalidArgument {
            arg: format!("{flag} {raw}"),
            reason: "absolute path is not allowed; path must stay inside snapshot",
        });
    }
    for comp in path.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(HostBuildError::InvalidArgument {
                arg: format!("{flag} {raw}"),
                reason: "path must not escape snapshot directory",
            });
        }
    }
    if path_enters_skipped_dir(raw) {
        return Err(HostBuildError::InvalidArgument {
            arg: format!("{flag} {raw}"),
            reason: "path must not enter skipped build/VCS or node_modules directory",
        });
    }
    Ok(())
}

pub(crate) fn reject(arg: &str, reason: &'static str) -> HostBuildError {
    HostBuildError::InvalidArgument {
        arg: arg.to_owned(),
        reason,
    }
}

#[cfg(test)]
#[path = "args_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "args_smuggling_tests.rs"]
mod smuggling_tests;
