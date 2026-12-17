use anclav_domain::{FileRefusal, GuestPath, ProfileId, ProjectName};

use super::*;
use crate::fakes::{FakeLocal, FakeRuntime};

fn id() -> ProfileId {
    ProfileId::try_from("p".to_owned()).unwrap()
}

fn path(p: &str) -> GuestPath {
    GuestPath::try_from(p).unwrap()
}

fn name(n: &str) -> ProjectName {
    ProjectName::try_from(n.to_owned()).unwrap()
}

fn running() -> FakeRuntime {
    let r = FakeRuntime::default();
    r.set_ready(&id());
    r
}

fn folders(runtime: &FakeRuntime, paths: &[&str]) {
    let mut files = runtime.files.borrow_mut();
    for p in paths {
        files.folders.insert((*p).to_owned());
    }
}

#[test]
fn only_folders_no_project_syncs_are_offered_each_with_a_free_project_name() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(
        &runtime,
        &[
            "/home/dev/work",
            "/home/dev/work/app",
            "/home/dev/work/site",
            "/home/dev/work/.cache",
            "/home/dev/work/My App",
            "/home/dev/work/My-App",
        ],
    );
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/home/dev/work/notes.txt".to_owned(), b"n".to_vec());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let found = files.work_folders(&id(), &[name("site")]).unwrap();
    let seen: Vec<(&str, &str)> = found
        .iter()
        .map(|f| (f.path.as_str(), f.project.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("/home/dev/work/My App", "My-App-2"),
            ("/home/dev/work/My-App", "My-App"),
            ("/home/dev/work/app", "app"),
        ]
    );
}

#[test]
fn no_work_folder_offers_nothing_and_a_stopped_machine_says_so() {
    let (runtime, host) = (running(), FakeLocal::default());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    assert!(files.work_folders(&id(), &[]).unwrap().is_empty());
    let stopped = FakeRuntime::default();
    let files = FileService {
        runtime: &stopped,
        host: &host,
    };
    assert!(matches!(
        files.work_folders(&id(), &[]),
        Err(AppError::NotRunning(_))
    ));
}

#[test]
fn a_folder_elsewhere_moves_into_work_which_is_made_when_missing() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(&runtime, &["/home/dev/code", "/home/dev/code/app"]);
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/home/dev/code/app/main.rs".to_owned(), b"fn main() {}".to_vec());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let at = files
        .into_work(&id(), &path("/home/dev/code/app"), &name("app"), &[])
        .unwrap();
    assert_eq!(at.as_str(), "/home/dev/work/app");
    let guest = runtime.files.borrow();
    assert!(guest.folders.contains("/home/dev/work"));
    assert!(guest.files.contains_key("/home/dev/work/app/main.rs"));
    assert!(!guest.folders.contains("/home/dev/code/app"));
}

#[test]
fn a_folder_already_in_work_stays_and_an_unsafe_move_is_refused() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(&runtime, &["/home/dev/work/app/src", "/home/dev/work/app"]);
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let here = files
        .into_work(&id(), &path("/home/dev/work/app"), &name("app"), &[])
        .unwrap();
    assert_eq!(here.as_str(), "/home/dev/work/app");
    for from in [
        "/home/dev",
        "/home/dev/work",
        "/home",
        "/home/dev/work/app/src",
        "/tmp",
        "/",
    ] {
        let refused = files.into_work(&id(), &path(from), &name("x"), &[]);
        assert!(
            matches!(refused, Err(AppError::File(FileRefusal::Denied))),
            "{from} must not move"
        );
    }
}

#[test]
fn a_taken_name_in_work_is_refused_not_replaced() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(
        &runtime,
        &["/home/dev/work/app", "/home/dev/code", "/home/dev/code/app"],
    );
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let refused = files.into_work(&id(), &path("/home/dev/code/app"), &name("app"), &[]);
    assert!(matches!(refused, Err(AppError::File(FileRefusal::Exists))));
    assert!(runtime.files.borrow().folders.contains("/home/dev/code/app"));
}

#[test]
fn a_synced_project_its_insides_and_links_are_refused_and_nothing_moves() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(
        &runtime,
        &[
            "/home/dev/work",
            "/home/dev/work/app",
            "/home/dev/work/app/src",
            "/home/dev/code",
            "/home/dev/code/app-link",
            "/home/dev/code/app-link/src",
            "/home/dev/work/linked",
        ],
    );
    {
        let mut guest = runtime.files.borrow_mut();
        guest.links.insert("/home/dev/code/app-link".to_owned());
        guest.links.insert("/home/dev/work/linked".to_owned());
    }
    let before = runtime.files.borrow().folders.clone();
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let bound = [name("app")];
    for from in [
        "/home/dev/work/app",
        "/home/dev/work/app/src",
        "/home/dev/code/app-link",
        "/home/dev/code/app-link/src",
        "/home/dev/work/linked",
    ] {
        let checked = files.may_become_project(&id(), &path(from), &bound);
        assert!(
            matches!(checked, Err(AppError::File(FileRefusal::Denied))),
            "{from} must not become a project"
        );
        let refused = files.into_work(&id(), &path(from), &name("app-2"), &bound);
        assert!(
            matches!(refused, Err(AppError::File(FileRefusal::Denied))),
            "{from} must not move"
        );
    }
    assert_eq!(runtime.files.borrow().folders, before, "nothing moved");
    assert!(
        files
            .may_become_project(&id(), &path("/home/dev/code"), &bound)
            .is_ok()
    );
}

#[test]
fn a_failed_binding_puts_the_folder_back_where_it_was() {
    let (runtime, host) = (running(), FakeLocal::default());
    folders(&runtime, &["/home/dev/code", "/home/dev/code/app"]);
    runtime
        .files
        .borrow_mut()
        .files
        .insert("/home/dev/code/app/main.rs".to_owned(), b"fn main() {}".to_vec());
    let files = FileService {
        runtime: &runtime,
        host: &host,
    };
    let failed: Result<(), AppError> =
        files.into_work_then(&id(), &path("/home/dev/code/app"), &name("app"), &[], || {
            assert!(runtime.files.borrow().folders.contains("/home/dev/work/app"));
            Err(AppError::File(FileRefusal::Failed))
        });
    assert!(failed.is_err());
    let guest = runtime.files.borrow();
    assert!(guest.files.contains_key("/home/dev/code/app/main.rs"));
    assert!(!guest.folders.contains("/home/dev/work/app"));
    drop(guest);
    let bound = files.into_work_then(&id(), &path("/home/dev/code/app"), &name("app"), &[], || Ok(7));
    assert_eq!(bound.unwrap(), 7);
    assert!(runtime.files.borrow().folders.contains("/home/dev/work/app"));
}
