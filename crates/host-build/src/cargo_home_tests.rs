use super::*;

/// Sees every path as it is.
fn same(p: &Path) -> PathBuf {
    p.to_path_buf()
}

const DIR: &str = "index.crates.io-1949cf8c6b5b557f";

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A person's cargo home with two cached crates, a private git dependency and
/// an installed tool of their own.
fn real_home(root: &Path) -> PathBuf {
    let real = root.join("real");
    put(&real.join("registry/index").join(DIR).join("config.json"), "{}");
    put(
        &real.join("registry/index").join(DIR).join(".cache/se/rd/serde"),
        "serde index",
    );
    put(
        &real.join("registry/index").join(DIR).join(".cache/an/yh/anyhow"),
        "anyhow index",
    );
    put(
        &real.join("registry/cache").join(DIR).join("serde-1.0.200.crate"),
        "serde crate",
    );
    put(
        &real.join("registry/cache").join(DIR).join("anyhow-1.0.80.crate"),
        "anyhow crate",
    );
    put(
        &real.join("git/db/secret-1234/config"),
        "url = ssh://git@github.com/acme/secret",
    );
    put(&real.join("bin/cargo"), "proxy");
    put(&real.join("bin/acme-deploy"), "the person's own tool");
    real
}

fn lock(entries: &str) -> String {
    format!("version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.1.0\"\n\n{entries}")
}

#[test]
fn the_build_gets_only_what_its_lock_names_from_crates_io() {
    let tmp = tempfile::tempdir().unwrap();
    let real = real_home(tmp.path());
    let lock_file = tmp.path().join("Cargo.lock");
    let serde = "[[package]]\nname = \"serde\"\nversion = \"1.0.200\"\n\
                 source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"00\"\n";
    fs::write(&lock_file, lock(serde)).unwrap();
    let home = tmp.path().join("scratch-home-cargo");

    let staged = stage(&real, &home, &LockFile::File(lock_file.clone()), &same).unwrap();

    let index = home.join("registry/index").join(DIR);
    assert_eq!(
        fs::read_to_string(index.join(".cache/se/rd/serde")).unwrap(),
        "serde index"
    );
    assert!(index.join("config.json").exists());
    assert!(!index.join(".cache/an/yh/anyhow").exists(), "not in the lock");
    let cache = home.join("registry/cache").join(DIR);
    assert_eq!(
        fs::read_to_string(cache.join("serde-1.0.200.crate")).unwrap(),
        "serde crate"
    );
    assert!(!cache.join("anyhow-1.0.80.crate").exists());
    assert!(!home.join("git").exists(), "no git checkouts at all");
    assert!(staged.bin.join("cargo").exists());
    assert!(!staged.bin.join("acme-deploy").exists(), "only rustup's proxies");
    assert_eq!(
        staged.proxies,
        vec![fs::canonicalize(real.join("bin/cargo")).unwrap()]
    );
}

#[test]
fn git_and_private_registry_dependencies_are_refused_up_front() {
    for source in [
        "git+ssh://git@github.com/acme/secret#0123",
        "registry+https://crates.acme.example/index",
        "sparse+https://crates.acme.example/",
    ] {
        let entry = format!("[[package]]\nname = \"secret\"\nversion = \"1.0.0\"\nsource = \"{source}\"\n");
        let refused = crates_io_packages(&lock(&entry));
        assert!(
            matches!(refused, Err(HostBuildError::RequiresFullMode { reason }) if reason.contains("cargo vendor")),
            "{source}"
        );
    }
}

#[test]
fn a_lock_entry_that_is_not_a_plain_name_is_refused() {
    let entry = "[[package]]\nname = \"../../git/db\"\nversion = \"1.0.0\"\n\
                 source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
    assert!(matches!(
        crates_io_packages(&lock(entry)),
        Err(HostBuildError::InvalidArgument { .. })
    ));
    assert!(crates_io_packages("not toml [").is_err());
    let local = "[[package]]\nname = \"local\"\nversion = \"0.1.0\"\n";
    assert_eq!(crates_io_packages(&lock(local)).unwrap(), vec![]);
}

