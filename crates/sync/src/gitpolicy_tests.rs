use super::*;

fn kind(p: &str) -> GitKind {
    git_kind(p, EntryKind::File, &GitContext::default())
}

fn symlink_kind(p: &str) -> GitKind {
    git_kind(p, EntryKind::Symlink, &GitContext::default())
}

#[test]
fn nothing_git_runs_comes_from_the_guest() {
    for p in [
        ".git/config",
        ".git/hooks/pre-commit",
        ".git/info/attributes",
        ".git/objects/info/alternates",
        "sub/.git/config",
        ".git/modules/lib/config",
        ".git/modules/lib/hooks/post-checkout",
        ".git/worktrees/w/gitdir",
        "vendor/evil/HEAD",
        ".vscode/tasks.json",
        "sub/.vscode/settings.json",
    ] {
        assert_eq!(kind(p), GitKind::HostOnly, "{p}");
    }
    assert_eq!(kind("sub/.git"), GitKind::HostOnly, "a gitdir file");
    for p in [".git/logs/HEAD", "src/refs.ts"] {
        assert_eq!(kind(p), GitKind::Both, "{p}");
    }
    for p in [
        ".git/objects/01/23456789abcdef0123456789abcdef01234567",
        ".git/modules/lib/objects/01/23456789abcdef0123456789abcdef01234567",
        ".git/objects/pack/pack-0123456789abcdef0123456789abcdef01234567.pack",
    ] {
        assert_eq!(kind(p), GitKind::Object, "{p}");
    }
    for p in [
        ".git/objects/ab/cdef",
        ".git/modules/lib/objects/x",
        ".git/objects/pack/pack-0123456789abcdef0123456789abcdef01234567.idx",
        ".git/objects/pack/multi-pack-index",
    ] {
        assert_eq!(kind(p), GitKind::HostOnly, "{p}");
    }
    for p in [
        ".git/refs/heads/main",
        ".git/HEAD",
        ".git/packed-refs",
        ".git/modules/lib/HEAD",
    ] {
        assert_eq!(kind(p), GitKind::Ref, "{p}");
    }
    for p in [".git/index", ".git/index.lock", ".git/refs/heads/main.lock"] {
        assert_eq!(kind(p), GitKind::Never, "{p}");
    }
    for p in [".gitmodules", "lib/.gitattributes", ".lfsconfig"] {
        assert_eq!(kind(p), GitKind::Review, "{p}");
    }
    assert_eq!(
        git_kind(".git", EntryKind::Dir, &GitContext::default()),
        GitKind::Both
    );
    assert_eq!(kind("Cargo.lock"), GitKind::Both);
    assert!(is_git_config(".git/config") && is_git_config("a/.git/modules/m/config"));
    assert!(is_git_config(".git/config.worktree") && is_git_config(".git/worktrees/w/config.worktree"));
    assert!(is_git_config("a/.git/modules/m/config.worktree"));
    assert!(!is_git_config(".git/hooks/config") && !is_git_config("config"));
    assert!(!is_git_config(".git/objects/config"));
}

#[test]
fn names_are_compared_as_the_mac_compares_them() {
    // APFS: `.GIT` is `.git`, `Head` is `HEAD`, a decomposed name the composed one.
    for p in [
        ".GIT/config",
        ".Git/Hooks/pre-commit",
        "sub/.gIt",
        "vendor/x/Head",
        ".VSCode/tasks.json",
    ] {
        assert_eq!(kind(p), GitKind::HostOnly, "{p}");
    }
    assert_eq!(kind(".GIT/Refs/heads/main"), GitKind::Ref);
    assert_eq!(kind(".GIT/INDEX"), GitKind::Never);
    assert_eq!(kind(".GitModules"), GitKind::Review);
    assert!(is_git_config(".GIT/CONFIG"));
    assert!(is_git_config(".GIT/CONFIG.WORKTREE"));
}

