//! Unit tests for argument smuggling and skipped-directory path-flag bypasses (Round 2A).

use super::*;

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn cargo_blocks_value_flag_smuggling_and_custom_target_specs() {
    for ok in [
        &["check", "--bin", "app"][..],
        &["check", "--bin", "--release"],
        &["test", "--test", "--no-run"],
        &["build", "--target", "aarch64-apple-darwin"],
        &["build", "--target=x86_64-unknown-linux-gnu"],
        &["check", "-p", "my_crate", "--features", "std"],
        &["-q", "--locked", "--offline", "--color", "never", "check"],
        &["--color=always", "-vv", "build"],
    ] {
        let res = validate_tool_args(BuildTool::Cargo, &strs(ok));
        assert!(res.is_ok(), "expected allowed cargo args {ok:?}: {res:?}");
    }

    for bad in [
        &["check", "--bin", "--config=build.rustc=/bin/sh"][..],
        &["check", "--example", "--config", "build.rustc=/bin/sh"],
        &["check", "--test", "-Z", "unstable-options"],
        &["check", "--bench", "--rustc-wrapper=/bin/sh"],
        &["check", "-p", "--config=build.rustc=/bin/sh"],
        &["check", "--package", "-Zunstable-options"],
        &["check", "--features"],
        &["-qZ", "check"],
        &["check", "-qZ"],
        &["-vC", "/tmp", "check"],
        &["-vC", "check", "run"],
        &["check", "-vC"],
        &["--unknown", "check"],
        &["--color", "--config=build.rustc=/bin/sh", "check"],
        &["build", "--target", "custom.json"],
        &["build", "--target=targets/evil.json"],
        &["build", "--target", "../evil.json"],
        &["build", "--target", "--config=build.rustc=/bin/sh"],
        &["check", "--manifest-path", "--config=build.rustc=/bin/sh"],
        &["check", "--manifest-path", ".git/Cargo.toml"],
        &["check", "--manifest-path=.GIT/hooks/Cargo.toml"],
        &["check", "--manifest-path", "target/Cargo.toml"],
        &["check", "--manifest-path", ".build/Cargo.toml"],
        &["check", "--manifest-path", "DerivedData/Cargo.toml"],
        &["check", "--manifest-path", "pkg/node_modules/evil/Cargo.toml"],
        &["build", "--target-dir", "target"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Cargo, &strs(bad)).is_err(),
            "expected cargo rejection for {bad:?}"
        );
    }
}

#[test]
fn swift_blocks_value_flag_smuggling_sdk_flags_and_unlisted_package_subcommands() {
    for ok in [
        &["package", "describe"][..],
        &["package", "dump-package"],
        &["package", "show-dependencies"],
        &["package", "--package-path", "Packages/App", "describe"],
    ] {
        let res = validate_tool_args(BuildTool::Swift, &strs(ok));
        assert!(res.is_ok(), "expected allowed swift args {ok:?}: {res:?}");
    }

    for bad in [
        &["-Xfrontend", "build", "evil"][..],
        &["--package-path", "pkg", "build"],
        &["package", "--unknown", "describe"],
        &["build", "-c", "-Xswiftc", "-load-plugin-executable"],
        &["build", "--configuration", "--disable-sandbox"],
        &["build", "-j"],
        &["build", "-Xbuild-tools-swiftc", "-foo"],
        &["build", "--swift-sdk", "custom"],
        &["build", "--swift-sdk=custom"],
        &["build", "--experimental-swift-sdk", "custom"],
        &["build", "--pkg-config-path", "/tmp"],
        &["build", "--package-path", ".git/pkg"],
        &["build", "--package-path", ".build/pkg"],
        &["build", "--package-path", "web/node_modules/pkg"],
        &["package"][..],
        &["package", "clean"],
        &["package", "resolve"],
        &["package", "init"],
        &["package", "update"],
        &["package", "edit", "Foo"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Swift, &strs(bad)).is_err(),
            "expected swift rejection for {bad:?}"
        );
    }
}

