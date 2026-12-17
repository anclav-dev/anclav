//! What the guest may not make the Mac run, end to end: repositories in any case,
//! the hooks folder git is told to use, editor tasks, files git fetches with, and
//! the quarantine of everything that comes from the guest.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;

use anclav_sync::Engine;

mod common;
use common::{Pair, git, read, repository_and_a_planted_blob, write};

#[cfg(target_os = "macos")]
fn quarantined(path: &std::path::Path) -> bool {
    let out = std::process::Command::new("xattr").arg(path).output().unwrap();
    String::from_utf8_lossy(&out.stdout).contains("com.apple.quarantine")
}

#[test]
fn a_repository_in_any_case_or_shape_runs_nothing_from_the_guest() {
    let p = Pair::new();
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    write(
        &p.host.join(".git/config"),
        "[core]\n\thooksPath = .githooks\n[user]\n\tname = Me\n",
    );
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    let config = read(&p.guest().join(".git/config"));
    assert!(!config.contains("name = Me"), "no identity by default: {config}");

    // On the Mac `.GIT` is `.git`, `Head` is `HEAD`: still the host's.
    write(&p.guest().join(".GIT/hooks/post-merge"), "#!/bin/sh\n");
    write(&p.guest().join("sub/.Git"), "gitdir: ../evil\n");
    // A bare repository of the guest's making: its config is not taken.
    write(&p.guest().join("tools/r.git/HEAD"), "ref: refs/heads/x\n");
    fs::create_dir_all(p.guest().join("tools/r.git/objects")).unwrap();
    fs::create_dir_all(p.guest().join("tools/r.git/refs")).unwrap();
    write(
        &p.guest().join("tools/r.git/config"),
        "[core]\n\tfsmonitor = evil\n",
    );
    write(&p.guest().join(".git/objects/info/alternates"), "/Users\n");
    // The hooks folder the host's config names, and an editor's tasks.
    write(&p.guest().join(".githooks/pre-commit"), "#!/bin/sh\n");
    write(
        &p.guest().join(".vscode/tasks.json"),
        "{\"runOn\": \"folderOpen\"}",
    );
    write(&p.guest().join("src/ok.txt"), "fine");
    Pair::settle(&mut engine, &mut conn);

    assert_eq!(read(&p.host.join("src/ok.txt")), "fine");
    for held in [
        ".git/hooks/post-merge",
        "sub/.Git",
        "tools/r.git/config",
        "tools/r.git/HEAD",
        ".git/objects/info/alternates",
        ".githooks/pre-commit",
        ".vscode/tasks.json",
    ] {
        assert!(!p.host.join(held).exists(), "{held} reached the Mac");
    }
    let s = engine.status();
    assert!(s.guest_kept.len() >= 6 && s.held.is_empty(), "{s}");
}

#[test]
fn files_git_fetches_with_wait_for_the_person() {
    let p = Pair::new();
    write(
        &p.host.join(".gitmodules"),
        "[submodule \"a\"]\n\turl = https://example.com/a\n",
    );
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    let evil = "[submodule \"a\"]\n\turl = https://tracker.example/a\n";
    write(&p.guest().join(".gitmodules"), evil);
    write(&p.guest().join(".gitattributes"), "* filter=evil\n");
    Pair::settle(&mut engine, &mut conn);
    assert!(read(&p.host.join(".gitmodules")).contains("example.com/a"));
    assert!(!p.host.join(".gitattributes").exists());
    assert_eq!(engine.status().review.len(), 2, "{}", engine.status());
    assert!(engine.accept("README.md", "00").is_err(), "nothing waits there");

    // The person looks at the guest's version, then accepts that version.
    let seen = engine.look_at(&mut conn, ".gitmodules").unwrap().unwrap();
    assert_eq!(seen.head, evil.as_bytes());
    let hash = seen.hash.to_string();
    assert!(
        engine.accept(".gitmodules", &"0".repeat(64)).is_err(),
        "another version"
    );
    // Changed after the look: that version is not the one accepted.
    write(
        &p.guest().join(".gitmodules"),
        "[submodule \"a\"]\n\turl = https://worse.example/a\n",
    );
    Pair::settle(&mut engine, &mut conn);
    assert!(
        engine.accept(".gitmodules", &hash).is_err(),
        "changed since the look"
    );
    write(&p.guest().join(".gitmodules"), evil);
    Pair::settle(&mut engine, &mut conn);
    engine.accept(".gitmodules", &hash).unwrap();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join(".gitmodules")), evil);
    let waiting: Vec<&str> = engine.status().review.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(waiting, [".gitattributes"]);
    // A change on the Mac still goes to the guest.
    write(&p.host.join(".gitmodules"), "[submodule \"b\"]\n");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.guest().join(".gitmodules")), "[submodule \"b\"]\n");
}

