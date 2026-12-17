//! What the guest deletes or overwrites on the Mac stays recoverable.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::path::Path;

use anclav_sync::Engine;

mod common;
use common::{Pair, read, write};

/// The content a batch of `recovery` holds for `rel`, newest batch first.
fn recovered(recovery: &Path, rel: &str) -> Option<String> {
    let mut batches: Vec<_> = fs::read_dir(recovery).ok()?.map(|e| e.unwrap().path()).collect();
    batches.sort();
    batches
        .iter()
        .rev()
        .find_map(|b| fs::read_to_string(b.join(rel)).ok())
}

#[test]
fn a_guest_that_wipes_the_project_leaves_every_host_file_recoverable() {
    let p = Pair::new();
    write(&p.host.join("src/a.rs"), "fn a() {}");
    write(&p.host.join("src/b.rs"), "fn b() {}");
    write(&p.host.join(".git/HEAD"), "ref: refs/heads/main\n");
    write(&p.host.join(".git/refs/heads/main"), "0123\n");
    write(
        &p.host
            .join(".git/objects/01/23456789abcdef0123456789abcdef01234567"),
        "an object",
    );
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(
        read(
            &p.guest()
                .join(".git/objects/01/23456789abcdef0123456789abcdef01234567")
        ),
        "an object"
    );

    // Something in the guest wipes the work and the history, and empties a file.
    fs::remove_dir_all(p.guest().join("src")).unwrap();
    fs::create_dir(p.guest().join("src")).unwrap();
    write(&p.guest().join("src/b.rs"), "");
    fs::remove_dir_all(p.guest().join(".git/objects")).unwrap();
    fs::remove_dir_all(p.guest().join(".git/refs")).unwrap();
    Pair::settle(&mut engine, &mut conn);

    assert!(!p.host.join("src/a.rs").exists(), "the sync carried the deletion");
    assert_eq!(read(&p.host.join("src/b.rs")), "", "and the overwrite");
    let recovery = p.project.recovery_dir();
    assert!(!recovery.starts_with(&p.host), "never inside the project");
    assert_eq!(recovered(&recovery, "src/a.rs").as_deref(), Some("fn a() {}"));
    assert_eq!(recovered(&recovery, "src/b.rs").as_deref(), Some("fn b() {}"));
    assert_eq!(
        recovered(
            &recovery,
            ".git/objects/01/23456789abcdef0123456789abcdef01234567"
        )
        .as_deref(),
        Some("an object")
    );
    if !p.host.join(".git/refs/heads/main").exists() {
        assert_eq!(
            recovered(&recovery, ".git/refs/heads/main").as_deref(),
            Some("0123\n")
        );
    }
}
