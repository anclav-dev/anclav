use super::*;
use crate::tree::Hash;

fn file(content: u8, mtime_ns: i64) -> Entry {
    Entry::File {
        size: 1,
        mtime_ns,
        hash: Hash([content; 32]),
        exec: false,
    }
}

fn tree(entries: &[(&str, Entry)]) -> Tree {
    entries
        .iter()
        .map(|(p, e)| ((*p).to_owned(), e.clone()))
        .collect()
}

fn plan_of(base: &[(&str, Entry)], host: &[(&str, Entry)], guest: &[(&str, Entry)]) -> Plan {
    plan(&tree(base), &tree(host), &tree(guest), &BTreeSet::new(), 0)
}

fn send(to: Side, path: &str, entry: Entry, expect: Option<Entry>) -> Action {
    Action::Send {
        to,
        path: path.into(),
        entry,
        expect,
    }
}

#[test]
fn a_change_on_one_side_goes_to_the_other() {
    let p = plan_of(
        &[("a", file(1, 1)), ("gone", file(2, 1))],
        &[("a", file(3, 2)), ("new", file(4, 2))],
        &[("a", file(1, 1)), ("gone", file(2, 1))],
    );
    assert_eq!(
        p.files,
        [
            send(Side::Guest, "a", file(3, 2), Some(file(1, 1))),
            send(Side::Guest, "new", file(4, 2), None),
        ]
    );
    assert_eq!(
        p.deletes,
        [Action::Delete {
            on: Side::Guest,
            path: "gone".into(),
            expect: file(2, 1)
        }]
    );
    assert_eq!(p.conflicts(), 0);
}

#[test]
fn the_same_change_on_both_sides_only_updates_the_base() {
    let p = plan_of(&[("a", file(1, 1))], &[("a", file(2, 5))], &[("a", file(2, 9))]);
    assert_eq!(p.changes(), 0);
    assert_eq!(
        p.agree,
        [Action::Agree {
            path: "a".into(),
            entry: Some(file(2, 5))
        }]
    );
    let both_gone = plan_of(&[("a", file(1, 1))], &[], &[]);
    assert_eq!(
        both_gone.agree,
        [Action::Agree {
            path: "a".into(),
            entry: None
        }]
    );
    assert_eq!(
        plan_of(&[], &[("x", file(1, 1))], &[("x", file(1, 7))]).changes(),
        0
    );
}

#[test]
fn different_edits_keep_the_newer_in_place_and_the_other_as_a_copy() {
    let p = plan_of(
        &[("doc", file(1, 1))],
        &[("doc", file(2, 10))],
        &[("doc", file(3, 20))],
    );
    let copy = "doc.conflict-host-19700101-000000";
    assert_eq!(
        p.renames,
        [Action::Rename {
            on: Side::Host,
            path: "doc".into(),
            to: copy.into(),
            expect: file(2, 10)
        }]
    );
    assert_eq!(p.files, [send(Side::Host, "doc", file(3, 20), None)]);
    assert_eq!(p.copies, [send(Side::Guest, copy, file(2, 10), None)]);
    assert_eq!(p.conflicts(), 1);
}

#[test]
fn a_copy_name_already_taken_gets_a_number() {
    let taken = "doc.conflict-guest-19700101-000000";
    let p = plan_of(
        &[("doc", file(1, 1))],
        &[("doc", file(2, 20)), (taken, file(9, 1))],
        &[("doc", file(3, 10)), (taken, file(9, 1))],
    );
    assert!(matches!(&p.renames[0], Action::Rename { to, .. } if to == &format!("{taken}-2")));
}

#[test]
fn an_edit_wins_over_a_delete() {
    let p = plan_of(&[("a", file(1, 1))], &[], &[("a", file(2, 2))]);
    assert_eq!(p.files, [send(Side::Host, "a", file(2, 2), None)]);
    assert!(p.deletes.is_empty());
    let p = plan_of(&[("a", file(1, 1))], &[("a", file(2, 2))], &[]);
    assert_eq!(p.files, [send(Side::Guest, "a", file(2, 2), None)]);
}

#[test]
fn a_rename_is_a_delete_and_a_create() {
    let p = plan_of(
        &[("old.txt", file(1, 1))],
        &[("new.txt", file(1, 1))],
        &[("old.txt", file(1, 1))],
    );
    assert_eq!(p.files, [send(Side::Guest, "new.txt", file(1, 1), None)]);
    assert_eq!(
        p.deletes,
        [Action::Delete {
            on: Side::Guest,
            path: "old.txt".into(),
            expect: file(1, 1)
        }]
    );
}

#[test]
fn a_directory_beats_a_file_which_is_kept_as_a_copy() {
    let p = plan_of(
        &[],
        &[("x", Entry::Dir), ("x/in", file(1, 1))],
        &[("x", file(2, 5))],
    );
    let copy = "x.conflict-guest-19700101-000000";
    assert_eq!(
        p.renames,
        [Action::Rename {
            on: Side::Guest,
            path: "x".into(),
            to: copy.into(),
            expect: file(2, 5)
        }]
    );
    assert_eq!(p.dirs, [send(Side::Guest, "x", Entry::Dir, None)]);
    assert_eq!(p.files, [send(Side::Guest, "x/in", file(1, 1), None)]);
    assert_eq!(p.copies, [send(Side::Host, copy, file(2, 5), None)]);
}

#[test]
fn a_removed_directory_with_a_new_file_inside_comes_back() {
    let p = plan_of(
        &[("d", Entry::Dir), ("d/old", file(1, 1))],
        &[],
        &[("d", Entry::Dir), ("d/old", file(1, 1)), ("d/new", file(2, 2))],
    );
    assert_eq!(p.dirs, [send(Side::Host, "d", Entry::Dir, None)]);
    assert_eq!(p.files, [send(Side::Host, "d/new", file(2, 2), None)]);
    assert_eq!(
        p.deletes,
        [Action::Delete {
            on: Side::Guest,
            path: "d/old".into(),
            expect: file(1, 1)
        }]
    );
}

#[test]
fn removals_run_deepest_first_and_skipped_paths_are_left_alone() {
    let base = tree(&[
        ("d", Entry::Dir),
        ("d/e", Entry::Dir),
        ("d/e/f", file(1, 1)),
        ("held", file(2, 1)),
    ]);
    let guest = base.clone();
    let skip: BTreeSet<String> = ["held".to_owned()].into();
    let p = plan(&base, &Tree::new(), &guest, &skip, 0);
    let order: Vec<&str> = p
        .deletes
        .iter()
        .map(|a| match a {
            Action::Delete { path, .. } => path.as_str(),
            _ => "",
        })
        .collect();
    assert_eq!(order, ["d/e/f", "d/e", "d"]);
}

#[test]
fn an_unreadable_directory_does_not_look_deleted() {
    let base = tree(&[("d", Entry::Dir), ("d/f", file(1, 1))]);
    let host = tree(&[("d", Entry::Dir)]);
    let skip: BTreeSet<String> = ["d".to_owned()].into();
    assert_eq!(plan(&base, &host, &base, &skip, 0).changes(), 0);
}
