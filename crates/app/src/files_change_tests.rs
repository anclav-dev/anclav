use anclav_domain::{EntryName, FileRefusal, GuestPath, ProfileId, ProjectName};

use super::*;
use crate::fakes::{FakeLocal, FakeRuntime};

fn id() -> ProfileId {
    ProfileId::try_from("p".to_owned()).unwrap()
}

fn path(p: &str) -> GuestPath {
    GuestPath::try_from(p).unwrap()
}

fn entry(n: &str) -> EntryName {
    EntryName::try_from(n).unwrap()
}

/// A machine with the synced project `app`, an unsynced folder of `~/work`,
/// and links: to `~/work`, to the home, and one inside the project to `~/work`.
fn machine() -> FakeRuntime {
    let runtime = FakeRuntime::default();
    runtime.set_ready(&id());
    let mut guest = runtime.files.borrow_mut();
    for p in [
        "/home/dev/work",
        "/home/dev/work/app",
        "/home/dev/work/app/src",
        "/home/dev/work/app/app",
        "/home/dev/work/app/lnk",
        "/home/dev/work/app/lnk/app",
        "/home/dev/work/notes",
        "/home/dev/code",
        "/home/dev/code/work-link",
        "/home/dev/code/work-link/app",
        "/home/dev/code/home-link",
        "/home/dev/code/home-link/work",
    ] {
        guest.folders.insert(p.to_owned());
    }
    for link in [
        "/home/dev/work/app/lnk",
        "/home/dev/code/work-link",
        "/home/dev/code/home-link",
    ] {
        guest.links.insert(link.to_owned());
    }
    guest
        .files
        .insert("/home/dev/work/app/main.rs".to_owned(), b"fn main() {}".to_vec());
    drop(guest);
    runtime
}

fn changes(runtime: &FakeRuntime) -> Vec<&'static str> {
    let changing = ["files rename", "files move", "files delete"];
    let asked = runtime.files.borrow().asked.clone();
    asked.into_iter().filter(|a| changing.contains(a)).collect()
}

#[test]
fn project_roots_and_what_holds_them_never_change_and_nothing_is_asked() {
    let (runtime, host) = (machine(), FakeLocal::default());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let bound = [ProjectName::try_from("app".to_owned()).unwrap()];
    let before = runtime.files.borrow().folders.clone();
    for root in [
        "/home/dev/work/app",
        "/home/dev/work",
        "/home/dev",
        "/home",
        "/home/dev/code/work-link/app",
        "/home/dev/code/home-link/work",
        "/home/dev/work/app/lnk/app",
    ] {
        let renamed = files.rename(&id(), path(root), entry("old"), &bound);
        let moved = files.move_to(&id(), path(root), path("/home/dev/code/moved"), &bound);
        let deleted = files.delete(&id(), path(root), &bound);
        for refused in [renamed, moved, deleted] {
            assert!(
                matches!(refused, Err(AppError::File(FileRefusal::Denied))),
                "{root} must not change"
            );
        }
    }
    assert!(changes(&runtime).is_empty(), "nothing reached the machine");
    assert_eq!(runtime.files.borrow().folders, before);
}

#[test]
fn what_is_inside_a_project_and_elsewhere_still_changes() {
    let (runtime, host) = (machine(), FakeLocal::default());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let bound = [ProjectName::try_from("app".to_owned()).unwrap()];
    let main = path("/home/dev/work/app/main.rs");
    files.rename(&id(), main, entry("lib.rs"), &bound).unwrap();
    files
        .delete(&id(), path("/home/dev/work/app/lib.rs"), &bound)
        .unwrap();
    let (src, to) = (path("/home/dev/work/app/src"), path("/home/dev/work/app/source"));
    files.move_to(&id(), src, to, &bound).unwrap();
    // A folder of a project's name inside it, with no link on the way.
    files
        .rename(&id(), path("/home/dev/work/app/app"), entry("inner"), &bound)
        .unwrap();
    // A folder of `~/work` no project syncs, and a link itself (never what it leads to).
    files
        .rename(&id(), path("/home/dev/work/notes"), entry("old"), &bound)
        .unwrap();
    files
        .delete(&id(), path("/home/dev/code/work-link"), &bound)
        .unwrap();
    assert_eq!(
        changes(&runtime),
        [
            "files rename",
            "files delete",
            "files move",
            "files rename",
            "files rename",
            "files delete"
        ]
    );
    let guest = runtime.files.borrow();
    assert!(guest.folders.contains("/home/dev/work/app/source"));
    assert!(guest.folders.contains("/home/dev/work/app/inner"));
    assert!(guest.folders.contains("/home/dev/work/old"));
    assert!(guest.folders.contains("/home/dev/work/app"));
    assert!(!guest.files.contains_key("/home/dev/work/app/main.rs"));
}
