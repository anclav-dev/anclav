use super::*;

fn file(size: u64) -> Entry {
    Entry::File {
        size,
        mtime_ns: 1,
        hash: Hash([1; 32]),
        exec: false,
    }
}

#[test]
fn names_the_mac_cannot_tell_apart_stay_in_the_guest() {
    let host: Tree = [("src".into(), Entry::Dir)].into();
    // "é" composed and decomposed, and a second case of an existing name.
    let guest: Tree = [
        ("src".into(), Entry::Dir),
        ("SRC".into(), Entry::Dir),
        ("caf\u{e9}".into(), file(1)),
        ("cafe\u{301}".into(), file(1)),
    ]
    .into();
    let no = HashMap::new();
    let sides = Sides {
        base: &Tree::new(),
        host: &host,
        guest: &guest,
        host_folds: &Folds::of(&host),
        guest_folds: &Folds::of(&guest),
        host_only: &[],
        accepted: &no,
    };
    let mut marks = Marks::default();
    let (skip, _) = classify(guest.keys(), &sides, &Limits::default(), &mut marks);
    assert!(skip.contains("SRC") && !skip.contains("src"));
    // Both cafés stay in the guest until one is renamed.
    assert_eq!(skip.len(), 3, "{skip:?}");
    assert_eq!(marks.clash.len(), 3);
}

#[test]
fn host_only_paths_go_to_the_guest_and_never_back() {
    let host: Tree = [(".git/config".into(), file(10))].into();
    let mut changed = file(11);
    if let Entry::File { hash, .. } = &mut changed {
        *hash = Hash([2; 32]);
    }
    let guest: Tree = [
        (".git/config".into(), changed),
        (".git/hooks/pre-commit".into(), file(5)),
    ]
    .into();
    let no = HashMap::new();
    let sides = Sides {
        base: &Tree::new(),
        host: &host,
        guest: &guest,
        host_folds: &Folds::of(&host),
        guest_folds: &Folds::of(&guest),
        host_only: &[],
        accepted: &no,
    };
    let mut marks = Marks::default();
    let paths: BTreeSet<String> = host.keys().chain(guest.keys()).cloned().collect();
    let (skip, sends) = classify(paths.iter(), &sides, &Limits::default(), &mut marks);
    assert_eq!(skip.len(), 2);
    assert!(matches!(&sends[..], [Action::Send { to: Side::Guest, path, .. }] if path == ".git/config"));
    assert!(marks.guest_held.contains(".git/hooks/pre-commit"));
    let limits = Limits {
        max_file: 10,
        ..Limits::default()
    };
    let big: Tree = [("big.bin".into(), file(11))].into();
    let sides = Sides { host: &big, ..sides };
    let (skip, _) = classify(big.keys(), &sides, &limits, &mut marks);
    assert!(skip.contains("big.bin") && marks.too_large.contains("big.bin"));
}

/// The guest takes what was sent to it.
fn deliver(sends: &[Action], marks: &mut Marks) {
    for a in sends {
        if let Action::Send { path, entry, .. } = a {
            marks.given_to_guest(path, entry);
        }
    }
}

/// One cycle over both trees' paths; the sends to the guest.
fn cycle(host: &Tree, guest: &Tree, marks: &mut Marks) -> Vec<Action> {
    let no = HashMap::new();
    let sides = Sides {
        base: &Tree::new(),
        host,
        guest,
        host_folds: &Folds::of(host),
        guest_folds: &Folds::of(guest),
        host_only: &[],
        accepted: &no,
    };
    let paths: BTreeSet<String> = host.keys().chain(guest.keys()).cloned().collect();
    classify(paths.iter(), &sides, &Limits::default(), marks).1
}

fn file_with(byte: u8) -> Entry {
    let mut f = file(10);
    if let Entry::File { hash, .. } = &mut f {
        *hash = Hash([byte; 32]);
    }
    f
}

