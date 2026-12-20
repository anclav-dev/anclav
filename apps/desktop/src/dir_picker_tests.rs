use super::*;

#[test]
fn tilde_expansion_resolves_home_and_rejects_nul_or_relative() {
    let h = Path::new("/Users/tester");
    let exp = |s| expand_tilde(s, h);
    assert_eq!(exp("~").unwrap(), PathBuf::from("/Users/tester"));
    assert_eq!(
        exp("~/Code/app").unwrap(),
        PathBuf::from("/Users/tester/Code/app")
    );
    assert_eq!(exp(" /Volumes/Work ").unwrap(), PathBuf::from("/Volumes/Work"));
    for bad in ["", "   ", "relative/path", "~/bad\0path", "/tmp/\0x"] {
        assert_eq!(exp(bad).unwrap_err().code, Code::ProjectFolder);
    }
}

#[test]
fn listing_returns_directories_only_filters_hidden_and_detects_git_repos() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let code = home.join("Code");
    for sub in ["zeta", "Beta/.git", "alpha/.git", ".hidden-dir", "worktree-repo"] {
        fs::create_dir_all(code.join(sub)).unwrap();
    }
    fs::write(code.join("notes.txt"), "secret").unwrap();
    // A git worktree uses a `.git` file rather than a directory.
    fs::write(code.join("worktree-repo/.git"), "gitdir: ../main/.git").unwrap();

    let listed = list_dirs_at(None, false, &home).unwrap();
    assert_eq!(listed.current, code.display().to_string());
    assert_eq!(listed.display_current, "~/Code");
    assert_eq!(listed.parent, Some(home.display().to_string()));
    assert_eq!(listed.quick_roots.len(), 2);
    let names: Vec<(&str, bool)> = listed.entries.iter().map(|e| (&*e.name, e.is_git_repo)).collect();
    let expected = [
        ("alpha", true),
        ("Beta", true),
        ("worktree-repo", true),
        ("zeta", false),
    ];
    assert_eq!(names, expected);
    assert!(!listed.truncated);

    let with_hidden = list_dirs_at(Some("~/Code"), true, &home).unwrap();
    assert!(with_hidden.entries.iter().any(|e| e.name == ".hidden-dir"));
    assert!(!with_hidden.entries.iter().any(|e| e.name == "notes.txt"));
}

#[test]
fn listing_caps_entries_at_five_hundred() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let many = home.join("many");
    fs::create_dir_all(&many).unwrap();
    for i in 0..(MAX_ENTRIES + 15) {
        fs::create_dir(many.join(format!("dir-{i:04}"))).unwrap();
    }
    let listed = list_dirs_at(Some("~/many"), false, &home).unwrap();
    assert_eq!(listed.entries.len(), MAX_ENTRIES);
    assert!(listed.truncated);
    assert_eq!(listed.entries[0].name, "dir-0000");
}

#[test]
fn choose_refuses_root_system_dirs_case_insensitively_dot_secrets_and_anclav_home() {
    let data = "/Users/me/Library/Application Support/Anclav";
    let guard = FolderGuard {
        home: PathBuf::from("/Users/me"),
        data_dir: PathBuf::from(data),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };
    let refused = [
        ("/", Code::ProjectHome),
        ("/Users", Code::ProjectHome),
        ("/Users/me", Code::ProjectHome),
        ("/System", Code::ProjectKeys),
        ("/system", Code::ProjectKeys),
        ("/System/Library", Code::ProjectKeys),
        ("/Library", Code::ProjectKeys),
        ("/LIBRARY/Preferences", Code::ProjectKeys),
        ("/private", Code::ProjectKeys),
        ("/Private/etc", Code::ProjectKeys),
        ("/Users/me/.ssh", Code::ProjectKeys),
        ("/Users/me/.SSH", Code::ProjectKeys),
        ("/Users/me/.gnupg", Code::ProjectKeys),
        ("/Users/me/.aws", Code::ProjectKeys),
        ("/Users/me/Library/Keychains", Code::ProjectKeys),
        ("/Users/me/library/keychains", Code::ProjectKeys),
        (data, Code::ProjectOwnData),
        (
            "/Users/me/Library/Application Support/Anclav/profiles",
            Code::ProjectOwnData,
        ),
    ];
    for (path, expected) in refused {
        let err = check_allowed_dir(Path::new(path), &guard).unwrap_err();
        assert_eq!(err.code, expected, "path {path}");
    }
    for ok in [
        "/Users/me/Code/app",
        "/Users/me/Projects/demo",
        "/Volumes/Work/repo",
    ] {
        assert!(check_allowed_dir(Path::new(ok), &guard).is_ok(), "path {ok}");
    }
}

