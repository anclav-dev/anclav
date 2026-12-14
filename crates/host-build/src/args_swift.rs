//! `swift` CLI argument allowlist and path validation for Restricted mode.

use crate::args::{
    extract_flag_value, matches_flag, reject, split_path_flag, validate_snapshot_relative_path,
};
use crate::error::HostBuildError;

const SWIFT_ALLOWED_SUBCOMMANDS: &[&str] = &["build", "test", "package"];
const SWIFT_PACKAGE_ALLOWED_SUBCOMMANDS: &[&str] = &["describe", "dump-package", "show-dependencies"];
const SWIFT_PACKAGE_PRE_BOOL_FLAGS: &[&str] = &[
    "-v",
    "--verbose",
    "--very-verbose",
    "--vv",
    "-q",
    "--quiet",
    "--disable-automatic-resolution",
    "--only-use-versions-from-resolved-file",
    "--skip-update",
];
pub(crate) const SWIFT_VALUE_FLAGS: &[&str] = &[
    "-c",
    "--configuration",
    "--product",
    "--target",
    "--filter",
    "--package-path",
    "--scratch-path",
    "--build-path",
    "--cache-path",
    "--config-path",
    "--security-path",
    "--triple",
    "--arch",
    "-j",
    "--jobs",
];
const SWIFT_PATH_FLAGS: &[&str] = &[
    "--package-path",
    "--scratch-path",
    "--build-path",
    "--cache-path",
    "--config-path",
    "--security-path",
];
const SWIFT_DENIED_FLAGS: &[&str] = &[
    "-e",
    "--allow-writing-to-directory",
    "--allow-writing-to-package-directory",
    "--disable-sandbox",
    "--allow-network-connections",
    "--toolset",
    "--swift-sdk",
    "--experimental-swift-sdk",
    "--swift-sdks-path",
    "--pkg-config-path",
    "-Xswiftc",
    "-Xcc",
    "-Xcxx",
    "-Xlinker",
    "-Xmanifest",
    "-Xbuild-tools-swiftc",
];

pub(crate) fn validate_swift_args(args: &[String]) -> Result<(), HostBuildError> {
    if let [only] = args
        && matches!(only.as_str(), "--version" | "-version")
    {
        return Ok(());
    }

    let Some(first) = args.first() else {
        return Err(reject("", "swift requires an allowlisted subcommand"));
    };
    if !SWIFT_ALLOWED_SUBCOMMANDS.contains(&first.as_str()) {
        return Err(reject(
            first,
            "swift subcommand must be first and on the allowlist",
        ));
    }

    let subcommand = first.as_str();
    let mut pkg_subcommand: Option<&str> = None;
    let mut i = 1;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            break;
        }

        if SWIFT_DENIED_FLAGS.iter().any(|f| matches_flag(arg, f)) || arg.starts_with("-e") {
            return Err(reject(arg, "forbidden swift execution or sandbox flag"));
        }
        if arg.to_ascii_lowercase().ends_with(".swift") {
            return Err(reject(arg, "direct .swift script execution is forbidden"));
        }

        if let Some((flag, val)) = split_path_flag(args, i, SWIFT_PATH_FLAGS)? {
            validate_snapshot_relative_path(val, flag)?;
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if !arg.starts_with('-') {
            if subcommand == "package" && pkg_subcommand.is_none() {
                if !SWIFT_PACKAGE_ALLOWED_SUBCOMMANDS.contains(&arg.as_str()) {
                    return Err(reject(arg, "swift package subcommand is not on the allowlist"));
                }
                pkg_subcommand = Some(arg.as_str());
            }
            i += 1;
            continue;
        }

        if let Some(flag) = SWIFT_VALUE_FLAGS.iter().find(|f| matches_flag(arg, f)) {
            let val = extract_flag_value(args, i, flag)?;
            if val.starts_with('-') {
                return Err(reject(val, "swift flag value must not start with '-'"));
            }
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if subcommand == "package"
            && pkg_subcommand.is_none()
            && !SWIFT_PACKAGE_PRE_BOOL_FLAGS.contains(&arg.as_str())
        {
            return Err(reject(arg, "unsupported flag before swift package subcommand"));
        }

        i += 1;
    }

    if subcommand == "package" && pkg_subcommand.is_none() {
        return Err(reject("", "swift package requires an allowlisted subcommand"));
    }
    Ok(())
}