#[test]
fn a_guest_change_to_what_only_the_host_gives_is_undone_and_told() {
    let settings = ".vscode/settings.json";
    let given: Tree = [(settings.into(), file_with(1))].into();
    let mut marks = Marks::default();
    assert!(cycle(&given, &given, &mut marks).is_empty());
    // The host changes it: sent, nothing to tell.
    let newer: Tree = [(settings.into(), file_with(2))].into();
    let sent = cycle(&newer, &given, &mut marks);
    assert_eq!(sent.len(), 1);
    deliver(&sent, &mut marks);
    assert!(marks.put_back.is_empty());
    // The guest changes what it was given: sent back, and told once it is.
    let edited: Tree = [(settings.into(), file_with(3))].into();
    let sent = cycle(&newer, &edited, &mut marks);
    assert_eq!(sent.len(), 1);
    assert!(marks.put_back.is_empty(), "not before the guest has it");
    deliver(&sent, &mut marks);
    assert!(marks.put_back.contains(settings));
}

#[test]
fn a_send_the_guest_refused_is_not_taken_for_given() {
    let settings = ".vscode/settings.json";
    let own: Tree = [(settings.into(), file_with(1))].into();
    let host: Tree = [(settings.into(), file_with(2))].into();
    let mut marks = Marks::default();
    // The guest refuses it (it changed the file meanwhile): nothing given.
    assert_eq!(cycle(&host, &own, &mut marks).len(), 1);
    assert!(marks.given.is_empty());
    // Next cycle the guest still has its own file: sent again, and nothing
    // of the guest's was put back.
    let sent = cycle(&host, &own, &mut marks);
    deliver(&sent, &mut marks);
    assert!(
        marks.put_back.is_empty(),
        "the guest was never given another version"
    );
    assert_eq!(marks.given.get(settings), Some(&file_with(2)));
}

#[test]
fn guest_symlinks_at_review_and_git_ancestors_are_held_not_synced() {
    let host: Tree = [(".git".into(), Entry::Dir)].into();
    let guest: Tree = [
        (".git".into(), Entry::Dir),
        (".claude".into(), Entry::Symlink { target: "x".into() }),
        (
            ".git/objects".into(),
            Entry::Symlink {
                target: "../x".into(),
            },
        ),
        ("x/settings.json".into(), file(12)),
    ]
    .into();
    let no = HashMap::new();
    let sides = Sides {
        base: &Tree::new(),
        host: &host,
        guest: &guest,
        host_folds: &Folds::of(&host),
        guest_folds: &Folds::of(&guest),
        host_only: &[],
        accepted: &no,
    };
    let mut marks = Marks::default();
    let paths: BTreeSet<String> = host.keys().chain(guest.keys()).cloned().collect();
    let (skip, sends) = classify(paths.iter(), &sides, &Limits::default(), &mut marks);
    assert!(skip.contains(".claude"), "symlink at .claude must be skipped");
    assert!(
        skip.contains(".git/objects"),
        "symlink at .git/objects must be skipped"
    );
    assert!(marks.guest_held.contains(".claude"));
    assert!(marks.guest_held.contains(".git/objects"));
    assert!(sends.is_empty());
    assert!(!skip.contains("x/settings.json"));
}

#[test]
fn stated_sizes_add_up_without_wrapping_and_skipped_files_do_not_count() {
    let mut tree = Tree::new();
    tree.insert("a".into(), file(u64::MAX - 10));
    tree.insert("b".into(), file(100));
    assert_eq!(
        total(&tree, u64::MAX),
        u64::MAX,
        "saturates, never wraps to small"
    );
    tree.insert("huge".into(), file(u64::MAX - 1024));
    assert_eq!(total(&tree, 1 << 30), 100, "only what syncs counts");
    let limits = Limits::default();
    assert!(total(&tree, u64::MAX) > limits.max_total);
}
