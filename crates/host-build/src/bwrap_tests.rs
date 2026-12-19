//! What one caged run's bubblewrap command line holds, on every host.

#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use super::*;

const REAL_HOME: &str = "/home/alice";

fn plan() -> BwrapPlan {
    BwrapPlan {
        system: vec![
            SystemEntry::Dir("/usr".into()),
            SystemEntry::Link {
                path: "/bin".into(),
                target: "usr/bin".into(),
            },
            SystemEntry::Dir("/lib64".into()),
        ],
        etc: vec![Bind {
            host: "/srv/run/w/b1/etc/passwd".into(),
            cage: "/etc/passwd".into(),
        }],
        project: Bind {
            host: "/srv/run/w/b1/work/app".into(),
            cage: "/work/app".into(),
        },
        home: "/srv/run/w/b1/home".into(),
        tmp: "/srv/run/w/b1/tmp".into(),
        read_only: vec![Bind {
            host: format!("{REAL_HOME}/sdk").into(),
            cage: "/opt/tools/0".into(),
        }],
        helper: None,
        env: vec![("HOME".into(), "/home/user".into())],
        cwd: "/work/app/src".into(),
        program: "/opt/tools/0/bin/tool".into(),
        args: vec!["--ro-bind".into(), "/".into(), "build".into()],
    }
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter().map(|a| a.to_string_lossy().into_owned()).collect()
}

/// Every `(how, host, cage)` mount of the command line, before the program.
fn mounts(args: &[String]) -> Vec<(String, String, String)> {
    let end = args.iter().position(|a| a == "--chdir").unwrap();
    args[..end]
        .windows(3)
        .filter(|w| w[0] == "--bind" || w[0] == "--ro-bind")
        .map(|w| (w[0].clone(), w[1].clone(), w[2].clone()))
        .collect()
}

#[test]
fn a_run_is_offline_tied_to_the_runner_and_named_neutrally() {
    let a = strings(&bwrap_args(&plan()).unwrap());
    for word in [
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--clearenv",
    ] {
        assert!(a.iter().any(|x| x == word), "{word} missing: {a:?}");
    }
    assert!(
        !a.iter().any(|x| x == "--share-net"),
        "the network stays unshared"
    );
    let host = a.iter().position(|x| x == "--hostname").unwrap();
    assert_eq!(a[host + 1], "localhost");
    let caps = a.iter().position(|x| x == "--cap-drop").unwrap();
    assert_eq!(a[caps + 1], "ALL");
}

#[test]
fn nothing_is_bound_at_or_under_the_real_home_and_tools_are_read_only() {
    let a = strings(&bwrap_args(&plan()).unwrap());
    for (how, host, cage) in mounts(&a) {
        assert!(!cage.starts_with(REAL_HOME), "{cage} is the real home's path");
        if host.starts_with(REAL_HOME) {
            assert_eq!(how, "--ro-bind", "{host} must be read-only");
            assert!(cage.starts_with("/opt/tools/"), "{cage} is not neutral");
        }
    }
    let project = mounts(&a)
        .into_iter()
        .find(|(_, _, cage)| cage == "/work/app")
        .unwrap();
    assert_eq!(project.0, "--bind", "the project copy is writable");
    for (cage, host) in [
        ("/home/user", "/srv/run/w/b1/home"),
        ("/tmp", "/srv/run/w/b1/tmp"),
    ] {
        assert!(mounts(&a).contains(&("--bind".into(), host.into(), cage.into())));
    }
}

#[test]
fn the_root_is_made_read_only_after_every_mount() {
    let a = strings(&bwrap_args(&plan()).unwrap());
    let remount = a.iter().position(|x| x == "--remount-ro").unwrap();
    assert_eq!(a[remount + 1], "/");
    let chdir = a.iter().position(|x| x == "--chdir").unwrap();
    let last_mount = a[..chdir]
        .iter()
        .rposition(|x| x == "--bind" || x == "--ro-bind" || x == "--symlink")
        .unwrap();
    assert!(remount > last_mount && remount < chdir);
}

