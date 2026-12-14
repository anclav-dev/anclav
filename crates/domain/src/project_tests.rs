use super::*;

fn project(name: &str, path: &str) -> Project {
    Project::new(
        ProjectName::try_from(name.to_owned()).unwrap(),
        path.into(),
        vec![],
        name.into(),
    )
    .unwrap()
}

#[test]
fn names_are_plain_and_come_from_folders() {
    assert_eq!(
        ProjectName::from_folder(Path::new("/x/My App"), |_| false).as_str(),
        "My-App"
    );
    for bad in ["", ".hidden", "a/b", "a b", &"x".repeat(65)] {
        assert!(ProjectName::try_from(bad.to_owned()).is_err(), "{bad}");
    }
    assert!(
        Project::new(
            ProjectName::try_from("a".to_owned()).unwrap(),
            "rel".into(),
            vec![],
            "b".into()
        )
        .is_err()
    );
    assert_eq!(project("web", "/w").guest_path("dev"), "/home/dev/work/web");
}

#[test]
fn the_home_its_parents_the_data_and_key_folders_are_refused() {
    let g = FolderGuard {
        home: "/Users/me".into(),
        data_dir: "/Users/me/Library/Application Support/Anclav".into(),
    };
    for bad in [
        "/",
        "/Users",
        "/Users/me",
        "/Users/me/.ssh",
        "/Users/me/.gnupg/sub",
        "/Users/me/.aws",
        "/Users/me/.config/gh",
        "/Users/me/Library/Application Support",
        "/Users/me/library/Keychains",
        "/Users/me/Library/Application Support/Anclav/profiles",
        "/etc",
        "/etc/ssh",
        "/private",
        "/private/etc",
        "/private/var",
        "/var",
        "/System",
        "/System/Library",
        "/system",
        "/SYSTEM/Library/CoreServices",
        "/Library",
        "/library",
        "/LIBRARY/Keychains",
        "/ETC/ssh",
        "/Private/Etc",
        "/USR/bin",
        "/users/me",
        "/users/me/.ssh",
        "/Users/ME/library/Keychains",
        "/users/me/library/application support/anclav",
        "/usr/bin",
        "/bin",
        "/sbin",
        "/root",
        "/private/var/db",
    ] {
        assert!(g.check(Path::new(bad)).is_err(), "{bad}");
    }
    for ok in [
        "/Users/me/code/app",
        "/Users/me/Libraryish",
        "/Volumes/Work/app",
        "/tmp/untrusted-repo",
        "/private/tmp/untrusted-repo",
        "/private/var/folders/ab/cd/T/repo",
    ] {
        assert!(g.check(Path::new(ok)).is_ok(), "{ok}");
    }
}

#[test]
fn mcp_guard_restricts_to_home_and_blocks_personal_folders() {
    let g = FolderGuard {
        home: "/Users/me".into(),
        data_dir: "/Users/me/Library/Application Support/Anclav".into(),
    };
    for outside in [
        "/Volumes/Work/app",
        "/Applications/Xcode.app",
        "/opt/homebrew/src",
        "/tmp/repo",
        "/Users/other/code",
    ] {
        assert_eq!(
            g.check_mcp(Path::new(outside)),
            Err(ProjectError::Forbidden(
                outside.to_owned(),
                Forbidden::OutsideHome
            )),
            "{outside}"
        );
    }
    for personal in [
        "/Users/me/Desktop",
        "/Users/me/Desktop/notes",
        "/Users/me/desktop/sub",
        "/Users/me/Documents",
        "/Users/me/Documents/tax",
        "/Users/me/Downloads/archive",
        "/Users/me/Pictures/family",
        "/Users/me/Movies/clips",
        "/Users/me/Music/tracks",
    ] {
        assert_eq!(
            g.check_mcp(Path::new(personal)),
            Err(ProjectError::Forbidden(
                personal.to_owned(),
                Forbidden::PersonalFolder
            )),
            "{personal}"
        );
    }
    for ok in [
        "/Users/me/Code/my-app",
        "/Users/me/workspace/repo",
        "/Users/me/DesktopApp/src",
    ] {
        assert!(g.check_mcp(Path::new(ok)).is_ok(), "{ok}");
    }
}

#[test]
fn a_folder_in_any_script_gives_a_readable_unique_name() {
    let name = |folder: &str, taken: &[&str]| {
        ProjectName::from_folder(Path::new(folder), |n| taken.contains(&n.as_str())).to_string()
    };
    assert_eq!(name("/Users/me/Мой проект", &[]), "Moi-proekt");
    assert_eq!(name("/Users/me/my_app.v2", &[]), "my_app.v2");
    assert_eq!(name("/Users/me/.dots", &[]), "dots");
    assert_eq!(name("/Users/me/--x--", &[]), "x");
    assert_eq!(name("/Users/me/---", &[]), "project");
    assert_eq!(name("/Users/me/web", &["web", "web-2"]), "web-3");
    assert_eq!(
        name(&format!("/Users/me/{}", "z".repeat(80)), &[]).len(),
        NAME_MAX
    );
}

#[test]
fn names_and_folders_do_not_overlap() {
    let mut all = vec![project("web", "/Users/me/web")];
    assert_eq!(
        add_project(&mut all, project("web", "/Users/me/other")),
        Err(ProjectError::NameTaken("web".into()))
    );
    assert!(add_project(&mut all, project("inner", "/Users/me/web/sub")).is_err());
    assert!(add_project(&mut all, project("outer", "/Users/me")).is_err());
    add_project(&mut all, project("webby", "/Users/me/webby")).unwrap();
    assert_eq!(all.len(), 2);
}
