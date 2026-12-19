//! The Linux cage's second layer: inside bubblewrap the helper restricts itself
//! with Landlock and becomes the program. This test's own program is the
//! helper (as the VMM is in the app), so it runs without the test harness:
//! started with the helper's flag it is the helper, otherwise it runs the check.
//! Skipped where bubblewrap cannot make a cage; on a kernel without Landlock it
//! checks that the run still works and says so.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

#[cfg(target_os = "linux")]
fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    if args
        .peek()
        .is_some_and(|a| a == anclav_host_build::CAGE_EXEC_FLAG)
    {
        args.next();
        anclav_host_build::landlock_exec_main(args);
    }
    linux::landlock_restricts_what_bubblewrap_lets_through();
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    use anclav_host_build::{
        BuildRequest, BuildRunner, Cage, CageHelper, LocalSandboxedLinux, LocalSandboxedLinuxConfig,
        detect_cage, evaluate_directory,
    };
    use tempfile::TempDir;

    pub(super) fn landlock_restricts_what_bubblewrap_lets_through() {
        if detect_cage() != Cage::Bubblewrap {
            eprintln!(
                "bubblewrap cannot make a cage on this computer (missing or no user namespaces), skipped"
            );
            return;
        }
        let tmp = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let home = tmp.path().join("home/alice");
        let project = home.join("app");
        let sdk = tmp.path().join("sdk");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&sdk).unwrap();
        fs::write(sdk.join("lib.txt"), "SDK_READ").unwrap();
        fs::write(
            project.join("probe.sh"),
            "cat /run/cage/exec >/dev/null 2>&1 && echo HELPER_READ || echo HELPER_HIDDEN\n\
             ls / >/dev/null 2>&1 && echo ROOT_LISTED || echo ROOT_HIDDEN\n\
             cat /opt/tools/0/lib.txt; echo\n\
             echo ok > inside.txt && echo WROTE_PROJECT\n\
             echo ok > /tmp/t && echo WROTE_TMP\n",
        )
        .unwrap();

        let mut cfg = LocalSandboxedLinuxConfig::new(
            tmp.path().join("scratch"),
            fs::canonicalize(&home).unwrap(),
            "alice".into(),
            "alice-pc".into(),
        );
        cfg.helper = Some(CageHelper {
            exe: fs::canonicalize("/proc/self/exe").unwrap(),
            beside: Vec::new(),
        });
        let (snap, _) = evaluate_directory(&project, None).unwrap();
        let mut req = BuildRequest::new("app", &project, "sh", vec!["probe.sh".into()]);
        req.program_path = Some(PathBuf::from("/bin/sh"));
        req.read_roots = vec![fs::canonicalize(&sdk).unwrap()];
        req.approved_baseline = Some(snap.into_baseline());
        req.timeout = Duration::from_secs(60);
        let out = LocalSandboxedLinux::new(cfg).run(&req).unwrap();
        let got: Vec<&str> = out.redacted_stdout.lines().collect();

        assert_eq!(out.exit_code, 0, "{}", out.redacted_stderr);
        for want in ["SDK_READ", "WROTE_PROJECT", "WROTE_TMP"] {
            assert!(got.contains(&want), "{want} missing: {got:?}");
        }
        match out.landlock {
            Some(true) => {
                assert!(got.contains(&"HELPER_HIDDEN"), "{got:?}");
                assert!(got.contains(&"ROOT_HIDDEN"), "{got:?}");
                eprintln!("landlock held the run");
            }
            Some(false) => eprintln!("this kernel has no Landlock: bubblewrap alone held the run"),
            None => panic!("a Linux run always says whether Landlock held it"),
        }
    }
}