#[test]
fn index_entries_follow_cargos_layout() {
    assert_eq!(index_entry("a"), Path::new("1/a"));
    assert_eq!(index_entry("ab"), Path::new("2/ab"));
    assert_eq!(index_entry("abc"), Path::new("3/a/abc"));
    assert_eq!(index_entry("Serde_JSON"), Path::new("se/rd/serde_json"));
}

#[test]
fn without_a_lock_or_with_a_huge_one_nothing_is_staged() {
    let tmp = tempfile::tempdir().unwrap();
    let real = real_home(tmp.path());
    let home = tmp.path().join("own");
    assert!(matches!(
        stage(&real, &home, &LockFile::Missing, &same),
        Err(HostBuildError::RequiresFullMode { reason }) if reason.contains("generate-lockfile")
    ));
    let huge = tmp.path().join("Cargo.lock");
    fs::write(&huge, vec![b'#'; usize::try_from(LOCK_MAX).unwrap() + 1]).unwrap();
    assert!(matches!(
        stage(&real, &home, &LockFile::File(huge), &same),
        Err(HostBuildError::InvalidArgument { .. })
    ));
}

#[test]
fn a_crate_without_dependencies_builds_without_a_lock_and_one_with_them_does_not() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("snap");
    let app = root.join("app");
    put(
        &app.join("Cargo.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\n",
    );
    assert_eq!(find_lock(&root, &app), LockFile::NothingToResolve, "cargo new");
    let real = real_home(tmp.path());
    let staged = stage(&real, &tmp.path().join("own"), &LockFile::NothingToResolve, &same).unwrap();
    assert!(
        !staged.home.join("registry/cache").exists(),
        "nothing of the person's crates"
    );

    put(
        &app.join("Cargo.toml"),
        "[package]\nname = \"app\"\n[dev-dependencies]\nserde = \"1\"\n",
    );
    assert_eq!(find_lock(&root, &app), LockFile::Missing);
    let member = root.join("ws/member");
    put(&member.join("Cargo.toml"), "[package]\nname = \"member\"\n");
    put(
        &root.join("ws/Cargo.toml"),
        "[workspace]\nmembers = [\"member\"]\n",
    );
    assert_eq!(
        find_lock(&root, &member),
        LockFile::Missing,
        "a workspace may name more"
    );
    put(&root.join("ws/Cargo.toml"), "not toml [");
    assert_eq!(
        find_lock(&root, &member),
        LockFile::Missing,
        "unreadable: taken to"
    );
    put(&root.join("ws/Cargo.lock"), "version = 4\n");
    assert_eq!(
        find_lock(&root, &member),
        LockFile::File(root.join("ws/Cargo.lock"))
    );
}

#[test]
fn the_builds_rustup_home_names_the_default_toolchain_and_no_project() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("rustup");
    put(
        &real.join("toolchains/stable-aarch64-apple-darwin/bin/rustc"),
        "rustc",
    );
    put(
        &real.join("settings.toml"),
        "version = \"12\"\ndefault_toolchain = \"stable-aarch64-apple-darwin\"\n\n[overrides]\n\"/Users/me/Code/acme\" = \"nightly\"\n",
    );
    let home = tmp.path().join("own-rustup");
    let toolchains = stage_rustup(&real, &home, &same).unwrap();
    assert_eq!(toolchains, fs::canonicalize(real.join("toolchains")).unwrap());
    let settings = fs::read_to_string(home.join("settings.toml")).unwrap();
    assert!(
        settings.contains("default_toolchain = \"stable-aarch64-apple-darwin\""),
        "{settings}"
    );
    assert!(!settings.contains("acme"), "{settings}");
    assert!(
        home.join("toolchains/stable-aarch64-apple-darwin/bin/rustc")
            .exists()
    );
}
