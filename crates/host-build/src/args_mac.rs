//! Argument validation for macOS-native host bridge tools (`codesign`, `open`)
//! and Full-mode dispatch (`validate_full_tool_args`).

use crate::args::{
    MAX_ARG_BYTES, MAX_ARGS, SWIFT_VALUE_FLAGS, extract_flag_value, matches_flag, reject, split_path_flag,
    validate_snapshot_relative_path,
};
use crate::args_xcrun::{prepare_xcrun_restricted_args, validate_xcrun_args_full};
use crate::error::HostBuildError;
use crate::port::BuildTool;

/// Exact zero-argument flags permitted on `codesign` in Restricted mode.
const CODESIGN_ALLOWED_BOOL_FLAGS: &[&str] = &[
    "-f",
    "--force",
    "-v",
    "--verbose",
    "-vv",
    "-vvv",
    "-d",
    "--display",
    "--verify",
    "--deep",
    "--strict",
    "--no-strict",
    "--timestamp=none",
    "--all-architectures",
];

/// Exact value-taking flags (non-path) permitted on `codesign` in Restricted mode.
const CODESIGN_SAFE_VALUE_FLAGS: &[&str] = &[
    "-i",
    "--identifier",
    "--prefix",
    "-o",
    "--options",
    "--digest-algorithm",
    "--preserve-metadata",
];

const CODESIGN_PATH_FLAGS: &[&str] = &["--entitlements"];
const OPEN_ALLOWED_FLAGS: &[&str] = &["-n", "-W", "-g", "-F", "-j", "-R"];
const SWIFT_DISABLE_SANDBOX_FLAG: &str = "--disable-sandbox";

/// Prepares validated arguments for execution inside the outer offline Seatbelt
/// sandbox (`Restricted` mode). `SwiftPM` spawns a nested `sandbox-exec` during
/// `swift build` / `swift test` which macOS denies (`Operation not permitted`)
/// inside our outer Seatbelt profile, so `--disable-sandbox` is inserted right
/// after `build`/`test` when not already present.
pub(crate) fn prepare_restricted_args(tool: BuildTool, args: &[String]) -> Vec<String> {
    match tool {
        BuildTool::Swift => inject_swift_disable_sandbox(args),
        BuildTool::Xcrun => prepare_xcrun_restricted_args(args),
        BuildTool::Cargo
        | BuildTool::Npm
        | BuildTool::Pnpm
        | BuildTool::Xcodebuild
        | BuildTool::Codesign
        | BuildTool::Open => args.to_vec(),
    }
}

pub(crate) fn inject_swift_disable_sandbox(args: &[String]) -> Vec<String> {
    let mut i = 0;
    let mut sub_idx: Option<usize> = None;
    let mut has_disable = false;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }
        if matches_flag(arg, SWIFT_DISABLE_SANDBOX_FLAG) {
            has_disable = true;
            i += 1;
            continue;
        }
        if !arg.starts_with('-') {
            if sub_idx.is_none() {
                sub_idx = Some(i);
            }
            i += 1;
            continue;
        }
        if SWIFT_VALUE_FLAGS.contains(&arg.as_str()) && args.get(i + 1).is_some_and(|v| !v.starts_with('-')) {
            i += 2;
        } else {
            i += 1;
        }
    }

    let Some(idx) = sub_idx else {
        return args.to_vec();
    };
    if !matches!(args[idx].as_str(), "build" | "test") || has_disable {
        return args.to_vec();
    }
    let mut out = Vec::with_capacity(args.len() + 1);
    out.extend_from_slice(&args[..=idx]);
    out.push(SWIFT_DISABLE_SANDBOX_FLAG.to_owned());
    out.extend_from_slice(&args[idx + 1..]);
    out
}