#[test]
fn any_folder_git_takes_for_a_repository_is_one() {
    let repo = |d: &str| d == "tools/bare.git" || d == "Vendor/Lib";
    let ctx = GitContext {
        is_repo: Some(&repo),
        host_only: &[],
    };
    assert_eq!(
        git_kind("tools/bare.git/config", EntryKind::File, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind("tools/bare.git/hooks/update", EntryKind::File, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind(
            "tools/bare.git/objects/01/23456789abcdef0123456789abcdef01234567",
            EntryKind::File,
            &ctx
        ),
        GitKind::Object
    );
    assert_eq!(
        git_kind("tools/bare.git/objects", EntryKind::Symlink, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind("tools/bare.git", EntryKind::Symlink, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind("Vendor/Lib/refs/heads/x", EntryKind::File, &ctx),
        GitKind::Ref
    );
    assert_eq!(
        git_kind("tools/other/config", EntryKind::File, &ctx),
        GitKind::Both
    );
}

#[test]
fn what_the_macs_config_names_is_the_hosts() {
    let named = [".githooks".to_owned(), "tools/lint.sh".to_owned()];
    let ctx = GitContext {
        is_repo: None,
        host_only: &named,
    };
    assert_eq!(
        git_kind(".githooks/pre-commit", EntryKind::File, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind(".GitHooks/pre-push", EntryKind::File, &ctx),
        GitKind::HostOnly
    );
    assert_eq!(
        git_kind("tools/lint.sh", EntryKind::File, &ctx),
        GitKind::HostOnly
    );
    // A symlink at a parent of a host_only path could redirect it.
    assert_eq!(git_kind("tools", EntryKind::Symlink, &ctx), GitKind::HostOnly);
    assert_eq!(git_kind(".githooks", EntryKind::Symlink, &ctx), GitKind::HostOnly);
    // Whole names: a longer one is another path.
    assert_eq!(git_kind(".githooks2/x", EntryKind::File, &ctx), GitKind::Both);
    assert_eq!(
        git_kind("tools/lint.sh.bak", EntryKind::File, &ctx),
        GitKind::Both
    );
    assert_eq!(git_kind("src/main.rs", EntryKind::File, &ctx), GitKind::Both);
}

#[test]
fn names_the_mac_reads_as_another_are_that_other() {
    // Long s, Kelvin sign, sharp s, decomposed forms: what APFS opens.
    for (p, expected) in [
        (".v\u{17f}code/tasks.json", GitKind::HostOnly),
        (".git/hook\u{17f}/post-merge", GitKind::HostOnly),
        (".git/HOO\u{212a}S/post-merge", GitKind::HostOnly),
        (".gitattribute\u{17f}", GitKind::Review),
        (".gitmodule\u{17f}", GitKind::Review),
        (".\u{17f}ub/.git", GitKind::HostOnly),
    ] {
        assert_eq!(kind(p), expected, "{p:?}");
    }
}

#[test]
fn the_guest_gets_a_config_without_credentials_or_identity() {
    let config = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://me:tok3n@github.com/me/r.git\n\
                  [credential]\n\thelper = store\n[url \"https://me:tok3n@github.com/\"]\n\tinsteadOf = gh:\n\
                  [http]\n\textraHeader = Authorization: Bearer tok3n\n[user]\n\tname = Me\n";
    let clean = without_credentials(config, false);
    assert!(!clean.contains("tok3n"), "{clean}");
    assert!(
        !clean.contains("helper") && !clean.contains("insteadOf"),
        "{clean}"
    );
    assert!(clean.contains("url = https://github.com/me/r.git"), "{clean}");
    assert!(
        !clean.contains("name = Me") && clean.contains("bare = false"),
        "{clean}"
    );
    assert!(without_credentials(config, true).contains("name = Me"));
}

#[test]
fn extra_header_backslash_continuations_are_dropped_too() {
    let config = "[http]\n\textraHeader = Authorization: \\\n\t\tBearer secret_part_1 \\\n\t\tsecret_part_2\n\tsslVerify = true\n\textraHeader = X-Plain: a\\\\\n\tpostBuffer = 524288000\n";
    let clean = without_credentials(config, false);
    assert!(!clean.contains("Authorization"), "{clean}");
    assert!(!clean.contains("secret_part_1"), "{clean}");
    assert!(!clean.contains("secret_part_2"), "{clean}");
    assert!(!clean.contains("X-Plain"), "{clean}");
    assert!(clean.contains("sslVerify = true"), "{clean}");
    assert!(clean.contains("postBuffer = 524288000"), "{clean}");
}

#[test]
fn symlinks_cannot_bypass_git_or_review_ancestors() {
    for p in [
        ".git",
        ".git/objects",
        ".git/objects/ab",
        ".git/refs",
        ".git/logs",
        ".git/modules",
        ".git/modules/lib/objects",
        ".claude",
        "sub/.claude",
        ".claude/hooks",
        ".vscode",
        ".husky",
        ".cursor",
        ".gemini",
        ".codex",
        ".devcontainer",
        ".idea",
        ".zed",
        ".helix",
        ".mise",
        ".config",
        ".config/mise",
        ".run",
        ".opencode",
        ".copilot",
        ".github",
        ".github/hooks",
        ".claude-plugin",
        ".windsurf",
        ".cargo",
        ".mcp.json",
    ] {
        assert_eq!(symlink_kind(p), GitKind::HostOnly, "{p}");
    }
    assert_eq!(symlink_kind("src/link"), GitKind::Both);
    assert_eq!(symlink_kind("docs/readme"), GitKind::Both);
}

#[test]
fn multi_segment_submodules_keep_config_hooks_info_and_worktrees_host_only() {
    for p in [
        ".git/modules/libs/foo/config",
        ".git/modules/libs/foo/config.worktree",
        ".git/modules/libs/foo/hooks/post-checkout",
        ".git/modules/libs/foo/info/attributes",
        ".git/modules/libs/foo/info/exclude",
        ".git/modules/libs/foo/info/grafts",
        ".git/modules/libs/foo/objects/info/alternates",
        ".git/modules/libs/foo/worktrees/w/gitdir",
        ".git/modules/vendor/logs/config",
        ".git/modules/vendor/logs/hooks/post-checkout",
        ".git/modules/src/objects/config",
        ".git/modules/src/objects/hooks/pre-commit",
        ".git/modules/a/b/modules/c/d/config",
        ".git/modules/a/b/modules/c/d/hooks/pre-commit",
    ] {
        assert_eq!(kind(p), GitKind::HostOnly, "{p}");
    }
    assert_eq!(kind(".git/modules/libs/foo/logs/HEAD"), GitKind::Both);
    for p in [
        ".git/modules/libs/foo/objects/01/23456789abcdef0123456789abcdef01234567",
        ".git/modules/a/b/modules/c/d/objects/01/23456789abcdef0123456789abcdef01234567",
    ] {
        assert_eq!(kind(p), GitKind::Object, "{p}");
    }
    for p in [
        ".git/modules/libs/foo/HEAD",
        ".git/modules/libs/foo/refs/heads/main",
        ".git/modules/a/b/modules/c/d/HEAD",
    ] {
        assert_eq!(kind(p), GitKind::Ref, "{p}");
    }
    assert_eq!(kind(".git/modules/libs/foo/index"), GitKind::Never);
    assert_eq!(kind(".git/modules/libs/foo/config.lock"), GitKind::Never);

    assert!(is_git_config(".git/modules/libs/foo/config"));
    assert!(is_git_config(".git/modules/libs/foo/config.worktree"));
    assert!(is_git_config(".git/modules/vendor/logs/config"));
    assert!(is_git_config(".git/modules/src/objects/config"));
    assert!(is_git_config(".git/modules/a/b/modules/c/d/config"));

    let rules = crate::rules::Rules::default();
    let cfg = "[http]\n\textraHeader = Authorization: Bearer nested_tok\n[core]\n\tbare = false\n";
    for path in [
        ".git/modules/libs/foo/config",
        ".git/modules/vendor/logs/config",
        ".git/modules/src/objects/config",
        ".git/modules/a/b/modules/c/d/config",
    ] {
        let stripped = rules.to_guest(path, cfg.as_bytes().to_vec());
        let text = String::from_utf8(stripped).unwrap();
        assert!(!text.contains("nested_tok"), "{path}: {text}");
        assert!(text.contains("bare = false"), "{path}: {text}");
    }
}

#[test]
fn single_line_http_extra_header_is_stripped() {
    let config = "[core]\n\tbare = false\n\
                  [http] extraHeader = Authorization: Bearer inline_tok1\n\
                  \tsslVerify = true\n\
                  [http \"https://me:inline_tok2@github.com/\"] extraHeader = Authorization: \\\n\
                  \t\tBearer inline_tok3\n\
                  \tpostBuffer = 524288000\n";
    let clean = without_credentials(config, false);
    assert!(!clean.contains("inline_tok1"), "{clean}");
    assert!(!clean.contains("inline_tok2"), "{clean}");
    assert!(!clean.contains("inline_tok3"), "{clean}");
    assert!(!clean.contains("extraHeader"), "{clean}");
    assert!(clean.contains("[http]\n"), "{clean}");
    assert!(clean.contains("sslVerify = true"), "{clean}");
    assert!(clean.contains("[http \"https://github.com/\"]\n"), "{clean}");
    assert!(clean.contains("postBuffer = 524288000"), "{clean}");
}

#[test]
fn replace_refs_and_shallow_are_the_macs_only() {
    for p in [
        ".git/refs/replace/0123456789abcdef0123456789abcdef01234567",
        ".git/Refs/Replace/abc",
        ".git/shallow",
        ".git/info/grafts",
        ".git/modules/lib/refs/replace/abc",
        ".git/modules/libs/foo/shallow",
        // Git registers a replace ref by its last component, at any depth.
        ".git/refs/replace/logs/0123456789abcdef0123456789abcdef01234567",
        ".git/modules/lib/refs/replace/logs/0123456789abcdef0123456789abcdef01234567",
        ".git/modules/lib/refs/replace/refs/0123456789abcdef0123456789abcdef01234567",
        ".git/modules/lib/refs/replace/objects/ab",
    ] {
        assert_eq!(kind(p), GitKind::HostOnly, "{p}");
    }
    for p in [
        ".git/refs/heads/main",
        ".git/modules/lib/refs/heads/x",
        ".git/packed-refs",
    ] {
        assert_eq!(kind(p), GitKind::Ref, "{p}");
    }
}
