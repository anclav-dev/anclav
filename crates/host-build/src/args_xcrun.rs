//! `xcrun` CLI argument validation for Restricted (sandboxed) and Full modes.
//!
//! - In **Restricted** mode, `xcrun` may run SDK query flags (`--show-sdk-*`),
//!   `--find <allowed_subtool>` (with no trailing arguments and never combined
//!   with `--run`), or invoke ONLY `swift`, `xcodebuild`, or `codesign` whose
//!   remaining arguments are recursively validated by that tool's Restricted
//!   validator.
//! - In **Full** mode, `xcrun` may additionally run allowlisted Apple developer
//!   subtools (`simctl`, `devicectl`, `swiftc`, `clang`, `metal`, etc.), while
//!   still blocking arbitrary shells/interpreters and malformed `--find` usage.

use crate::args::{extract_flag_value, matches_flag, reject, validate_swift_args};
use crate::args_mac::{validate_codesign_args, validate_common_args};
use crate::args_xcode::validate_xcodebuild_args;
use crate::error::HostBuildError;

const XCRUN_VALUE_FLAGS: &[&str] = &["--sdk", "-sdk", "--toolchain"];
const XCRUN_QUERY_FLAGS: &[&str] = &[
    "--show-sdk-path",
    "--show-sdk-version",
    "--show-sdk-build-version",
    "--show-sdk-platform-path",
    "--show-sdk-platform-version",
    "--version",
    "--help",
];
const XCRUN_ALLOWED_SUBTOOLS: &[&str] = &[
    "simctl",
    "devicectl",
    "swift",
    "swiftc",
    "swift-package",
    "xcodebuild",
    "xcode-select",
    "clang",
    "clang++",
    "ld",
    "ar",
    "lipo",
    "install_name_tool",
    "otool",
    "nm",
    "strip",
    "codesign",
    "actool",
    "ibtool",
    "momc",
    "mapc",
    "metal",
    "metallib",
    "plutil",
    "PlistBuddy",
    "xcresulttool",
    "xccov",
    "xctrace",
    "dsymutil",
    "atos",
    "symbols",
    "notarytool",
    "stapler",
    "agvtool",
    "sips",
    "iconutil",
    "tiffutil",
    "tapi",
    "sourcekit-lsp",
    "docc",
    "bitcode_strip",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XcrunMode {
    Restricted,
    Full,
}

/// Validates `xcrun` arguments for Restricted (offline sandbox) mode.
pub(crate) fn validate_xcrun_args_restricted(args: &[String]) -> Result<(), HostBuildError> {
    validate_xcrun_args(args, XcrunMode::Restricted)
}

/// Validates `xcrun` arguments for Full host bridge mode.
pub(crate) fn validate_xcrun_args_full(args: &[String]) -> Result<(), HostBuildError> {
    validate_xcrun_args(args, XcrunMode::Full)
}

/// Rewrites `xcrun [flags...] swift build|test ...` for Restricted Seatbelt
/// execution so `SwiftPM` does not spawn a nested `sandbox-exec`.
pub(crate) fn prepare_xcrun_restricted_args(args: &[String]) -> Vec<String> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if matches!(arg.as_str(), "-f" | "--find") {
            return args.to_vec();
        }
        if XCRUN_VALUE_FLAGS.iter().any(|f| matches_flag(arg, f)) {
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        if arg == "swift" {
            let mut out = Vec::with_capacity(args.len() + 1);
            out.extend_from_slice(&args[..=i]);
            out.extend(crate::args_mac::inject_swift_disable_sandbox(&args[i + 1..]));
            return out;
        }
        return args.to_vec();
    }
    args.to_vec()
}

fn validate_xcrun_args(args: &[String], mode: XcrunMode) -> Result<(), HostBuildError> {
    let mut i = 0;
    let mut saw_query_flag = false;
    let mut saw_find = false;
    let mut saw_run = false;

    while i < args.len() {
        let arg = &args[i];
        if XCRUN_QUERY_FLAGS.contains(&arg.as_str()) {
            saw_query_flag = true;
            i += 1;
            continue;
        }
        if matches!(arg.as_str(), "-f" | "--find") {
            if saw_run {
                return Err(reject(arg, "xcrun --find cannot be combined with --run"));
            }
            saw_find = true;
            i += 1;
            continue;
        }
        if matches!(arg.as_str(), "-r" | "--run") {
            if saw_find {
                return Err(reject(arg, "xcrun --run cannot be combined with --find"));
            }
            saw_run = true;
            i += 1;
            continue;
        }
        if let Some(flag) = XCRUN_VALUE_FLAGS.iter().find(|f| matches_flag(arg, f)) {
            if mode == XcrunMode::Restricted && *flag == "--toolchain" {
                return Err(reject(arg, "xcrun --toolchain is forbidden in Restricted mode"));
            }
            let val = extract_flag_value(args, i, flag)?;
            if val.starts_with('-') {
                return Err(reject(val, "xcrun flag value must not start with '-'"));
            }
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }
        if matches!(
            arg.as_str(),
            "-v" | "--verbose" | "-l" | "--log" | "-n" | "--no-cache" | "-k" | "--kill-cache"
        ) {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            return Err(reject(arg, "unsupported xcrun option"));
        }

        // First non-flag token is the subtool name.
        if saw_find {
            validate_xcrun_subtool_name(arg)?;
            if i + 1 != args.len() {
                return Err(reject(
                    &args[i + 1],
                    "unexpected trailing arguments after xcrun --find subtool",
                ));
            }
            return Ok(());
        }

        return match mode {
            XcrunMode::Full => {
                validate_xcrun_subtool_name(arg)?;
                Ok(())
            }
            XcrunMode::Restricted => validate_restricted_subtool(arg, &args[i + 1..]),
        };
    }

    if saw_find {
        return Err(reject("", "xcrun --find requires an allowlisted subtool"));
    }
    if saw_query_flag && !saw_run {
        Ok(())
    } else {
        Err(reject("", "xcrun requires an allowlisted subtool or query flag"))
    }
}

fn validate_xcrun_subtool_name(name: &str) -> Result<(), HostBuildError> {
    if name.contains(['/', '\\']) || !XCRUN_ALLOWED_SUBTOOLS.contains(&name) {
        return Err(reject(name, "xcrun subtool is not on the allowlist"));
    }
    Ok(())
}

fn validate_restricted_subtool(subtool: &str, tail: &[String]) -> Result<(), HostBuildError> {
    match subtool {
        "swift" => {
            validate_common_args(tail)?;
            validate_swift_args(tail)
        }
        "xcodebuild" => {
            validate_common_args(tail)?;
            validate_xcodebuild_args(tail)
        }
        "codesign" => {
            validate_common_args(tail)?;
            validate_codesign_args(tail)
        }
        other => Err(reject(
            other,
            "xcrun subtool is not allowed in Restricted mode (only swift, xcodebuild, codesign)",
        )),
    }
}
