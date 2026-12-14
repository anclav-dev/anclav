use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::gitconfig::{inside, named_paths, parse_answer};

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
