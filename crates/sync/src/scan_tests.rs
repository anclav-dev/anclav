use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};

fn keys(s: &Scanner) -> Vec<&str> {
    s.tree().keys().map(String::as_str).collect()
}

#[test]
fn a_tree_is_read_with_kinds_bits_and_ignores() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    fs::create_dir_all(r.join("src/deep")).unwrap();
    fs::create_dir_all(r.join("node_modules/x")).unwrap();
    fs::write(r.join("src/deep/a.rs"), b"fn main() {}").unwrap();
    fs::write(r.join("run.sh"), b"#!/bin/sh").unwrap();
    fs::set_permissions(r.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(r.join(".DS_Store"), b"x").unwrap();
    symlink("src/deep/a.rs", r.join("link")).unwrap();
    let mut s = Scanner::new(r.to_owned(), Ignore::with(&[]), Rules::default());
    s.scan();
    assert_eq!(keys(&s), ["link", "run.sh", "src", "src/deep", "src/deep/a.rs"]);
    assert!(matches!(s.tree()["run.sh"], Entry::File { exec: true, .. }));
    assert_eq!(
        s.tree()["link"],
        Entry::Symlink {
            target: "src/deep/a.rs".into()
        }
    );
    assert_eq!(
        s.tree()["src/deep/a.rs"].hash().unwrap().0,
        *blake3::hash(b"fn main() {}").as_bytes()
    );
}

#[test]
fn unchanged_files_are_not_read_again() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("a"), b"one").unwrap();
    let mut s = Scanner::new(d.path().to_owned(), Ignore::default(), Rules::default());
    s.scan();
    let first = s.tree()["a"].clone();
    // Poison the cache: a rescan that trusted it would report this hash.
    s.cache.get_mut("a").unwrap().hash = Hash([9; 32]);
    s.scan();
    assert_eq!(s.tree()["a"].hash(), Some(Hash([9; 32])), "the cache was trusted");
    assert!(s.scan().is_empty(), "nothing changed since");
    fs::write(d.path().join("a"), b"two!").unwrap();
    assert_eq!(s.scan().into_iter().collect::<Vec<_>>(), ["a"]);
    assert_ne!(s.tree()["a"], first);
}

#[test]
fn a_rescan_reads_only_what_it_is_told_and_reports_what_changed() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    fs::create_dir_all(r.join("a/b")).unwrap();
    fs::write(r.join("a/b/f"), "1").unwrap();
    fs::write(r.join("top"), "1").unwrap();
    let mut s = Scanner::new(r.to_owned(), Ignore::default(), Rules::default());
    s.scan();
    // Changed on disk but not named: not seen by a rescan of something else.
    fs::write(r.join("top"), "22").unwrap();
    fs::create_dir_all(r.join("new/deep")).unwrap();
    fs::write(r.join("new/deep/g"), "g").unwrap();
    fs::remove_dir_all(r.join("a")).unwrap();
    let changed = s.rescan(&["new/deep/g".into(), "a".into(), "a/b/f".into()]);
    let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
    assert_eq!(changed, ["a", "a/b", "a/b/f", "new", "new/deep", "new/deep/g"]);
    assert_eq!(keys(&s), ["new", "new/deep", "new/deep/g", "top"]);
    assert_eq!(s.tree()["top"].hash().unwrap().0, *blake3::hash(b"1").as_bytes());
    assert_eq!(s.rescan(&["top".into()]).len(), 1);
}

