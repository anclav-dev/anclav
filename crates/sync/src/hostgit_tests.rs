use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::gitconfig::{expand, inside, named_paths, parse_answer, user_home};

#[test]
fn answers_are_read_as_git_writes_them() {
    let text = "file:/p/.git/config\0core.hookspath\n.husky/_\0file:/p/inc\0alias.x\n!sh a.sh\0command line:\0core.fsmonitor\n";
    let v = parse_answer(text);
    assert_eq!(v.len(), 3);
    assert_eq!(v[0].origin.as_deref(), Some(Path::new("/p/.git/config")));
    assert_eq!((v[1].key.as_str(), v[1].value.as_str()), ("alias.x", "!sh a.sh"));
    assert_eq!(v[2].origin, None);
}

#[test]
fn values_name_folders_and_the_files_of_commands() {
    assert_eq!(named_paths("core.hookspath", ".husky/_"), [".husky/_", ".husky"]);
    assert_eq!(
        named_paths("alias.lint", "!sh ./tools/lint.sh && node x.js --x=cfg/a.json"),
        ["./tools/lint.sh", "x.js", "cfg/a.json"]
    );
    assert_eq!(
        named_paths("filter.lfs.clean", "git-lfs clean -- %f"),
        Vec::<String>::new()
    );
    assert!(named_paths("core.fsmonitor", "true").is_empty());
    assert_eq!(named_paths("core.fsmonitor", "./fsm.sh"), ["./fsm.sh"]);
    assert!(named_paths("core.worktree", "../../lib").is_empty());
}

#[test]
fn only_what_is_inside_the_project_counts_by_whole_names() {
    let p = Path::new("/w/proj");
    assert_eq!(inside(p, p, "./Tools/x.sh").as_deref(), Some("tools/x.sh"));
    assert_eq!(inside(p, p, "/w/proj/.husky").as_deref(), Some(".husky"));
    assert_eq!(
        inside(p, Path::new("/w/proj/.git"), "../inc.cfg").as_deref(),
        Some("inc.cfg")
    );
    for outside in ["/w/project2/x", "../other/x", "/usr/bin/env", "~bob/x", "."] {
        assert_eq!(inside(p, p, outside), None, "{outside}");
    }
}

/// Git on the test's own repository only: a commit hook running the tests sets
/// `GIT_DIR` and friends, which would point it at the checkout's repository.
fn git(args: &[&str], dir: &Path) {
    let g = gits().into_iter().next().unwrap();
    let ok = Command::new(g)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .unwrap()
        .success();
    assert!(ok, "{args:?}");
}

#[test]
fn the_macs_own_config_decides_what_stays_its_own() {
    if gits().is_empty() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    git(&["init", "-q"], &project);
    git(&["config", "core.hooksPath", ".husky/_"], &project);
    git(&["config", "alias.lint", "!sh ./tools/lint.sh"], &project);
    git(&["config", "include.path", "../team.gitconfig"], &project);
    fs::write(
        project.join("team.gitconfig"),
        "[core]\n\tfsmonitor = scripts/fsm.sh\n",
    )
    .unwrap();
    fs::create_dir_all(project.join(".husky/_")).unwrap();
    let hook = project.join(".husky/_/pre-commit");
    fs::write(&hook, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();

    let (seen, read) = look_with(&project, &gits());
    for p in [
        ".husky/_",
        ".husky",
        "tools/lint.sh",
        "team.gitconfig",
        "scripts/fsm.sh",
    ] {
        assert!(seen.host_only.iter().any(|h| h == p), "{p}: {seen:?}");
    }
    assert_eq!(seen.hooks, [".husky/_/pre-commit"]);
    assert!(read.iter().any(|f| f.ends_with("team.gitconfig")), "{read:?}");

    // Asked again only when a file it read changes.
    let mut watched = Watched::default();
    watched.refresh(&project);
    assert_eq!(watched.now, seen);
    fs::write(
        project.join("team.gitconfig"),
        "[core]\n\tfsmonitor = other/f.sh\n",
    )
    .unwrap();
    watched.refresh(&project);
    assert!(watched.now.host_only.iter().any(|h| h == "other/f.sh"));
}

#[test]
fn nested_and_multi_segment_submodules_are_discovered() {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("proj");
    let sub1 = project.join(".git/modules/libs/foo");
    let sub2 = sub1.join("modules/vendor/bar");
    fs::create_dir_all(&sub2).unwrap();
    fs::write(project.join(".git/config"), "[core]\n\tbare = false\n").unwrap();
    fs::write(
        sub1.join("config"),
        "[core]\n\tworktree = ../../../../libs/foo\n\tfsmonitor = scripts/sub_fsm.sh\n",
    )
    .unwrap();
    fs::write(sub2.join("config"), "[core]\n\thooksPath = custom-hooks\n").unwrap();
    fs::create_dir_all(project.join("libs/foo")).unwrap();

    let dirs = git_dirs(&project);
    assert!(dirs.contains(&sub1), "{dirs:?}");
    assert!(dirs.contains(&sub2), "{dirs:?}");

    let (seen, _) = look_with(&project, &[]);
    assert!(
        seen.host_only.iter().any(|h| h == "libs/foo/scripts/sub_fsm.sh"),
        "{seen:?}"
    );
    assert!(seen.host_only.iter().any(|h| h == "custom-hooks"), "{seen:?}");
}

#[test]
fn ask_drains_large_git_config_output_without_pipe_deadlock() {
    let Some(g) = gits().into_iter().next() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    git(&["init", "-q"], &project);
    let mut big = String::from("[alias]\n");
    let pad = "x".repeat(80);
    for i in 0..1000 {
        let _ = writeln!(big, "\ta{i} = !sh ./scripts/task_{i:04}_{pad}.sh");
    }
    fs::write(project.join(".git/config"), big).unwrap();
    let settings = ask(&g, &project.join(".git"));
    assert!(settings.len() >= 1000, "got {} settings", settings.len());
}

#[test]
fn git_is_looked_for_in_fixed_places_only_never_on_the_path() {
    let fixed = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];
    for dir in ProgramDirs::fixed().dirs() {
        assert!(dir.is_absolute(), "{}", dir.display());
        assert!(
            fixed.iter().any(|f| dir == Path::new(f)) || dir.ends_with("usr/bin"),
            "{}",
            dir.display()
        );
    }
}

