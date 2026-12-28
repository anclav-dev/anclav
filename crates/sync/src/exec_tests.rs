use std::path::Path;

use super::*;
use crate::classify::Limits;
use crate::engine::{Project, Stop};
use crate::retry::Refused;

fn test_engine(dir: &Path) -> Engine {
    Engine::new(Project {
        name: "p".to_owned(),
        host_dir: dir.join("host"),
        guest_dir: "/home/u/work/p".to_owned(),
        ignore: Vec::new(),
        markers: Vec::new(),
        state_file: dir.join("state.json"),
        binding: "b".to_owned(),
        limits: Limits::default(),
        keep_git_identity: false,
        unsynced_marker: None,
    })
}

#[test]
fn record_ok_clears_lasting_refusal_status_and_retry_timer() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("host")).unwrap();
    let mut engine = test_engine(tmp.path());
    let eacces = format!("Permission denied (os error {})", libc::EACCES);
    let cases = [
        (Side::Guest, "No space left on device (os error 28)", Refused::DiskFull),
        (Side::Host, eacces.as_str(), Refused::NotWritable),
    ];
    for (to, why, kind) in cases {
        let action = Action::Send {
            to,
            path: "ro/file.txt".to_owned(),
            entry: Entry::Dir,
            expect: None,
        };
        let mut track = CycleTrack::default();
        assert!(!engine.record(&action, Err(why.to_owned()), &mut track));
        engine.report(1, false);
        assert!(matches!(
            engine.status().error,
            Some(Stop::Refused(ref t)) if t.path == "ro/file.txt" && t.kind == kind
        ));
        assert!(engine.retries.told().is_some());
        assert!(engine.next_try().is_some());

        assert!(engine.record(&action, Ok(None), &mut track));
        engine.report(0, false);
        assert_eq!(engine.retries.told(), None);
        assert_eq!(engine.next_try(), None);
        assert_eq!(engine.status().error, None);
    }
}

#[test]
fn record_delete_clears_descendant_retries_and_kept_folder_clears_stale_retry() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("host")).unwrap();
    let mut engine = test_engine(tmp.path());
    let mut track = CycleTrack::default();

    let send_child = Action::Send {
        to: Side::Guest,
        path: "dir/sub.txt".to_owned(),
        entry: Entry::Dir,
        expect: None,
    };
    assert!(!engine.record(
        &send_child,
        Err("No space left on device (os error 28)".to_owned()),
        &mut track,
    ));
    assert!(engine.retries.told().is_some());

    let del_dir = Action::Delete {
        on: Side::Guest,
        path: "dir".to_owned(),
        expect: Entry::Dir,
    };
    assert!(engine.record(&del_dir, Ok(None), &mut track));
    engine.report(0, false);
    assert_eq!(engine.retries.told(), None);
    assert_eq!(engine.next_try(), None);
    assert_eq!(engine.status().error, None);

    let send_dir = Action::Send {
        to: Side::Host,
        path: "kept".to_owned(),
        entry: Entry::Dir,
        expect: None,
    };
    assert!(!engine.record(
        &send_dir,
        Err(format!("Permission denied (os error {})", libc::EACCES)),
        &mut track,
    ));
    assert!(engine.retries.told().is_some());
    assert!(!engine.record(&send_dir, Err(KEPT_FOLDER.to_owned()), &mut track));
    engine.report(1, false);
    assert_eq!(engine.retries.told(), None);
    assert_eq!(engine.next_try(), None);
    assert_eq!(engine.status().error, None);
}

#[test]
fn local_copies_only_use_matching_files_on_the_receiving_side() {
    let file = |n| Entry::File {
        size: 1,
        mtime_ns: 0,
        hash: Hash([n; 32]),
        exec: false,
    };
    let tree = Tree::from([
        ("src/a".into(), file(1)),
        ("src/b".into(), file(2)),
        ("src/c".into(), file(3)),
        ("sub/.GIT/config".into(), file(1)),
        ("sub/.git/gitdir".into(), file(4)),
    ]);
    let send = |to, n| Action::Send {
        to,
        path: format!("new/{n}"),
        entry: file(n),
        expect: None,
    };
    let phases = [
        vec![send(Side::Host, 1), send(Side::Guest, 2)],
        vec![send(Side::Host, 4)],
    ];
    assert_eq!(
        by_hash(&tree, Side::Host, &phases),
        HashMap::from([(Hash([1; 32]), "src/a".to_owned())])
    );
    assert_eq!(
        by_hash(&tree, Side::Guest, &phases),
        HashMap::from([(Hash([2; 32]), "src/b".to_owned())])
    );
    assert!(by_hash(&tree, Side::Guest, &phases[1..]).is_empty());
}
