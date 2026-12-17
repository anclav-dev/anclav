//! Repositories inside repositories, as the guest may make them look.

use super::*;

#[test]
fn a_repository_the_guest_fakes_inside_another_holds_more_never_less() {
    // The guest made `HEAD`, `objects` and `refs` inside `refs/replace/` (of the
    // project's `.git`, a submodule's and a bare repository's), and a repository
    // around a real one, so that each looks like a repository of its own.
    let repo = |d: &str| {
        matches!(
            d,
            ".git/refs/replace"
                | ".git/modules/lib"
                | ".git/modules/lib/refs/replace"
                | "tools/r.git"
                | "tools/r.git/refs/replace"
                | "o"
                | "o/logs/r"
        )
    };
    let ctx = GitContext {
        is_repo: Some(&repo),
        host_only: &[],
    };
    for p in [
        ".git/refs/replace/logs/0123456789abcdef0123456789abcdef01234567",
        ".git/refs/replace/objects/0123456789abcdef0123456789abcdef01234567",
        ".git/refs/replace/refs/k",
        ".git/modules/lib/refs/replace/logs/0123456789abcdef0123456789abcdef01234567",
        "tools/r.git/refs/replace/logs/0123456789abcdef0123456789abcdef01234567",
        "tools/r.git/refs/replace/objects/x",
        // A real repository inside a fake one keeps its own rules.
        "o/logs/r/config",
        "o/logs/r/refs/replace/x",
        "o/logs/r/shallow",
    ] {
        assert_eq!(git_kind(p, EntryKind::File, &ctx), GitKind::HostOnly, "{p}");
    }
    assert_eq!(
        git_kind(".git/modules/lib/refs/heads/x", EntryKind::File, &ctx),
        GitKind::Ref
    );
    assert_eq!(
        git_kind(
            ".git/modules/lib/objects/01/23456789abcdef0123456789abcdef01234567",
            EntryKind::File,
            &ctx
        ),
        GitKind::Object
    );
}