#[test]
fn host_paths_are_rewritten_in_git_files_and_held_back_elsewhere() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    fs::create_dir_all(r.join(".git")).unwrap();
    fs::write(r.join(".git/config"), "[core]\n\tworktree = /Users/me/proj\n").unwrap();
    // A marker split across two reads is still found.
    let mut big = vec![b'x'; CHUNK - 3];
    big.extend_from_slice(b"/Users/me/notes");
    fs::write(r.join("log.txt"), &big).unwrap();
    fs::write(r.join("ok.txt"), "nothing here").unwrap();
    // A git path file too large to rewrite in memory is held, not read.
    fs::create_dir_all(r.join("sub/.git")).unwrap();
    fs::write(r.join("sub/.git/config"), vec![b'#'; 2 * 1024 * 1024]).unwrap();
    let rules = Rules {
        rewrite: Some(("/Users/me/proj".into(), "/home/dev/work/proj".into())),
        markers: vec!["/Users/me".into()],
        keep_git_identity: false,
    };
    let mut s = Scanner::new(r.to_owned(), Ignore::default(), rules);
    s.scan();
    let held: Vec<&str> = s.held().iter().map(String::as_str).collect();
    assert_eq!(held, ["log.txt", "sub/.git/config"]);
    let want = blake3::hash(b"[core]\n\tworktree = /home/dev/work/proj\n");
    assert_eq!(s.tree()[".git/config"].hash().unwrap().0, *want.as_bytes());
    assert!(s.tree().contains_key("ok.txt"));
    assert!(is_git_path_file("sub/.git") && is_git_path_file(".git/worktrees/w/gitdir"));
    assert!(is_git_path_file(".git/config.worktree") && is_git_path_file(".git/modules/m/config.worktree"));
    assert!(is_git_path_file(".git/modules/libs/foo/config"));
    assert!(is_git_path_file(".git/modules/a/b/modules/c/d/gitdir"));
    assert!(!is_git_path_file("src/config"));
    assert!(!is_git_path_file(".git/objects/config"));
    assert!(!is_git_path_file(".git/objects/ab/gitdir"));
    assert!(!is_git_path_file(".git/logs/gitdir"));
    assert!(!is_git_path_file(".git/refs/heads/config"));
    assert!(is_git_path_file(".git/modules/vendor/logs/config"));
    assert!(is_git_path_file(".git/modules/src/objects/config"));
    assert!(!is_git_path_file(".git/modules/m/refs/heads/config"));
    assert!(!is_git_path_file(".git/modules/m/logs/refs/heads/config"));
}

#[test]
fn recording_a_removal_preserves_prefix_siblings_and_clears_cached_descendants() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir_all(root.join("src/sub")).unwrap();
    for path in ["src.rs", "src0", "src/sub/file", "src/sub/file.rs"] {
        fs::write(root.join(path), "data").unwrap();
    }
    let rules = Rules {
        markers: vec!["private".into()],
        ..Rules::default()
    };
    fs::write(root.join("src/held"), "private").unwrap();
    let mut s = Scanner::new(root.to_owned(), Ignore::default(), rules);
    s.scan();
    assert!(s.cache()["src/held"].held);
    assert!(!s.tree().contains_key("src/held"));

    s.record("src/sub/file", None);
    assert!(!s.cache().contains_key("src/sub/file"));
    assert!(!s.tree().contains_key("src/sub/file"));
    assert!(s.cache().contains_key("src/sub/file.rs"));
    assert!(s.tree().contains_key("src/sub/file.rs"));

    s.record("src", None);
    assert_eq!(keys(&s), ["src.rs", "src0"]);
    assert_eq!(s.cache().len(), 2);
    assert!(s.cache().contains_key("src.rs"));
    assert!(s.cache().contains_key("src0"));
    s.record("", None);
    assert!(s.tree().is_empty());
    assert!(s.cache().is_empty());
}

#[test]
fn rescan_does_not_traverse_through_symlink_ancestors() {
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), "host-secret").unwrap();
    symlink(outside.path(), d.path().join("escape")).unwrap();
    let mut s = Scanner::new(d.path().to_owned(), Ignore::default(), Rules::default());
    s.scan();
    s.rescan(&["escape/secret.txt".into()]);
    assert!(!s.tree().contains_key("escape/secret.txt"));
    assert!(!matches!(s.tree().get("escape"), Some(Entry::Dir)));
}

#[test]
fn permission_changes_in_the_same_clock_tick_invalidate_the_hash_cache() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("draft");
    fs::write(&file, "original").unwrap();
    let mut scanner = Scanner::new(dir.path().to_owned(), Ignore::default(), Rules::default());
    scanner.scan();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // Simulate chmod and the initial write sharing a filesystem timestamp.
    let cached = scanner.cache.get_mut("draft").unwrap();
    cached.ctime_ns = content::ctime_ns(&file.metadata().unwrap());
    cached.hash = Hash([9; 32]);
    scanner.scan();
    if fs::File::open(&file).is_ok() {
        // Privileged readers must still discard the stale hash.
        assert_eq!(
            scanner.tree()["draft"].hash(),
            Some(Hash(*blake3::hash(b"original").as_bytes()))
        );
    } else {
        assert!(scanner.errors().contains("draft"));
        assert!(!scanner.tree().contains_key("draft"));
    }
}

