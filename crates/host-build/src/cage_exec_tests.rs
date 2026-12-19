//! The Landlock helper's arguments, on every host.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

fn os(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

#[test]
fn the_rules_and_program_go_through_unchanged() {
    let read = vec![PathBuf::from("/usr"), PathBuf::from("/opt/tools")];
    let write = vec![PathBuf::from("/work/app"), PathBuf::from("/tmp")];
    let mut argv = helper_argv(&read, &write);
    assert_eq!(argv[0], CAGE_EXEC_FLAG);
    // The program's own arguments look like the helper's: they stay the program's.
    argv.extend(os(&["/usr/bin/make", "--ro", "/", "--", "all"]));
    let parsed = parse_helper_args(argv.into_iter().skip(1)).unwrap();
    assert_eq!(
        parsed,
        HelperArgs {
            read,
            write,
            program: "/usr/bin/make".into(),
            args: os(&["--ro", "/", "--", "all"]),
        }
    );
}

#[test]
fn wrong_helper_arguments_are_refused() {
    for words in [
        &["--ro", "/usr"][..],
        &["--ro", "/usr", "--"],
        &["--ro", "usr", "--", "/bin/true"],
        &["--rw"],
        &["--other", "/x", "--", "/bin/true"],
        &[],
    ] {
        assert!(parse_helper_args(os(words)).is_err(), "{words:?} was taken");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_kernel_answer_about_landlock_is_the_same_twice() {
    // Restricting a throwaway thread never restricts the caller.
    let first = landlock_available();
    assert_eq!(first, landlock_available());
    assert!(std::fs::read_dir("/").is_ok(), "the caller is not restricted");
}
