//! Unit tests for the sandboxed runner's read-only roots and environment.

use super::*;
use tempfile::TempDir;

#[test]
fn unstaged_builds_read_nothing_of_the_cargo_or_rustup_homes() {
    let tmp = TempDir::new().unwrap();
    let cargo_home = tmp.path().join("cargo");
    let rustup_home = tmp.path().join("rustup");
    fs::create_dir_all(cargo_home.join("registry")).unwrap();
    fs::create_dir_all(&rustup_home).unwrap();
    let mut cfg = LocalSandboxedMacConfig::new(
        tmp.path().join("scratch"),
        tmp.path().join("home"),
        "alice".into(),
        "host".into(),
    );
    cfg.cargo_home_readonly = Some(cargo_home.clone());
    cfg.rustup_home_readonly = Some(rustup_home.clone());

    let none = ToolchainLinks::default();
    let cargo_roots = collect_readonly_roots(&cfg, &none);
    assert!(
        cargo_roots
            .iter()
            .all(|r| !r.starts_with(canonicalize_if_exists(&rustup_home))),
        "nothing of the person's rustup home but its toolchains, once staged"
    );
    assert!(
        cargo_roots
            .iter()
            .all(|r| !r.starts_with(canonicalize_if_exists(&cargo_home))),
        "nothing of the person's cargo home but proxies"
    );
    assert!(cargo_roots.is_empty(), "nothing staged, nothing extra");
}

#[test]
fn xcode_is_read_whole_and_the_command_line_tools_as_they_are() {
    use crate::runner_env::developer_root;
    assert_eq!(
        developer_root(Path::new("/Applications/Xcode-beta.app/Contents/Developer")),
        PathBuf::from("/Applications/Xcode-beta.app")
    );
    assert_eq!(
        developer_root(Path::new("/Library/Developer/CommandLineTools")),
        PathBuf::from("/Library/Developer/CommandLineTools")
    );
}

#[test]
fn the_sdk_is_found_in_xcode_and_in_the_command_line_tools() {
    use crate::runner_env::macos_sdk;
    let tmp = TempDir::new().unwrap();
    let clt = tmp.path().join("clt");
    fs::create_dir_all(clt.join("SDKs/MacOSX99.sdk")).unwrap();
    std::os::unix::fs::symlink("MacOSX99.sdk", clt.join("SDKs/MacOSX.sdk")).unwrap();
    let xcode = tmp.path().join("Xcode.app/Contents/Developer");
    fs::create_dir_all(xcode.join("Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk")).unwrap();
    let real = |p: PathBuf| fs::canonicalize(p).unwrap();
    assert_eq!(macos_sdk(&clt), Some(real(clt.join("SDKs/MacOSX99.sdk"))));
    assert_eq!(
        macos_sdk(&xcode),
        Some(real(
            xcode.join("Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk")
        ))
    );
    assert_eq!(macos_sdk(tmp.path()), None);
}

#[test]
fn path_keeps_only_folders_a_build_may_start_programs_from() {
    use crate::runner_env::runnable_path;
    let roots = [PathBuf::from("/Library/Developer/CommandLineTools")];
    let own = Path::new("/private/tmp/scratch/work");
    let path = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:relative:\
                /Library/Developer/CommandLineTools/usr/bin:/private/tmp/scratch/work/toolchain/bin:/Users/alice/bin";
    assert_eq!(
        runnable_path(path, &roots, &[own]),
        "/usr/bin:/bin:/Library/Developer/CommandLineTools/usr/bin:/private/tmp/scratch/work/toolchain/bin"
    );
}