#[cfg(unix)]
#[test]
fn choose_refuses_symlink_pointing_to_system_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let layout = Layout::new(home.join("anclav-data"));
    let target = if Path::new("/System").is_dir() {
        Path::new("/System")
    } else {
        Path::new("/etc")
    };
    let link = home.join("innocent-project");
    std::os::unix::fs::symlink(target, &link).unwrap();
    let err = validate_chosen_dir("~/innocent-project", &layout, &home).unwrap_err();
    assert_eq!(err.code, Code::ProjectKeys);
}

#[test]
fn choose_refuses_files_and_missing_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    fs::write(home.join("readme.md"), "hi").unwrap();
    let layout = Layout::new(home.join("anclav-data"));
    let check = |p| validate_chosen_dir(p, &layout, &home).unwrap_err().code;
    assert_eq!(check("~/readme.md"), Code::NotAFolder);
    assert_eq!(check("~/does-not-exist"), Code::Missing);
}

#[test]
fn quick_roots_cap_at_five_and_listing_serializes_as_camel_case() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    for name in QUICK_ROOT_NAMES {
        fs::create_dir(home.join(name)).unwrap();
    }
    let listed = list_dirs_at(Some("~"), false, &home).unwrap();
    assert_eq!(listed.quick_roots.len(), MAX_QUICK_ROOTS);
    let json = serde_json::to_value(&listed).unwrap();
    assert_eq!(json["displayCurrent"], "~");
    assert!(json["quickRoots"].is_array());
    assert!(json["entries"][0].get("isGitRepo").is_some());
}

#[test]
fn choose_guards_alternate_windows_host_home_and_ssh_dir() {
    let guard = FolderGuard {
        home: PathBuf::from("/mnt/c/Users/Alice"),
        data_dir: PathBuf::from("/home/anclav/.local/share/anclav"),
        personal: Vec::new(),
        extra_forbidden: vec![
            PathBuf::from("/home/anclav"),
            PathBuf::from("/mnt/c/Users/Alice/AppData"),
            PathBuf::from("/mnt/c/Users/Alice/AppData/Local/anclav"),
        ],
    };
    for (path, expected) in [
        ("/mnt/c/Users/Alice", Code::ProjectHome),
        ("/mnt/c/Users/Alice/.ssh", Code::ProjectKeys),
        ("/mnt/c/Users/Alice/AppData/Local/anclav", Code::ProjectOwnData),
        ("/mnt/c", Code::ProjectKeys),
        ("/mnt/c/Windows", Code::ProjectKeys),
        ("/mnt/c/windows/System32", Code::ProjectKeys),
        ("/mnt/c/Program Files", Code::ProjectKeys),
        ("/mnt/c/Program Files (x86)", Code::ProjectKeys),
        ("/mnt/c/ProgramData/ssh", Code::ProjectKeys),
    ] {
        assert_eq!(
            check_allowed_dir(Path::new(path), &guard).unwrap_err().code,
            expected,
            "path {path}"
        );
    }
    assert!(check_allowed_dir(Path::new("/mnt/c/Users/Alice/Code/demo"), &guard).is_ok());
    assert!(check_sensitive_system_dir(Path::new("/mnt/c/Users/Alice/Projects/app")).is_ok());
}
