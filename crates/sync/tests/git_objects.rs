//! Git's objects from the guest, end to end with git on the host: the guest adds
//! objects (a commit, a repack, a fetch) and they reach the Mac; it never changes
//! what an object the Mac has reads as.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anclav_sync::{Engine, Stop};

mod common;
use common::{Pair, git, repository_and_a_planted_blob, write};

fn object(id: &str) -> String {
    format!(".git/objects/{}/{}", &id[..2], &id[2..])
}

/// Overwrites `path` even if git made it read-only.
fn overwrite(path: &Path, bytes: &[u8]) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn an_object_the_mac_has_is_never_replaced_by_the_guests_bytes() {
    let (p, mut engine, mut conn, original, planted) = repository_and_a_planted_blob();
    let g = p.guest();
    // The planted blob's file, copied over the committed blob's.
    let bytes = fs::read(g.join(object(&planted))).unwrap();
    overwrite(&g.join(object(&original)), &bytes);
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(git(&p.host, &["show", "HEAD:f"], ""), "original\n");
    git(&p.host, &["fsck", "--full"], "");
    assert_eq!(
        git(&g, &["show", "HEAD:f"], ""),
        "original\n",
        "the machine gets the Mac's object back"
    );

    // A new loose object whose bytes are another object's is not taken either.
    let fake = "0123456789abcdef0123456789abcdef01234567";
    write(&g.join(object(fake)), "");
    overwrite(&g.join(object(fake)), &bytes);
    Pair::settle(&mut engine, &mut conn);
    assert!(!p.host.join(object(fake)).exists());
}

#[test]
fn a_commit_and_a_repack_in_the_machine_reach_the_mac_with_the_macs_own_index() {
    let (p, mut engine, mut conn, _, _) = repository_and_a_planted_blob();
    let g = p.guest();
    // Each side keeps its own index: the machine's is made from HEAD first.
    git(&g, &["reset", "-q"], "");
    write(&g.join("g.txt"), "from the machine\n");
    git(&g, &["add", "g.txt"], "");
    git(&g, &["commit", "-q", "-m", "two"], "");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(git(&p.host, &["show", "HEAD:g.txt"], ""), "from the machine\n");
    git(&p.host, &["fsck", "--full"], "");

    // As after a fetch or a gc: everything in a pack, the loose objects gone.
    git(&g, &["repack", "-a", "-d", "-q"], "");
    let pack_dir = g.join(".git/objects/pack");
    let pack = fs::read_dir(&pack_dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .find(|n| Path::new(n).extension().is_some_and(|e| e == "pack"))
        .unwrap();
    // The machine's index says whatever it likes: the Mac builds its own.
    overwrite(&pack_dir.join(pack.replace(".pack", ".idx")), b"forged");
    Pair::settle(&mut engine, &mut conn);
    let mac_pack = p.host.join(".git/objects/pack").join(&pack);
    assert!(mac_pack.exists());
    let idx = fs::read(mac_pack.with_extension("idx")).unwrap();
    assert_ne!(idx, b"forged");
    assert_eq!(git(&p.host, &["show", "HEAD:g.txt"], ""), "from the machine\n");
    assert_eq!(git(&p.host, &["show", "HEAD~1:f"], ""), "original\n");
    git(&p.host, &["fsck", "--full"], "");
}

#[test]
fn a_pack_git_cannot_index_is_not_taken() {
    let (p, mut engine, mut conn, _, _) = repository_and_a_planted_blob();
    let junk = ".git/objects/pack/pack-0123456789abcdef0123456789abcdef01234567.pack";
    write(&p.guest().join(junk), "not a pack");
    Pair::settle(&mut engine, &mut conn);
    assert!(!p.host.join(junk).exists());
    git(&p.host, &["fsck", "--full"], "");
}

#[test]
fn a_sha256_repository_takes_the_machines_commits_too() {
    let p = Pair::new();
    git(
        &p.host,
        &["init", "-q", "--object-format=sha256", "-b", "main"],
        "",
    );
    write(&p.host.join("f"), "original\n");
    git(&p.host, &["add", "f"], "");
    git(&p.host, &["commit", "-q", "-m", "one"], "");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    let g = p.guest();
    git(&g, &["reset", "-q"], "");
    write(&g.join("f"), "changed in the machine\n");
    git(&g, &["commit", "-q", "-am", "two"], "");
    Pair::settle(&mut engine, &mut conn);
    assert_eq!(git(&p.host, &["show", "HEAD:f"], ""), "changed in the machine\n");
    git(&p.host, &["fsck", "--full"], "");
}

#[test]
fn a_repack_the_mac_cannot_take_keeps_the_macs_objects_and_says_why() {
    use std::fmt::Write as _;
    let mut p = Pair::new();
    p.project.limits.max_file = 64 * 1024;
    git(&p.host, &["init", "-q", "-b", "main"], "");
    // Content that does not compress: the pack is larger than the file limit.
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 0..40 {
        let mut s = String::new();
        for _ in 0..512 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            write!(s, "{x:016x}").unwrap();
        }
        write(&p.host.join(format!("f{i}")), &s);
    }
    git(&p.host, &["add", "."], "");
    git(&p.host, &["commit", "-q", "-m", "one"], "");
    let mut engine = Engine::new(p.project.clone());
    let mut conn = p.conn();
    Pair::settle(&mut engine, &mut conn);
    let g = p.guest();
    git(&g, &["repack", "-a", "-d", "-q"], "");
    git(&g, &["prune-packed"], "");
    Pair::settle(&mut engine, &mut conn);
    git(&p.host, &["cat-file", "-e", "HEAD:f0"], "");
    git(&p.host, &["fsck", "--full"], "");
    let Some(Stop::ObjectsWaiting(w)) = engine.status().error.clone() else {
        panic!("the reason is told: {:?}", engine.status().error);
    };
    assert!(
        !w.on_guest && Path::new(&w.path).extension().is_some_and(|e| e == "pack"),
        "{w:?}"
    );
}