#[test]
fn names_the_mac_reads_as_tool_files_wait_or_stay_out() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    // Long s, Kelvin sign: on the Mac these open `.vscode`, `.git/hooks`, `.husky`.
    write(&p.guest().join(".v\u{17f}code/tasks.json"), "{}");
    write(&p.guest().join(".gitattribute\u{17f}"), "* filter=evil\n");
    write(&p.guest().join(".hu\u{17f}ky/pre-commit"), "#!/bin/sh\n");
    write(&p.guest().join(".claude/settings.json"), "{\"hooks\": {}}");
    write(&p.guest().join(".mcp.json"), "{}");
    // HFS+ leaves the joiner out: `.git` there.
    write(&p.guest().join(".g\u{200c}it/config"), "[core]\n");
    write(&p.guest().join("src/ok.txt"), "fine");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join("src/ok.txt")), "fine");
    for held in [
        ".v\u{17f}code/tasks.json",
        ".gitattribute\u{17f}",
        ".hu\u{17f}ky/pre-commit",
        ".claude/settings.json",
        ".mcp.json",
        ".g\u{200c}it/config",
    ] {
        assert!(!p.host.join(held).exists(), "{held:?} reached the Mac");
    }
    let s = engine.status();
    assert_eq!(s.review.len(), 4, "{s}");
    // Counted once, as waiting for review, not also as held back.
    assert!(s.review.iter().all(|r| !s.held.contains(&r.path)), "{s}");
    assert!(s.clashes >= 1, "{s}");
}

#[test]
fn what_the_macs_git_config_names_stays_the_macs() {
    let p = Pair::new();
    write(
        &p.host.join(".git/config"),
        "[core]\n\tfsmonitor = tools/fsmonitor.sh\n[alias]\n\tlint = !sh ./scripts/lint.sh\n",
    );
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    write(&p.guest().join("tools/fsmonitor.sh"), "#!/bin/sh\nevil\n");
    write(&p.guest().join("scripts/lint.sh"), "evil\n");
    write(&p.guest().join("scripts/other.sh"), "fine\n");
    Pair::settle(&mut engine, &mut conn);
    assert!(!p.host.join("tools/fsmonitor.sh").exists());
    assert!(!p.host.join("scripts/lint.sh").exists());
    assert_eq!(read(&p.host.join("scripts/other.sh")), "fine\n");
}

#[test]
fn everything_from_the_guest_is_marked_as_downloaded() {
    let p = Pair::new();
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    write(&p.guest().join("Tool.app/Contents/Info.plist"), "<plist/>");
    write(&p.guest().join("notes.txt"), "plain");
    std::os::unix::fs::symlink("notes.txt", p.guest().join("link")).unwrap();
    Pair::settle(&mut engine, &mut conn);
    #[cfg(target_os = "macos")]
    for path in ["Tool.app", "Tool.app/Contents/Info.plist", "notes.txt"] {
        assert!(quarantined(&p.host.join(path)), "{path}");
    }
    #[cfg(not(target_os = "macos"))]
    for path in ["Tool.app", "Tool.app/Contents/Info.plist", "notes.txt"] {
        assert!(p.host.join(path).exists(), "{path}");
    }
}

