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
