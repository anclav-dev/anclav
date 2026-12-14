//! Unit tests for per-tool CLI argument validation.

use super::*;

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn cargo_allows_safe_subcommands_and_relative_paths() {
    for args in [
        &["check", "--workspace"][..],
        &["build", "--release", "--target-dir", "target-mac"],
        &["test", "-p", "demo", "--", "--nocapture"],
        &[
            "clippy",
            "--all-targets",
            "--",
            "-D",
            "warnings",
            "-W",
            "clippy::pedantic",
            "--cap-lints=warn",
            "-Adead_code",
        ],
        &[
            "metadata",
            "--format-version",
            "1",
            "--manifest-path",
            "sub/Cargo.toml",
        ],
    ] {
        let res = validate_tool_args(BuildTool::Cargo, &strs(args));
        assert!(res.is_ok(), "expected allowed cargo args {args:?}: {res:?}");
    }
}

#[test]
fn cargo_rejects_config_unstable_and_escaping_paths() {
    for bad in [
        &["run"][..],
        &["install", "evil"],
        &["+nightly", "build"],
        &["build", "--config", "build.rustc='/bin/sh'"],
        &["build", "--config=build.rustc=/bin/sh"],
        &["build", "-Z", "unstable-options"],
        &["build", "-Zunstable-options"],
        &["build", "--manifest-path", "/etc/Cargo.toml"],
        &["build", "--manifest-path=../other/Cargo.toml"],
        &["build", "--target-dir", "/tmp/outside"],
        &["build", "--target-dir=../../outside"],
        &["check", "--rustc-wrapper=/bin/sh"],
        &["-C", "/tmp", "build"],
        &["clippy", "--", "-C", "linker=/bin/sh"],
        &["clippy", "--", "--codegen=linker=/bin/sh"],
        &["clippy", "--", "-Z", "unstable-options"],
        &["clippy", "--", "--emit=asm"],
        &["clippy", "--", "-o", "/tmp/out"],
        &["clippy", "--", "--out-dir", "/tmp"],
        &["clippy", "--", "@evil.rsp"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Cargo, &strs(bad)).is_err(),
            "expected cargo rejection for {bad:?}"
        );
    }
}

#[test]
fn swift_allows_build_test_package_and_rejects_escape_flags() {
    validate_tool_args(BuildTool::Swift, &strs(&["--version"])).unwrap();
    validate_tool_args(BuildTool::Swift, &strs(&["-version"])).unwrap();
    validate_tool_args(BuildTool::Swift, &strs(&["build", "-c", "release"])).unwrap();
    validate_tool_args(BuildTool::Swift, &strs(&["test", "--filter", "Unit"])).unwrap();
    validate_tool_args(BuildTool::Swift, &strs(&["package", "describe"])).unwrap();

    for bad in [
        &["-e", "print(1)"][..],
        &["--version", "-e", "print(1)"],
        &["-version", "-e", "print(1)"],
        &["--version", "--extra"],
        &["main.swift"],
        &["run"],
        &["build", "--disable-sandbox"],
        &["package", "--allow-writing-to-package-directory", "clean"],
        &["package", "--allow-writing-to-directory", "/tmp", "clean"],
        &["package", "--allow-writing-to-directory=/tmp", "clean"],
        &["package", "plugin", "evil"],
        &["build", "--package-path", "../escape"],
        &["build", "-Xswiftc", "-load-plugin-executable"],
        &["build", "-Xmanifest", "-foo"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Swift, &strs(bad)).is_err(),
            "expected swift rejection for {bad:?}"
        );
    }
}

#[test]
fn npm_and_pnpm_enforce_subcommands_and_reject_shell_or_config_flags() {
    for tool in [BuildTool::Npm, BuildTool::Pnpm] {
        validate_tool_args(tool, &strs(&["run", "build"])).unwrap();
        validate_tool_args(tool, &strs(&["test"])).unwrap();
        validate_tool_args(tool, &strs(&["ci"])).unwrap();

        for bad in [
            &["exec", "sh"][..],
            &["x", "evil"],
            &["dlx", "evil"],
            &["install"],
            &["run", "build", "--script-shell", "/bin/sh"],
            &["run", "build", "--script-shell=/bin/sh"],
            &["run", "build", "--userconfig", "/tmp/rc"],
            &["run", "build", "--globalconfig=/tmp/rc"],
            &["run", "build", "--prefix", "/tmp"],
            &["-C", "/tmp", "run", "build"],
            &["--dir", "/tmp", "run", "build"],
            &["--pnpmfile=src/evil.js", "run", "build"],
            &["--onload-script=/tmp/evil.js", "run", "build"],
            &["--rc-file=/tmp/rc", "run", "build"],
        ] {
            assert!(
                validate_tool_args(tool, &strs(bad)).is_err(),
                "expected {tool:?} rejection for {bad:?}"
            );
        }
    }
}

