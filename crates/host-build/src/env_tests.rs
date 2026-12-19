use std::os::unix::fs::symlink;

use super::*;

#[test]
fn ensure_private_scratch_root_enforces_0700_and_rejects_symlinks_and_files() {
    let tmp = tempfile::tempdir().unwrap();
    let scratch = tmp.path().join("scratch");
    ensure_private_scratch_root(&scratch).unwrap();
    let mode = fs::metadata(&scratch).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);

    // Pre-existing directory with broader permissions is tightened back to 0o700.
    fs::set_permissions(&scratch, Permissions::from_mode(0o755)).unwrap();
    ensure_private_scratch_root(&scratch).unwrap();
    let tightened = fs::metadata(&scratch).unwrap().permissions().mode() & 0o777;
    assert_eq!(tightened, 0o700);

    // Symlink pointing to a valid directory must be rejected.
    let target = tmp.path().join("real-target");
    fs::create_dir_all(&target).unwrap();
    let link = tmp.path().join("link-scratch");
    symlink(&target, &link).unwrap();
    let link_err = ensure_private_scratch_root(&link).unwrap_err();
    assert_eq!(link_err.kind(), io::ErrorKind::InvalidInput);

    // Regular file at scratch root path must be rejected.
    let file = tmp.path().join("file-scratch");
    fs::write(&file, "not a dir").unwrap();
    let file_err = ensure_private_scratch_root(&file).unwrap_err();
    assert_eq!(file_err.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn build_tool_search_path_deduplicates_and_filters_nonexistent_and_relative() {
    let tmp = tempfile::tempdir().unwrap();
    let cargo_home = tmp.path().join("cargo");
    let cargo_bin = cargo_home.join("bin");
    fs::create_dir_all(&cargo_bin).unwrap();
    let canonical_bin = fs::canonicalize(&cargo_bin).unwrap();

    // Valid absolute cargo_home/bin is placed first.
    let with_cargo = build_tool_search_path(Some(&cargo_home));
    let entries: Vec<&str> = with_cargo.split(':').collect();
    assert_eq!(entries.first().copied(), canonical_bin.to_str());
    assert!(entries.contains(&"/usr/bin"));
    let unique: HashSet<&str> = entries.iter().copied().collect();
    assert_eq!(
        entries.len(),
        unique.len(),
        "entries must be deduplicated: {entries:?}"
    );

    // Relative cargo_home is ignored.
    let with_relative = build_tool_search_path(Some(Path::new("relative/cargo")));
    assert!(!with_relative.contains("relative/cargo"));

    // Non-existent cargo_home is ignored.
    let missing = tmp.path().join("does-not-exist");
    let with_missing = build_tool_search_path(Some(&missing));
    assert!(!with_missing.contains("does-not-exist"));

    // Passing `/usr` puts `/usr/bin` first and deduplicates it against DEFAULT_TOOL_SEARCH_PATH.
    let with_usr = build_tool_search_path(Some(Path::new("/usr")));
    let usr_entries: Vec<&str> = with_usr.split(':').collect();
    assert_eq!(
        usr_entries.iter().filter(|&&p| p == "/usr/bin").count(),
        1,
        "duplicate /usr/bin must be collapsed: {usr_entries:?}"
    );

    // Direct deduplication test with symlink alias, duplicate, relative, and non-existent paths.
    let alias = tmp.path().join("bin-alias");
    symlink(&cargo_bin, &alias).unwrap();
    let joined = dedup_existing_abs_dirs([
        Path::new("."),
        Path::new("relative/dir"),
        missing.as_path(),
        cargo_bin.as_path(),
        alias.as_path(),
        canonical_bin.as_path(),
    ]);
    assert_eq!(joined, canonical_bin.to_str().unwrap());
}

#[test]
fn parse_dscl_home_handles_inline_and_multiline_spaced_paths() {
    assert_eq!(
        parse_dscl_home("NFSHomeDirectory: /Users/alice\n"),
        Some(PathBuf::from("/Users/alice"))
    );
    assert_eq!(
        parse_dscl_home("NFSHomeDirectory:\n /Users/First Last\n"),
        Some(PathBuf::from("/Users/First Last"))
    );
    assert_eq!(
        parse_dscl_home("NFSHomeDirectory:   \n\t/Users/Jane Doe\n"),
        Some(PathBuf::from("/Users/Jane Doe"))
    );
    assert_eq!(parse_dscl_home("NFSHomeDirectory:\n relative/home\n"), None);
    assert_eq!(parse_dscl_home("NFSHomeDirectory:\n"), None);
    assert_eq!(parse_dscl_home("OtherKey: /Users/alice\n"), None);
}

#[test]
fn ensure_scratch_disjoint_rejects_overlap_in_either_direction() {
    let err_inside = ensure_scratch_disjoint(
        Path::new("/tmp/anclav/anclav-host-build"),
        Path::new("/tmp/anclav"),
    )
    .unwrap_err();
    assert_eq!(err_inside.kind(), io::ErrorKind::InvalidInput);

    let err_parent = ensure_scratch_disjoint(
        Path::new("/tmp/anclav-host-build"),
        Path::new("/tmp/anclav-host-build/data"),
    )
    .unwrap_err();
    assert_eq!(err_parent.kind(), io::ErrorKind::InvalidInput);

    ensure_scratch_disjoint(Path::new("/tmp/anclav-host-build"), Path::new("/tmp/anclav-home")).unwrap();
}

#[test]
fn host_env_discover_and_into_local_sandbox_config_populate_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let anclav_home = tmp.path().join("anclav-home");
    fs::create_dir_all(&anclav_home).unwrap();

    assert!(HostEnv::discover(Path::new("")).is_err());

    // The scratch base itself as anclav_home must fail.
    let overlap_err = HostEnv::discover(Path::new(SCRATCH_BASE)).unwrap_err();
    assert_eq!(overlap_err.kind(), io::ErrorKind::InvalidInput);

    let env = HostEnv::discover(&anclav_home).unwrap();
    assert!(env.host_home.is_absolute());
    // Not the per-user temporary folder: its path is a token stable per user.
    assert_eq!(env.scratch_root, Path::new(SCRATCH_BASE));
    assert!(!env.tool_search_path.is_empty());

    let cfg = env.into_local_sandbox_config(&anclav_home);
    assert_eq!(cfg.scratch_root, env.scratch_root);
    assert_eq!(cfg.host_home, env.host_home);
    assert_eq!(cfg.host_username, env.host_username);
    assert_eq!(cfg.host_hostname, env.host_hostname);
    assert_eq!(cfg.anclav_home.as_deref(), Some(anclav_home.as_path()));
    assert_eq!(cfg.cargo_home_readonly, env.cargo_home_readonly);
    assert_eq!(cfg.rustup_home_readonly, env.rustup_home_readonly);
    assert_eq!(cfg.developer_dir, env.developer_dir);
    assert_eq!(cfg.tool_search_path, env.tool_search_path);
}