#[test]
fn old_cache_entries_without_a_mode_load_but_are_rehashed() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("draft"), "original").unwrap();
    let mut scanner = Scanner::new(dir.path().to_owned(), Ignore::default(), Rules::default());
    scanner.scan();
    let expected = scanner.tree()["draft"].clone();
    scanner.cache.get_mut("draft").unwrap().hash = Hash([9; 32]);
    let mut old = serde_json::to_value(scanner.cache()).unwrap();
    old["draft"].as_object_mut().unwrap().remove("mode").unwrap();
    scanner.set_cache(serde_json::from_value(old).unwrap());
    scanner.scan();
    assert_eq!(scanner.tree()["draft"], expected);
}

#[test]
fn a_watcher_notice_overrides_matching_metadata_even_under_a_reported_folder() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let file = dir.path().join("src/draft");
    fs::write(&file, "old").unwrap();
    let mut scanner = Scanner::new(dir.path().to_owned(), Ignore::default(), Rules::default());
    scanner.scan();
    fs::write(&file, "new").unwrap();
    let meta = file.metadata().unwrap();
    let cached = scanner.cache.get_mut("src/draft").unwrap();
    cached.mtime_ns = mtime_ns(&meta);
    cached.ctime_ns = content::ctime_ns(&meta);
    let changed = scanner.rescan(&["src".into(), "src/draft".into()]);
    assert!(changed.contains("src/draft"));
    assert_eq!(
        scanner.tree()["src/draft"].hash(),
        Some(Hash(*blake3::hash(b"new").as_bytes()))
    );
}

#[test]
fn rescan_skips_descendants_even_when_a_sibling_sorts_between_them() {
    let s = Scanner::new(PathBuf::new(), Ignore::with(&[]), Rules::default());
    let mut paths = [
        "src/api/mod.rs",
        "src.rs",
        "src",
        "src",
        "src2/lib.rs",
        "target/x",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(s.rescan_roots(&paths), ["src", "src.rs", "src2/lib.rs"]);
    paths.push(String::new());
    assert_eq!(s.rescan_roots(&paths), [""]);
}

#[test]
fn binary_files_are_held_for_exact_markers_across_reads() {
    let dir = tempfile::tempdir().unwrap();
    let marker = crate::PRIVATE_KEY_MARKER;
    let rules = Rules {
        markers: vec![String::new(), "/home/alice".into(), marker.into()],
        ..Rules::default()
    };
    // Put two bytes of the marker at the end of the first read.
    let first_read = CHUNK + rules.longest_marker() - 1;
    let mut bytes = vec![0xff; first_read - 2];
    bytes.extend_from_slice(marker.as_bytes());
    fs::write(dir.path().join("key"), &bytes).unwrap();
    bytes.pop();
    fs::write(dir.path().join("partial"), &bytes).unwrap();
    fs::write(dir.path().join("path"), b"/home/alice\0\xff").unwrap();
    let mut scanner = Scanner::new(dir.path().to_owned(), Ignore::default(), rules);
    scanner.scan();
    assert_eq!(scanner.held(), &BTreeSet::from(["key".into(), "path".into()]));
    assert_eq!(keys(&scanner), ["partial"]);
}

#[test]
fn marker_search_matches_byte_windows_on_binary_inputs() {
    let rules = Rules {
        markers: vec![String::new(), "aab".into(), "путь".into(), "longer marker".into()],
        ..Rules::default()
    };
    let mut seed = 1729_u32;
    for len in 0..512 {
        let mut data = vec![0; len];
        for byte in &mut data {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = seed.to_be_bytes()[0];
        }
        let marker = rules.markers[len % rules.markers.len()].as_bytes();
        if len >= marker.len() && len % 3 != 0 {
            let start = (len - marker.len()) / (len % 2 + 1);
            data[start..start + marker.len()].copy_from_slice(marker);
        }
        let expected = rules
            .markers
            .iter()
            .any(|m| !m.is_empty() && data.windows(m.len()).any(|window| window == m.as_bytes()));
        assert_eq!(rules.holds(&data), expected, "length {len}");
    }
}