#[test]
fn node_blocks_pnpm_config_dot_notation_and_escaping_workspace_paths() {
    validate_tool_args(BuildTool::Npm, &strs(&["-w", "packages/app", "run", "build"])).unwrap();
    validate_tool_args(
        BuildTool::Npm,
        &strs(&["--workspace=packages/app", "run", "build"]),
    )
    .unwrap();
    validate_tool_args(BuildTool::Npm, &strs(&["-s", "--if-present", "run", "build"])).unwrap();
    validate_tool_args(BuildTool::Pnpm, &strs(&["-w", "run", "build"])).unwrap();
    validate_tool_args(BuildTool::Pnpm, &strs(&["-r", "--silent", "test"])).unwrap();

    for tool in [BuildTool::Npm, BuildTool::Pnpm] {
        for bad in [
            &["--config.script-shell=/bin/sh", "run", "build"][..],
            &["run", "build", "--config.userconfig=/tmp/rc"],
            &["--workspace", "../outside", "run", "build"],
            &["--workspace=../outside", "run", "build"],
            &["--workspace", ".git", "run", "build"],
            &["--workspace", "a/node_modules/b", "run", "build"],
            &["-w=../outside", "run", "build"],
            &["-sC", "/tmp", "run", "build"],
            &["-wC", "/tmp", "run", "build"],
            &["run", "build", "-sC", "/tmp"],
        ] {
            assert!(
                validate_tool_args(tool, &strs(bad)).is_err(),
                "expected {tool:?} rejection for {bad:?}"
            );
        }
    }
    for bad_npm in [
        &["run", "build", "-w", "../outside"][..],
        &["run", "build", "-w", "target/pkg"],
        &["-w", "--script-shell=/bin/sh", "run", "build"],
        &["--tag", "run", "exec", "--", "id"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Npm, &strs(bad_npm)).is_err(),
            "expected npm rejection for {bad_npm:?}"
        );
    }
    for bad_pnpm in [
        &["-w", "exec", "id"][..],
        &["-w=packages/app", "run", "build"],
        &["--filter", "run", "exec", "id"],
        &["-w", "--config.script-shell=/bin/sh", "run", "build"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Pnpm, &strs(bad_pnpm)).is_err(),
            "expected pnpm rejection for {bad_pnpm:?}"
        );
    }
}

#[test]
fn xcodebuild_blocks_dangerous_flags_value_smuggling_and_setting_injection() {
    validate_tool_args(
        BuildTool::Xcodebuild,
        &strs(&[
            "-scheme",
            "App",
            "-sdk",
            "macosx15.2",
            "-arch",
            "arm64",
            "-jobs",
            "4",
            "SDKROOT=macosx",
            "SWIFT_OPTIMIZATION_LEVEL=-O",
            "GCC_OPTIMIZATION_LEVEL=2",
            "ARCHS=arm64 x86_64",
            "CONFIGURATION=Release",
            "MACOSX_DEPLOYMENT_TARGET=14.0",
            "build",
        ]),
    )
    .unwrap();

    for bad in [
        &["-scheme", "CC=/bin/sh", "build"][..],
        &["-scheme", "-allowProvisioningUpdates", "build"],
        &["-jobs"],
        &["-jobs", "4;id", "build"],
        &["-xctestrun", "Tests.xctestrun", "test-without-building"],
        &[
            "-testProductsPath",
            "Test.xctestproducts",
            "test-without-building",
        ],
        &["-packageCachePath", "/tmp/cache", "build"],
        &["-resultStreamPath", "/tmp/fifo", "build"],
        &["-localizationPath", "/tmp/loc", "build"],
        &["-toolchain", "evil", "build"],
        &["-project", ".git/App.xcodeproj", "build"],
        &["-workspace", "DerivedData/App.xcworkspace", "build"],
        &["-xcconfig", "node_modules/evil/a.xcconfig", "build"],
        &["SDKROOT=/tmp/fake.sdk", "build"],
        &["SDKROOT=../evil", "build"],
        &[
            "SWIFT_OPTIMIZATION_LEVEL=-Onone -Xfrontend -load-plugin-executable=/tmp/p",
            "build",
        ],
        &["GCC_OPTIMIZATION_LEVEL=0 -fplugin=/tmp/evil.so", "build"],
        &["ARCHS=arm64;id", "build"],
        &["CONFIGURATION=Release /tmp/x", "build"],
        &["ONLY_ACTIVE_ARCH=YES -flag", "build"],
        &["MACOSX_DEPLOYMENT_TARGET=14.0;id", "build"],
    ] {
        assert!(
            validate_tool_args(BuildTool::Xcodebuild, &strs(bad)).is_err(),
            "expected xcodebuild rejection for {bad:?}"
        );
    }
}