#[test]
fn merge_tool_search_path_places_preferred_dirs_before_usr_bin() {
    let tmp = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(tmp.path()).unwrap();
    let cargo_bin = root.join("cargo/bin");
    let brew_bin = root.join("homebrew/bin");
    let local_bin = root.join("local/bin");
    let custom_bin = root.join("custom/bin");
    for dir in [&cargo_bin, &brew_bin, &local_bin, &custom_bin] {
        fs::create_dir_all(dir).unwrap();
    }
    let fallback = format!(
        "{}:{}:{}:/usr/bin:/bin:/usr/sbin:/sbin",
        cargo_bin.display(),
        brew_bin.display(),
        local_bin.display()
    );

    // Launchd minimal PATH: preferred dirs must be inserted BEFORE `/usr/bin`.
    let launchd = std::ffi::OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin");
    let merged: Vec<PathBuf> =
        std::env::split_paths(&merge_tool_search_path(Some(launchd), &fallback)).collect();
    let pos = |p: &Path| merged.iter().position(|d| d == p).unwrap();
    assert!(pos(&cargo_bin) < pos(Path::new("/usr/bin")));
    assert!(pos(&brew_bin) < pos(Path::new("/usr/bin")));
    assert!(pos(&local_bin) < pos(Path::new("/usr/bin")));
    assert!(pos(&cargo_bin) < pos(&brew_bin));
    assert!(pos(&brew_bin) < pos(&local_bin));

    // User PATH with custom dir before `/usr/bin` keeps custom dir first, preferred dirs before `/usr/bin`.
    let user_path = OsString::from(format!("{}:/usr/bin:/bin", custom_bin.display()));
    let merged_user: Vec<PathBuf> =
        std::env::split_paths(&merge_tool_search_path(Some(&user_path), &fallback)).collect();
    assert_eq!(merged_user.first(), Some(&custom_bin));
    let user_pos = |p: &Path| merged_user.iter().position(|d| d == p).unwrap();
    assert!(user_pos(&custom_bin) < user_pos(&brew_bin));
    assert!(user_pos(&brew_bin) < user_pos(Path::new("/usr/bin")));
    assert_eq!(
        merged_user
            .iter()
            .filter(|d| d.as_path() == Path::new("/usr/bin"))
            .count(),
        1
    );

    // Empty fallback must not inject an empty path component.
    let empty_fb: Vec<PathBuf> = std::env::split_paths(&merge_tool_search_path(Some(launchd), "")).collect();
    assert!(empty_fb.iter().all(|d| !d.as_os_str().is_empty()));
}
