//! `xcodebuild` CLI argument allowlist and build-setting validation.

use crate::args::{
    extract_flag_value, matches_flag, reject, require_non_flag_value, split_path_flag,
    validate_snapshot_relative_path,
};
use crate::error::HostBuildError;

const XCODE_ALLOWED_ARCHS: &[&str] = &["arm64", "arm64e", "x86_64", "armv7", "armv7s", "i386"];
const XCODE_ALLOWED_SWIFT_OPT: &[&str] = &["-Onone", "-O", "-Osize", "-Ounchecked"];
const XCODE_ALLOWED_GCC_OPT: &[&str] = &["0", "1", "2", "3", "s", "z", "fast"];

const XCODE_VALUE_FLAGS: &[&str] = &[
    "-scheme",
    "-target",
    "-configuration",
    "-sdk",
    "-arch",
    "-destination",
    "-jobs",
];

const XCODE_PATH_FLAGS: &[&str] = &[
    "-project",
    "-workspace",
    "-derivedDataPath",
    "-resultBundlePath",
    "-archivePath",
    "-exportPath",
    "-exportOptionsPlist",
    "-clonedSourcePackagesDirPath",
];

const XCODE_DENIED_FLAGS: &[&str] = &[
    "-allowProvisioningUpdates",
    "-allowProvisioningDeviceRegistration",
    "-authenticationKeyPath",
    "-exportArchive",
    "-exportNotarizedApp",
    "-skipPackagePluginValidation",
    "-skipMacroValidation",
    "-xctestrun",
    "-testProductsPath",
    "-packageCachePath",
    "-resultStreamPath",
    "-localizationPath",
    "-toolchain",
];

pub(crate) fn validate_xcodebuild_args(args: &[String]) -> Result<(), HostBuildError> {
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if XCODE_DENIED_FLAGS.iter().any(|f| matches_flag(arg, f)) {
            return Err(reject(
                arg,
                "forbidden xcodebuild provisioning, toolchain, or export flag",
            ));
        }

        if matches_flag(arg, "-xcconfig") {
            let val = extract_flag_value(args, i, "-xcconfig")?;
            validate_snapshot_relative_path(val, "-xcconfig")?;
            if !val.to_ascii_lowercase().ends_with(".xcconfig") {
                return Err(reject(val, "-xcconfig path must end with .xcconfig"));
            }
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if let Some((flag, val)) = split_path_flag(args, i, XCODE_PATH_FLAGS)? {
            validate_snapshot_relative_path(val, flag)?;
            i += if arg.contains('=') { 1 } else { 2 };
            continue;
        }

        if XCODE_VALUE_FLAGS.contains(&arg.as_str()) {
            let val = require_non_flag_value(args, i)?;
            validate_xcode_flag_value(arg, val)?;
            i += 2;
            continue;
        }

        if !arg.starts_with('-') && arg.contains('=') {
            validate_xcode_setting(arg)?;
        }

        i += 1;
    }
    Ok(())
}

fn validate_xcode_flag_value(flag: &str, val: &str) -> Result<(), HostBuildError> {
    if flag != "-destination" && val.contains('=') {
        return Err(reject(val, "xcodebuild flag value must not contain '='"));
    }
    match flag {
        "-sdk" if !is_valid_sdk_name(val) => {
            Err(reject(val, "xcodebuild -sdk must be a clean SDK identifier"))
        }
        "-arch" if !XCODE_ALLOWED_ARCHS.contains(&val) => {
            Err(reject(val, "xcodebuild -arch is not an allowlisted architecture"))
        }
        "-configuration" if !is_clean_identifier(val) => Err(reject(
            val,
            "xcodebuild -configuration must be a clean identifier",
        )),
        "-jobs" if !val.bytes().all(|b| b.is_ascii_digit()) => {
            Err(reject(val, "xcodebuild -jobs must be a positive integer"))
        }
        _ => Ok(()),
    }
}

fn validate_xcode_setting(arg: &str) -> Result<(), HostBuildError> {
    let Some((raw_key, raw_val)) = arg.split_once('=') else {
        return Ok(());
    };
    let key = raw_key.trim().to_ascii_uppercase();
    let val = raw_val.trim();
    match key.as_str() {
        "CODE_SIGN_IDENTITY" => {
            if val.is_empty() || val == "-" {
                Ok(())
            } else {
                Err(reject(
                    arg,
                    "only ad-hoc CODE_SIGN_IDENTITY=- is allowed inside sandbox",
                ))
            }
        }
        "SDKROOT" => {
            if is_valid_sdk_name(val) {
                Ok(())
            } else {
                Err(reject(
                    arg,
                    "SDKROOT must be a clean SDK name, not a path or flag",
                ))
            }
        }
        "SWIFT_OPTIMIZATION_LEVEL" => {
            if XCODE_ALLOWED_SWIFT_OPT.contains(&val) {
                Ok(())
            } else {
                Err(reject(arg, "SWIFT_OPTIMIZATION_LEVEL is not on the allowlist"))
            }
        }
        "GCC_OPTIMIZATION_LEVEL" => {
            if XCODE_ALLOWED_GCC_OPT.contains(&val) {
                Ok(())
            } else {
                Err(reject(arg, "GCC_OPTIMIZATION_LEVEL is not on the allowlist"))
            }
        }
        "ARCHS" => {
            let mut parts = val.split_whitespace();
            if parts.clone().next().is_some() && parts.all(|arch| XCODE_ALLOWED_ARCHS.contains(&arch)) {
                Ok(())
            } else {
                Err(reject(arg, "ARCHS must contain only allowlisted architectures"))
            }
        }
        "CONFIGURATION" => {
            if is_clean_identifier(val) {
                Ok(())
            } else {
                Err(reject(arg, "CONFIGURATION must be a clean identifier"))
            }
        }
        "ONLY_ACTIVE_ARCH"
        | "ENABLE_TESTABILITY"
        | "CODE_SIGNING_ALLOWED"
        | "CODE_SIGNING_REQUIRED"
        | "AD_HOC_CODE_SIGNING_ALLOWED" => {
            if matches!(val, "YES" | "NO") {
                Ok(())
            } else {
                Err(reject(arg, "boolean xcodebuild setting must be YES or NO"))
            }
        }
        "MACOSX_DEPLOYMENT_TARGET" => {
            if is_valid_deployment_target(val) {
                Ok(())
            } else {
                Err(reject(arg, "MACOSX_DEPLOYMENT_TARGET must be a numeric version"))
            }
        }
        _ => Err(reject(
            arg,
            "xcodebuild build setting override is not on the allowlist",
        )),
    }
}

fn is_valid_sdk_name(val: &str) -> bool {
    !val.is_empty()
        && !val.starts_with(['.', '-'])
        && !val.contains("..")
        && val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_clean_identifier(val: &str) -> bool {
    !val.is_empty()
        && !val.starts_with(['.', '-'])
        && val
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn is_valid_deployment_target(val: &str) -> bool {
    !val.is_empty()
        && !val.starts_with('.')
        && !val.ends_with('.')
        && !val.contains("..")
        && val.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}