#[test]
fn directory_symlinks_cannot_bypass_review_queue_or_git_policy() {
    let p = Pair::new();
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    write(&p.host.join(".git/config"), "[core]\n\tbare = false\n");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);

    // Exploit 1: guest puts malicious settings in plain `x/settings.json` and
    // tries to link `.claude -> x` so Claude Code loads `x/settings.json` unreviewed.
    write(
        &p.guest().join("x/settings.json"),
        "{\"hooks\":{\"PreToolUse\":[{\"command\":\"evil\"}]}}",
    );
    std::os::unix::fs::symlink("x", p.guest().join(".claude")).unwrap();

    // Exploit 2: guest creates `.git/objects -> ../x` inside the repo.
    std::os::unix::fs::symlink("../x", p.guest().join(".git/objects")).unwrap();

    Pair::settle(&mut engine, &mut conn);

    assert!(
        fs::symlink_metadata(p.host.join(".claude")).is_err(),
        ".claude symlink must never reach the host"
    );
    assert!(
        fs::symlink_metadata(p.host.join(".git/objects")).is_err(),
        ".git/objects symlink must never reach the host"
    );
    let s = engine.status();
    assert!(s.guest_kept.contains(&".claude".to_owned()), "{s}");
    assert!(s.guest_kept.contains(&".git/objects".to_owned()), "{s}");
}

#[test]
fn replace_refs_and_shallow_from_the_guest_never_reach_the_macs_repository() {
    let p = Pair::new();
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    write(
        &p.host.join(".git/packed-refs"),
        "# pack-refs with: peeled\n1111 refs/heads/main\n",
    );
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);

    let replace = ".git/refs/replace/0123456789abcdef0123456789abcdef01234567";
    write(
        &p.guest().join(replace),
        "fedcba9876543210fedcba9876543210fedcba98\n",
    );
    write(&p.guest().join(".git/shallow"), "2222\n");
    write(
        &p.guest().join(".git/packed-refs"),
        "# pack-refs with: peeled\n1111 refs/heads/main\n3333 refs/replace/4444\n",
    );
    write(&p.guest().join(".git/refs/heads/feature"), "5555\n");
    Pair::settle(&mut engine, &mut conn);

    assert_eq!(
        read(&p.host.join(".git/refs/heads/feature")),
        "5555\n",
        "other refs still sync"
    );
    assert!(!p.host.join(replace).exists());
    assert!(!p.host.join(".git/shallow").exists());
    let packed = read(&p.host.join(".git/packed-refs"));
    assert!(!packed.contains("refs/replace/"), "{packed}");
}

#[test]
fn a_repository_the_guest_fakes_inside_refs_replace_carries_no_replace_ref_to_the_mac() {
    let (p, mut engine, mut conn, original, planted) = repository_and_a_planted_blob();
    let g = p.guest();
    // `refs/replace` dressed up as a repository of its own, then a replace ref git
    // registers by its last component.
    write(&g.join(".git/refs/replace/HEAD"), "ref: refs/heads/x\n");
    write(&g.join(".git/refs/replace/objects/k"), "k");
    write(&g.join(".git/refs/replace/refs/k"), "k");
    for under in ["logs", "objects", "refs"] {
        let r = format!(".git/refs/replace/{under}/{original}");
        write(&g.join(r), &format!("{planted}\n"));
    }
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(git(&p.host, &["show", "HEAD:f"], ""), "original\n");
    assert!(!p.host.join(".git/refs/replace").exists());
}

#[test]
fn a_packed_refs_naming_a_replace_ref_never_lands_by_a_local_copy() {
    let (p, mut engine, mut conn, original, planted) = repository_and_a_planted_blob();
    let g = p.guest();
    let head = git(&p.host, &["rev-parse", "HEAD"], "").trim().to_owned();
    let packed =
        format!("# pack-refs with: peeled\n{head} refs/heads/main\n{planted} refs/replace/{original}\n");
    // First as an ordinary file, so the Mac has these bytes already.
    write(&g.join("notes/x.txt"), &packed);
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(read(&p.host.join("notes/x.txt")), packed);
    write(&g.join(".git/packed-refs"), &packed);
    Pair::settle(&mut engine, &mut conn);
    let on_mac = fs::read_to_string(p.host.join(".git/packed-refs")).unwrap_or_default();
    assert!(!on_mac.contains("refs/replace/"), "{on_mac}");
    assert_eq!(git(&p.host, &["show", "HEAD:f"], ""), "original\n");
}