/// Validates common argument invariants shared across Restricted and Full modes.
pub(crate) fn validate_common_args(args: &[String]) -> Result<(), HostBuildError> {
    if args.is_empty() {
        return Err(reject("", "build arguments must not be empty"));
    }
    if args.len() > MAX_ARGS {
        return Err(reject(
            &format!("{} args", args.len()),
            "too many build arguments",
        ));
    }
    for arg in args {
        if arg.len() > MAX_ARG_BYTES {
            return Err(reject(arg, "argument exceeds byte limit"));
        }
        if arg.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(reject(arg, "argument contains NUL or control characters"));
        }
    }
    Ok(())
}

/// Validates arguments for Full host bridge mode (`LocalFullMac`).
///
/// Enforces length, NUL, and control-character safety for all tools, strict target
/// containment for `open`, and Apple developer subtool allowlisting for `xcrun`.
pub fn validate_full_tool_args(tool: BuildTool, args: &[String]) -> Result<(), HostBuildError> {
    validate_common_args(args)?;
    match tool {
        BuildTool::Open => validate_open_args(args),
        BuildTool::Xcrun => validate_xcrun_args_full(args),
        BuildTool::Cargo
        | BuildTool::Swift
        | BuildTool::Xcodebuild
        | BuildTool::Codesign
        | BuildTool::Npm
        | BuildTool::Pnpm => Ok(()),
    }
}

/// Validates `codesign` arguments for Restricted (sandboxed) mode using a strict
/// option allowlist: keeps paths inside the project snapshot, blocks custom
/// keychains, short-flag clusters, `getopt_long` prefixes, and non-ad-hoc signing.
pub(crate) fn validate_codesign_args(args: &[String]) -> Result<(), HostBuildError> {
    let mut i = 0;
    let mut saw_target = false;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            for target in &args[i + 1..] {
                validate_snapshot_relative_path(target, "codesign")?;
                saw_target = true;
            }
            break;
        }
        if arg == "-s" || matches_flag(arg, "--sign") {
            let flag = if arg == "-s" { "-s" } else { "--sign" };
            let identity = extract_flag_value(args, i, flag)?;
            if identity != "-" {
                return Err(reject(
                    identity,
                    "only ad-hoc codesign identity '-' is allowed inside sandbox",
                ));
            }
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }
        if let Some((flag, val)) = split_path_flag(args, i, CODESIGN_PATH_FLAGS)? {
            validate_snapshot_relative_path(val, flag)?;
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }
        if let Some(flag) = CODESIGN_SAFE_VALUE_FLAGS.iter().find(|f| {
            if f.starts_with("--") {
                matches_flag(arg, f)
            } else {
                arg == *f
            }
        }) {
            let val = extract_flag_value(args, i, flag)?;
            if val.starts_with('-') {
                return Err(reject(val, "codesign option value must not start with '-'"));
            }
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }
        if CODESIGN_ALLOWED_BOOL_FLAGS.contains(&arg.as_str()) {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            return Err(reject(arg, "unsupported or forbidden codesign option"));
        }
        validate_snapshot_relative_path(arg, "codesign")?;
        saw_target = true;
        i += 1;
    }

    if !saw_target {
        return Err(reject("", "codesign requires a target path inside the project"));
    }
    Ok(())
}

/// Validates `open` arguments: allows only safe launch flags and clean relative paths
/// inside the project root (rejecting URLs/colons, absolute paths, `..`, and arbitrary apps).
pub(crate) fn validate_open_args(args: &[String]) -> Result<(), HostBuildError> {
    let mut saw_target = false;
    let mut after_sep = false;

    for arg in args {
        if !after_sep && arg == "--" {
            after_sep = true;
            continue;
        }
        if !after_sep && arg.starts_with('-') {
            if !OPEN_ALLOWED_FLAGS.contains(&arg.as_str()) {
                return Err(reject(arg, "forbidden open flag"));
            }
            continue;
        }
        if arg.contains(':') {
            return Err(reject(
                arg,
                "opening URLs or colon-containing paths is not allowed",
            ));
        }
        validate_snapshot_relative_path(arg, "open")?;
        saw_target = true;
    }

    if !saw_target {
        return Err(reject("", "open requires a target path inside the project"));
    }
    Ok(())
}