#[test]
fn xcodebuild_blocks_compiler_overrides_and_escaping_xcconfig() {
    validate_tool_args(BuildTool::Xcodebuild, &strs(&["-version"])).unwrap();
    validate_tool_args(
        BuildTool::Xcodebuild,
        &strs(&[
            "-scheme",
            "MyApp",
            "-configuration",
            "Release",
            "-xcconfig",
            "Config/Release.xcconfig",
            "CODE_SIGN_IDENTITY=-",
            "ONLY_ACTIVE_ARCH=YES",
            "build",
        ]),
    )
    .unwrap();

    for bad in [
        &["CC=/bin/sh", "build"][..],
        &["CXX=/bin/sh", "build"],
        &["LD=/bin/sh", "build"],
        &["SWIFT_EXEC=/tmp/evil", "build"],
        &["OTHER_CFLAGS=-Xclang", "build"],
        &["SHELL=/bin/bash", "build"],
        &["PATH=/tmp", "build"],
        &["CODE_SIGN_IDENTITY=Developer ID Application", "build"],
        &["-xcconfig", "/tmp/evil.xcconfig", "build"],
        &["-xcconfig", "../escape.xcconfig", "build"],
        &["-xcconfig", "Config/not_config.txt", "build"],
        &["-derivedDataPath", "/tmp/dd", "build"],
        &["-allowProvisioningUpdates", "build"],
        &["-skipMacroValidation", "build"],
        &["-skipPackagePluginValidation", "build"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Xcodebuild, &strs(bad)).is_err(),
            "expected xcodebuild rejection for {bad:?}"
        );
    }
}

#[test]
fn xcodebuild_allows_destination_flag_with_equals() {
    validate_tool_args(
        BuildTool::Xcodebuild,
        &strs(&[
            "-scheme",
            "MyApp",
            "-destination",
            "platform=iOS Simulator,name=iPhone 16",
            "build",
        ]),
    )
    .unwrap();
}

#[test]
fn xcrun_restricted_and_full_validation_blocks_all_bypasses() {
    use crate::args_mac::validate_full_tool_args;

    // Control chars and NUL rejected across all tools.
    assert!(validate_tool_args(BuildTool::Swift, &strs(&["build\n"])).is_err());
    assert!(validate_tool_args(BuildTool::Cargo, &strs(&["check\x1b"])).is_err());
    assert!(validate_tool_args(BuildTool::Cargo, &strs(&["check\0"])).is_err());

    // Restricted xcrun: allows SDK queries, strict --find, and recursively validated swift/xcodebuild/codesign.
    for ok in [
        &["--show-sdk-path"][..],
        &["--sdk", "iphonesimulator", "--show-sdk-path"],
        &["--find", "metal"],
        &["--find", "--sdk", "macosx", "simctl"],
        &["swift", "build", "-c", "release"],
        &["xcodebuild", "-scheme", "MyApp", "build"],
        &["codesign", "-s", "-", "--force", "build/MyApp.app"],
    ] {
        validate_tool_args(BuildTool::Xcrun, &strs(ok)).unwrap();
    }

    // Restricted xcrun: rejects unvalidated subtools, recursive bypasses, and malformed --find.
    for bad in [
        &["sh", "-c", "id"][..],
        &["osascript", "-e", "beep"],
        &["/bin/sh"],
        &["--find", "bash"],
        &["--find=/bin/sh", "simctl"],
        &["--find", "simctl", "--run"],
        &["--run", "--find", "simctl"],
        &["-f"],
        &["--sdk", "macosx"],
        &["swift", "-e", "print(1)"],
        &["xcodebuild", "CC=/bin/sh", "build"],
        &["codesign", "--keychain", "/tmp/k", "-s", "-", "build/MyApp.app"],
        &["clang", "-o", "/tmp/x", "a.c"],
        &["swiftc", "main.swift"],
        &["PlistBuddy", "-c", "Print", "Info.plist"],
        &["simctl", "list", "devices"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Xcrun, &strs(bad)).is_err(),
            "expected restricted xcrun rejection for {bad:?}"
        );
    }

    // Full xcrun: allows simctl / swiftc / clang and --find --sdk macosx simctl, still blocks shells & bad --find.
    for ok in [
        &["simctl", "list", "devices"][..],
        &["swiftc", "--version"],
        &["--find", "--sdk", "macosx", "simctl"],
    ] {
        validate_full_tool_args(BuildTool::Xcrun, &strs(ok)).unwrap();
    }
    for bad in [
        &["sh", "-c", "id"][..],
        &["--find=/bin/sh", "simctl"],
        &["--find", "simctl", "--run"],
        &["-f"],
    ] {
        assert!(
            validate_full_tool_args(BuildTool::Xcrun, &strs(bad)).is_err(),
            "expected full xcrun rejection for {bad:?}"
        );
    }
}

