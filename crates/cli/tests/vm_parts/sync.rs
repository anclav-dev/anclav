//! A project kept in sync with a real machine (part of the `vm` test binary).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

const FILES: usize = 5000;
/// The longest a change may take to reach the other side.
const WAIT_LIMIT: Duration = Duration::from_secs(30);
/// How often the host's folder is looked at while waiting.
const POLL: Duration = Duration::from_millis(5);

impl Anclav {
    /// Waits until `project list` says the project is in sync; returns how long it took.
    fn wait_synced(&self) -> Duration {
        let t = Instant::now();
        loop {
            let list = self.ok(&["project", "list", self.id]);
            if list.contains(" synced") {
                return t.elapsed();
            }
            assert!(t.elapsed() < Duration::from_secs(120), "never synced: {list}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Runs `script` in the guest's project folder.
    fn in_project(&self, script: &str) -> String {
        self.ok(&["ssh", self.id, &format!("cd ~/work/app && {script}")])
    }
}

/// Waits until `path` holds `text` on the host.
fn wait_for(path: &Path, text: &str) -> Duration {
    let t = Instant::now();
    while fs::read_to_string(path).ok().as_deref() != Some(text) {
        assert!(t.elapsed() < WAIT_LIMIT, "{} never arrived", path.display());
        std::thread::sleep(POLL);
    }
    t.elapsed()
}

/// Waits until `path` is gone from the host.
fn wait_gone(path: &Path) {
    let t = Instant::now();
    while path.exists() {
        assert!(t.elapsed() < WAIT_LIMIT, "{} never went", path.display());
        std::thread::sleep(POLL);
    }
}

/// What git or an editor on the Mac would run never comes back from the machine,
/// whatever the case of its name; a submodule's address waits until accepted.
fn nothing_git_runs_comes_back(e: &Anclav, host: &Path) {
    // Nothing that git runs comes back from the machine: a hook, a config.
    e.in_project(
        "mkdir -p .git/hooks && printf '#!/bin/sh\\necho pwned' > .git/hooks/post-checkout \
         && chmod +x .git/hooks/post-checkout && printf '[core]\\n\\tfsmonitor = x\\n' >> .git/config \
         && printf sentinel > after-git.txt",
    );
    wait_for(&host.join("after-git.txt"), "sentinel");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!host.join(".git/hooks/post-checkout").exists());
    assert!(
        !fs::read_to_string(host.join(".git/config"))
            .unwrap()
            .contains("fsmonitor")
    );

    // In the guest (ext4) `.GIT` is not `.git`, nor `.v\u{17f}code` (long s) `.vscode`;
    // on the Mac they are: still not applied. Agent settings and a submodule's
    // address wait until the person accepts the version they looked at.
    e.in_project(
        "d=$(printf '.v\\305\\277code') && mkdir -p .GIT/hooks \"$d\" .claude \
         && printf x > .GIT/hooks/post-merge && printf '{}' > \"$d/tasks.json\" \
         && printf '{}' > .claude/settings.json && printf '[submodule]' > .gitmodules \
         && printf sentinel2 > after-case.txt",
    );
    wait_for(&host.join("after-case.txt"), "sentinel2");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!host.join(".git/hooks/post-merge").exists());
    assert!(!host.join(".vscode/tasks.json").exists() && !host.join(".gitmodules").exists());
    assert!(!host.join(".claude/settings.json").exists());
    let listed = e.ok(&["project", "list", e.id]);
    assert!(listed.contains("to review 2"), "{listed}");
    let diff = e.ok(&["project", "diff", e.id, "app", ".gitmodules"]);
    assert!(diff.contains("+[submodule]"), "{diff}");
    let hash = diff
        .lines()
        .find(|l| l.contains("project accept"))
        .and_then(|l| l.split_whitespace().last())
        .unwrap()
        .to_owned();
    assert!(
        e.run(&["project", "accept", e.id, "app", ".gitmodules", &"0".repeat(64)])
            .status
            .code()
            != Some(0)
    );
    e.ok(&["project", "accept", e.id, "app", ".gitmodules", &hash]);
    wait_for(&host.join(".gitmodules"), "[submodule]");
}

fn populate(host: &Path) {
    for i in 0..FILES {
        let sub = host.join(format!("src/d{:02}", i / 100));
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(format!("f{i}.txt")), format!("file {i}\n")).unwrap();
    }
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn run_sees_the_whole_project_on_its_first_command() {
    let _one = one_vm();
    let e = Anclav::new("Run Test", "run-test", &[]);
    let dir = tempfile::tempdir().unwrap();
    let host = dir.path().canonicalize().unwrap().join("app");
    populate(&host);
    let output = e.ok(&["run", host.to_str().unwrap(), "--", "find", "src", "-type", "f"]);
    assert_eq!(output.lines().count(), FILES);
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_project_syncs_both_ways_and_keeps_the_host_out() {
    let _one = one_vm();
    let e = Anclav::new("Sync Test", "sync-test", &[]);
    let dir = tempfile::tempdir().unwrap();
    let host = dir.path().canonicalize().unwrap().join("app");
    populate(&host);
    let host_path = host.to_string_lossy().into_owned();
    fs::create_dir_all(host.join(".git")).unwrap();
    fs::write(
        host.join(".git/config"),
        format!("[core]\n\tworktree = {host_path}\n"),
    )
    .unwrap();
    let home = std::env::var("HOME").unwrap();
    fs::write(host.join("notes-with-home.txt"), format!("see {home}/Desktop\n")).unwrap();

    e.ok(&["project", "add", e.id, &host_path, "--as", "app"]);
    e.ok(&["start", e.id]);
    let initial = e.wait_synced();
    eprintln!("initial sync of {FILES} files: {initial:?}");
    let listed = e.ok(&["project", "list", e.id]);
    assert!(listed.contains("held back 1"), "{listed}");

    // Everything arrived as the profile's user; nothing in it names the host.
    let user = e.ok(&["ssh", e.id, "id -un"]).trim().to_owned();
    let inside = e.in_project(&format!(
        "find . -type f | wc -l; stat -c %U src/d00/f0.txt; cat .git/config; \
         grep -rlF -e '{host_path}' -e '{home}' . | wc -l; \
         echo \"agent_visible=$(pgrep -f '[g]uest-agent' | wc -l)\"; echo $(ls ~)"
    ));
    let lines: Vec<&str> = inside.lines().collect();
    assert_eq!(lines[0], (FILES + 1).to_string(), "{inside}");
    assert_eq!(lines[1], user);
    assert!(
        inside.contains(&format!("worktree = /home/{user}/work/app")),
        "{inside}"
    );
    assert_eq!(lines[lines.len() - 3], "0", "no file names the host: {inside}");
    assert_eq!(
        lines[lines.len() - 2].trim(),
        "agent_visible=0",
        "execute-only sync helper is hidden from unprivileged /proc reads: {inside}"
    );
    assert_eq!(
        lines[lines.len() - 1],
        "Downloads work",
        "nothing else in the home but its Downloads: {inside}"
    );

    // Edits go both ways while the machine runs.
    fs::write(host.join("from-host.txt"), "host").unwrap();
    let t = Instant::now();
    e.in_project("until [ -e from-host.txt ]; do sleep 0.01; done");
    eprintln!("host -> guest (incl. one ssh): {:?}", t.elapsed());
    e.in_project("printf guest > from-guest.txt");
    eprintln!(
        "guest -> host: {:?}",
        wait_for(&host.join("from-guest.txt"), "guest")
    );
    e.in_project("rm src/d00/f1.txt && mv src/d00/f2.txt moved.txt");
    wait_for(&host.join("moved.txt"), "file 2\n");
    // A cycle makes new files before it removes old ones, so the old names go a
    // moment after the new one arrives.
    wait_gone(&host.join("src/d00/f1.txt"));
    wait_gone(&host.join("src/d00/f2.txt"));

    nothing_git_runs_comes_back(&e, &host);

    // Unbound, edited on both sides, bound again: no base, so a conflict.
    e.ok(&["project", "rm", e.id, "app"]);
    fs::write(host.join("from-host.txt"), "host again").unwrap();
    e.in_project("printf 'guest again' > from-host.txt");
    e.ok(&["project", "add", e.id, &host_path, "--as", "app"]);
    e.wait_synced();
    let copies = e.in_project("ls | grep -c 'from-host.txt.conflict-' ; cat from-host.txt");
    assert!(copies.starts_with('1'), "{copies}");
    let on_host = fs::read_dir(&host)
        .unwrap()
        .flatten()
        .filter(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("from-host.txt.conflict-")
        })
        .count();
    assert_eq!(on_host, 1);
    assert!(e.ok(&["list"]).contains("conflicts 1"));

    // A change made just before the stop is synced before the machine powers off.
    e.in_project("printf last > last.txt");
    e.ok(&["stop", e.id]);
    assert_eq!(fs::read_to_string(host.join("last.txt")).unwrap(), "last");
    e.ok(&["rm", e.id]);
    assert!(
        host.join("src/d00/f0.txt").exists(),
        "removing the profile keeps the folder"
    );
}