#[test]
fn the_program_and_its_arguments_come_last_and_untouched() {
    let a = strings(&bwrap_args(&plan()).unwrap());
    let at = a.iter().position(|x| x == "/opt/tools/0/bin/tool").unwrap();
    assert_eq!(a[at + 1..], ["--ro-bind", "/", "build"]);
    let chdir = a.iter().position(|x| x == "--chdir").unwrap();
    assert_eq!(a[chdir + 1], "/work/app/src");
    assert!(chdir < at);
}

#[test]
fn with_the_helper_the_program_is_started_through_it_with_its_rules() {
    let mut p = plan();
    p.helper = Some(CageHelper {
        exe: "/usr/lib/x/vmm".into(),
        beside: vec![("/usr/lib/x/libkrun.so.1".into(), "libkrun.so.1".into())],
    });
    let a = strings(&bwrap_args(&p).unwrap());
    let m = mounts(&a);
    assert!(m.contains(&(
        "--ro-bind".into(),
        "/usr/lib/x/vmm".into(),
        "/run/cage/exec".into()
    )));
    assert!(m.contains(&(
        "--ro-bind".into(),
        "/usr/lib/x/libkrun.so.1".into(),
        "/run/cage/libkrun.so.1".into()
    )));
    // What runs: after the working folder, the helper, told first that it is the helper.
    let chdir = a.iter().position(|x| x == "--chdir").unwrap();
    assert_eq!(a[chdir + 2..chdir + 4], ["/run/cage/exec", "--cage-exec"]);
    let end = a.iter().position(|x| x == "--").unwrap();
    assert_eq!(a[end + 1], "/opt/tools/0/bin/tool");
}

/// One way of spoiling a plan.
type Change = Box<dyn Fn(&mut BwrapPlan)>;

#[test]
fn unclean_paths_names_and_misplaced_tools_are_refused() {
    let cases: Vec<Change> = vec![
        Box::new(|p| p.read_only[0].host = "/home/alice/../alice/.ssh".into()),
        Box::new(|p| p.read_only[0].host = "relative/sdk".into()),
        Box::new(|p| p.read_only[0].host = "/home/alice/sdk\n--bind".into()),
        Box::new(|p| p.read_only[0].cage = "/home/user/sdk".into()),
        Box::new(|p| p.read_only[0].cage = "/".into()),
        Box::new(|p| p.project.cage = "/home/user/app".into()),
        Box::new(|p| p.home = "/".into()),
        Box::new(|p| p.program = "tool".into()),
        Box::new(|p| p.env.push(("A=B".into(), "x".into()))),
        Box::new(|p| {
            p.helper = Some(CageHelper {
                exe: "/usr/lib/x/vmm".into(),
                beside: vec![("/usr/lib/x/l.so".into(), "../exec".into())],
            });
        }),
    ];
    for (n, change) in cases.iter().enumerate() {
        let mut p = plan();
        change(&mut p);
        assert!(bwrap_args(&p).is_err(), "case {n} was let through");
    }
}

#[test]
fn landlock_reads_the_system_and_tools_and_writes_only_the_run_s_own_folders() {
    let (read, write) = landlock_rules(&plan());
    for p in ["/usr", "/lib64", "/etc", "/proc", "/dev", "/opt/tools"] {
        assert!(read.contains(&PathBuf::from(p)), "{p} not readable");
    }
    assert_eq!(
        write[..3],
        [
            PathBuf::from("/work/app"),
            PathBuf::from("/home/user"),
            PathBuf::from("/tmp")
        ]
    );
    for p in read.iter().chain(&write) {
        assert_ne!(p, Path::new("/"), "never the whole root");
        assert!(
            !p.starts_with(REAL_HOME) && !p.starts_with(CAGE_HELPER_DIR),
            "{p:?}"
        );
    }
    assert!(
        write
            .iter()
            .all(|p| !p.starts_with("/usr") && !p.starts_with("/opt"))
    );
}

#[test]
fn the_probe_makes_the_same_namespaces_and_runs_only_its_program() {
    let system = plan().system;
    let a = strings(&probe_args(&system, Path::new("/usr/bin/true")).unwrap());
    assert!(a.iter().any(|x| x == "--unshare-all"));
    assert_eq!(a.last().map(String::as_str), Some("/usr/bin/true"));
    assert!(a.windows(3).any(|w| w == ["--symlink", "usr/bin", "/bin"]));
}