const HOME_TEST_MODE: &str = "ANCLAV_SYNC_HOME_TEST";

fn run_home_child(mode: &str, home: Option<&Path>) {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "hostgit::tests::home_resolution_child",
        "--nocapture",
    ])
    .env(HOME_TEST_MODE, mode)
    .env_remove("XDG_CONFIG_HOME");
    match home {
        Some(dir) => {
            cmd.env("HOME", dir);
        }
        None => {
            cmd.env_remove("HOME");
        }
    }
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "mode={mode} status={:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status
    );
}

/// Executed in a fresh child process by the `HOME` tests below; no-op on its own.
#[test]
fn home_resolution_child() {
    let Ok(mode) = std::env::var(HOME_TEST_MODE) else {
        return;
    };
    let project = Path::new("/w/proj");
    match mode.as_str() {
        "unset" => {
            assert!(std::env::var_os("HOME").is_none());
            let real_home = std::env::home_dir().unwrap();
            assert!(real_home.is_absolute(), "{}", real_home.display());
            assert_eq!(user_home().as_deref(), Some(real_home.as_path()));
            assert_eq!(expand(project, "~/hooks"), Some(real_home.join("hooks")));
            assert_eq!(expand(project, "~"), Some(real_home.clone()));
            let watched: Vec<PathBuf> = stamps(project, &[]).into_iter().map(|(p, _)| p).collect();
            assert!(watched.contains(&real_home.join(".gitconfig")), "{watched:?}");
            assert!(
                watched.contains(&real_home.join(".config/git/config")),
                "{watched:?}"
            );
            assert!(watched.iter().all(|p| p.is_absolute()), "{watched:?}");

            // `ask` passes the resolved home as `HOME` to child `git` even after `env_clear()`.
            let tmp = tempfile::tempdir().unwrap();
            let fake_git = tmp.path().join("fake-git");
            fs::write(
                &fake_git,
                "#!/bin/sh\nprintf 'file:%s/.gitconfig\\0core.hookspath\\n~/hooks\\0' \"$HOME\"\n",
            )
            .unwrap();
            fs::set_permissions(&fake_git, fs::Permissions::from_mode(0o755)).unwrap();
            let settings = ask(&fake_git, tmp.path());
            assert_eq!(settings.len(), 1, "{settings:?}");
            assert_eq!(
                settings[0].origin.as_deref(),
                Some(real_home.join(".gitconfig").as_path())
            );
        }
        "custom" => {
            let custom = PathBuf::from(std::env::var_os("HOME").unwrap());
            assert_eq!(user_home().as_deref(), Some(custom.as_path()));
            assert_eq!(expand(project, "~/hooks"), Some(custom.join("hooks")));
            assert_eq!(expand(project, "~"), Some(custom.clone()));
            let watched: Vec<PathBuf> = stamps(project, &[]).into_iter().map(|(p, _)| p).collect();
            assert!(watched.contains(&custom.join(".gitconfig")), "{watched:?}");
            assert!(
                watched.contains(&custom.join(".config/git/config")),
                "{watched:?}"
            );
            if !gits().is_empty() {
                let cfg = custom.join(".gitconfig");
                fs::write(&cfg, "[core]\n\tfsmonitor = ./from_custom_home.sh\n").unwrap();
                let repo = custom.join("proj");
                fs::create_dir_all(&repo).unwrap();
                git(&["init", "-q"], &repo);
                let (seen, read) = look_with(&repo, &gits());
                assert!(
                    seen.host_only.iter().any(|h| h == "from_custom_home.sh"),
                    "{seen:?}"
                );
                assert!(read.contains(&cfg), "{read:?}");
            }
        }
        "empty" => {
            assert_eq!(user_home(), None);
            assert_eq!(expand(project, "~/hooks"), None);
            assert_eq!(expand(project, "~"), None);
            let watched: Vec<PathBuf> = stamps(project, &[]).into_iter().map(|(p, _)| p).collect();
            assert!(
                watched.iter().all(|p| p.is_absolute()),
                "relative path emitted when HOME is empty: {watched:?}"
            );
            assert!(
                !watched
                    .iter()
                    .any(|p| p == Path::new(".gitconfig") || p == Path::new(".config/git/config")),
                "{watched:?}"
            );
        }
        other => assert_eq!(other, "unset|custom|empty", "unexpected {HOME_TEST_MODE}"),
    }
}

#[test]
fn unset_home_falls_back_to_os_home_for_expand_stamps_and_ask() {
    run_home_child("unset", None);
}

#[test]
fn custom_home_override_wins_and_empty_home_emits_no_relative_stamps() {
    let tmp = tempfile::tempdir().unwrap();
    let custom = tmp.path().canonicalize().unwrap();
    run_home_child("custom", Some(&custom));
    run_home_child("empty", Some(Path::new("")));
}
