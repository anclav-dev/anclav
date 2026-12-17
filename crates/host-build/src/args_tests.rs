#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn ok(list: &[&str]) -> bool {
    validate_args(&args(list), None).is_ok()
}

#[test]
fn ordinary_build_arguments_of_any_program_pass() {
    assert!(ok(&["build", "--target", "aarch64-apple-darwin", "--release"]));
    assert!(ok(&["-scheme", "App", "-configuration", "Release", "build"]));
    assert!(ok(&[
        "-target",
        "arm64-apple-macos14",
        "-o",
        "build/app",
        "main.c"
    ]));
    assert!(ok(&["-Wl,-rpath,@executable_path/../Frameworks"]));
    assert!(ok(&["--sign", "-", "build/App.app"]));
    assert!(ok(&["log", "main..HEAD", "https://example.org/a/../b"]));
    assert!(ok(&["-o", "/dev/null", "--out=/dev/null"]));
    assert!(
        ok(&["-é/x"]),
        "not a joined short option when the third byte splits a character"
    );
    assert!(ok(&[]), "a program may take no arguments");
}

#[test]
fn absolute_and_home_paths_are_refused_wherever_they_hide() {
    for bad in [
        "/Users/me/.ssh/id_ed25519",
        "~/.aws/credentials",
        "--manifest-path=/tmp/x/Cargo.toml",
        "CC=/bin/sh",
        "-I/usr/local/include",
        "-Wl,-rpath,/opt/lib",
        "@/etc/args",
        "-xcconfig=~/x.xcconfig",
        "\\server\\share",
    ] {
        assert!(!ok(&[bad]), "{bad}");
    }
}

#[test]
fn climbing_above_the_project_is_refused_but_staying_inside_is_fine() {
    assert!(!ok(&["../other/Cargo.toml"]));
    assert!(!ok(&["--out-dir=src/../../x"]));
    assert!(ok(&["src/../build/out"]));
    let cwd = Path::new("crates/core");
    assert!(validate_args(&args(&["../../Cargo.toml"]), Some(cwd)).is_ok());
    assert!(validate_args(&args(&["../../../x"]), Some(cwd)).is_err());
}

#[test]
fn size_and_control_characters_are_bounded() {
    assert!(!ok(&["a\nb"]));
    assert!(!ok(&["a\0b"]));
    assert!(!ok(&["x".repeat(MAX_ARG_BYTES + 1).as_str()]));
    let many = vec!["a".to_owned(); MAX_ARGS + 1];
    assert!(validate_args(&many, None).is_err());
}

#[test]
fn paths_inside_shell_and_code_strings_and_option_lists_are_refused() {
    for bad in [
        "ls /opt/homebrew",
        "cat ~/.ssh/id_ed25519; echo done",
        "import os; open(\"/etc/hosts\")",
        "build.rustc-wrapper=\"/bin/sh\"",
        "core.sshCommand='ssh -i /x'",
        "-Wl,-L/opt/x",
        "-Wl,-L../../x",
        "x=$(cat /etc/passwd)",
        "a `ls /` b",
    ] {
        assert!(!ok(&["-c", bad]), "{bad}");
    }
    assert!(
        ok(&["-c", "make -j4 && ./build/app --flag=value"]),
        "paths inside the project pass"
    );
    assert!(ok(&["-DNAME=\"App\"", "-DVERSION=1.2"]));
}

#[test]
fn the_climb_rule_counts_real_levels_once_the_folder_is_resolved() {
    // Before the folder is known only what never depends on it is checked.
    assert!(validate_args_before_cwd(&args(&["../../x"])).is_ok());
    assert!(validate_args_before_cwd(&args(&["/x"])).is_err());
    // A link `d -> .` makes `d/d/d` the project root itself: zero levels deep.
    assert!(validate_args(&args(&["../x"]), Some(Path::new(""))).is_err());
}
