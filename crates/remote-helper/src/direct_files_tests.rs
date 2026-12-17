use std::fs;
use std::path::Path;

use anclav_domain::{EntryName, FileAnswer, FileAsk, FileRefusal, GuestPath};

use super::DirectFiles;

fn path(p: &Path) -> GuestPath {
    GuestPath::try_from(p.to_str().unwrap()).unwrap()
}

#[test]
fn a_move_goes_to_another_folder_never_over_an_entry_never_into_itself() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    fs::create_dir_all(home.join("code/app")).unwrap();
    fs::write(home.join("code/app/main.rs"), "fn main() {}").unwrap();
    // An empty folder made where the move goes is never replaced.
    fs::create_dir_all(home.join("work/taken")).unwrap();
    let mut files = DirectFiles::new(home.clone());
    let mut mv = |from: &str, to: &str| {
        files.handle(FileAsk::Move {
            path: path(&home.join(from)),
            to: path(&home.join(to)),
        })
    };
    assert_eq!(mv("code/app", "work/taken"), Err(FileRefusal::Exists));
    assert_eq!(mv("code/app", "code/app/inner"), Err(FileRefusal::Denied));
    assert_eq!(mv("code/app", "work/app"), Ok(FileAnswer::Done));
    assert!(home.join("work/app/main.rs").exists());
    assert!(!home.join("code/app").exists());
    assert!(home.join("work/taken").is_dir());
}

#[test]
fn the_root_tmp_and_the_home_are_never_renamed_moved_or_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    fs::create_dir_all(home.join("work")).unwrap();
    let mut files = DirectFiles::new(home.clone());
    let new_name = EntryName::try_from("other").unwrap();
    for protected in [
        home.clone(),
        Path::new("/").to_owned(),
        Path::new("/tmp").to_owned(),
    ] {
        let p = path(&protected);
        let asks = [
            FileAsk::Rename {
                path: p.clone(),
                to: new_name.clone(),
            },
            FileAsk::Move {
                path: p.clone(),
                to: path(&home.join("work/moved")),
            },
            FileAsk::Move {
                path: path(&home.join("work")),
                to: p.clone(),
            },
            FileAsk::Delete { path: p },
        ];
        for ask in asks {
            let what = format!("{ask:?}");
            assert_eq!(files.handle(ask), Err(FileRefusal::Denied), "{what}");
        }
    }
    assert!(home.join("work").is_dir());
}

#[test]
fn a_rename_never_replaces_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    fs::create_dir_all(home.join("a")).unwrap();
    fs::create_dir_all(home.join("b")).unwrap();
    let mut files = DirectFiles::new(home.clone());
    let rename = |files: &mut DirectFiles, to: &str| {
        files.handle(FileAsk::Rename {
            path: path(&home.join("a")),
            to: EntryName::try_from(to).unwrap(),
        })
    };
    assert_eq!(rename(&mut files, "b"), Err(FileRefusal::Exists));
    assert_eq!(rename(&mut files, "c"), Ok(FileAnswer::Done));
    assert!(home.join("b").is_dir() && home.join("c").is_dir());
}