#[test]
fn codesign_and_open_reject_clusters_prefixes_path_flags_and_url_schemes() {
    // codesign (Restricted)
    for ok in [
        &["-s", "-", "--force", "build/MyApp.app"][..],
        &["--verify", "--deep", "build/MyApp.app"],
        &["-d", "-vv", "build/MyApp.app"],
        &["-s", "-", "--entitlements", "App.entitlements", "build/MyApp.app"],
    ] {
        validate_tool_args(BuildTool::Codesign, &strs(ok)).unwrap();
    }
    for bad in [
        &["-s", "Developer ID Application", "build/MyApp.app"][..],
        &["-fs", "Developer ID", "build/MyApp.app"],
        &["-sDeveloper ID", "build/MyApp.app"],
        &["--keychain", "/tmp/k", "-s", "-", "build/MyApp.app"],
        &["--keychai", "/tmp/k", "build/MyApp.app"],
        &["--sig", "Developer ID", "build/MyApp.app"],
        &["--file-list", "/tmp/out", "build/MyApp.app"],
        &["--extract-certificates", "/tmp/certs", "build/MyApp.app"],
        &["-r", "designated => always", "build/MyApp.app"],
        &["-s", "-", "../escape.app"],
        &["-s", "-", "/Applications/Safari.app"],
        &["--verify"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Codesign, &strs(bad)).is_err(),
            "expected codesign rejection for {bad:?}"
        );
    }

    // open
    for ok in [
        &["build/MyApp.app"][..],
        &["-n", "-W", "build/MyApp.app"],
        &["--", "build/MyApp.app"],
    ] {
        validate_tool_args(BuildTool::Open, &strs(ok)).unwrap();
    }
    for bad in [
        &["../Outside.app"][..],
        &["/Applications/Safari.app"],
        &["https://example.com"],
        &["file:///etc/passwd"],
        &["MAILTO:a@b"],
        &["tel:123"],
        &["javascript:alert(1)"],
        &["facetime:user@example.com"],
        &["-a", "Terminal", "build/MyApp.app"],
        &["-n"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Open, &strs(bad)).is_err(),
            "expected open rejection for {bad:?}"
        );
    }
}

#[test]
fn restricted_swift_build_and_test_inject_disable_sandbox_once() {
    use crate::args_mac::prepare_restricted_args;

    assert_eq!(
        prepare_restricted_args(BuildTool::Swift, &strs(&["build", "-c", "release"])),
        strs(&["build", "--disable-sandbox", "-c", "release"])
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Swift, &strs(&["test", "--filter", "Unit"])),
        strs(&["test", "--disable-sandbox", "--filter", "Unit"])
    );
    assert_eq!(
        prepare_restricted_args(
            BuildTool::Swift,
            &strs(&["--package-path", "pkg", "build", "-c", "debug"])
        ),
        strs(&[
            "--package-path",
            "pkg",
            "build",
            "--disable-sandbox",
            "-c",
            "debug"
        ])
    );
    assert_eq!(
        prepare_restricted_args(
            BuildTool::Swift,
            &strs(&["build", "--disable-sandbox", "-c", "release"])
        ),
        strs(&["build", "--disable-sandbox", "-c", "release"]),
        "must not add duplicate --disable-sandbox"
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Swift, &strs(&["--version"])),
        strs(&["--version"])
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Swift, &strs(&["package", "describe"])),
        strs(&["package", "describe"])
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Cargo, &strs(&["build", "--release"])),
        strs(&["build", "--release"])
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Npm, &strs(&["test"])),
        strs(&["test"])
    );
    assert_eq!(
        prepare_restricted_args(
            BuildTool::Xcrun,
            &strs(&["--sdk", "macosx", "swift", "test", "--filter", "Smoke"])
        ),
        strs(&[
            "--sdk",
            "macosx",
            "swift",
            "test",
            "--disable-sandbox",
            "--filter",
            "Smoke"
        ])
    );
    assert_eq!(
        prepare_restricted_args(BuildTool::Xcrun, &strs(&["--find", "swift"])),
        strs(&["--find", "swift"])
    );
}
