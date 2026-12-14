use super::*;

fn hash_of(data: &[u8]) -> Hash {
    Hash(*blake3::hash(data).as_bytes())
}

fn put(root: &Root, rel: &str, data: &[u8], expect: Option<&Entry>) -> Result<Entry> {
    root.write_file(rel, false, 1_000_000_000, expect, |f| {
        f.write_all(data)?;
        Ok((hash_of(data), true))
    })
}

#[test]
fn paths_from_the_other_side_stay_inside_the_project() {
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    for bad in ["", "/etc/passwd", "../x", "a/../../x", "a/./b", "a//b"] {
        assert!(root.resolve(bad).is_err(), "{bad:?}");
    }
    // A link to a folder outside cannot be written through.
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), d.path().join("out")).unwrap();
    assert!(put(&root, "out/x", b"no", None).is_err());
    assert!(!outside.path().join("x").exists());
    assert!(root.open("out", None).is_err(), "a link is not opened as a file");
    assert!(link_stays_inside("a/b/link", "../c") && link_stays_inside("l", "./x/y"));
    assert!(!link_stays_inside("a/link", "../../x") && !link_stays_inside("l", "/etc"));
    // `..` after a name climbs from wherever that name leads: refused.
    assert!(!link_stays_inside("l", "x/../y"));
    assert!(root.symlink("l", "../x", None).is_err());
}

#[test]
fn a_chain_of_links_cannot_lead_out_of_the_project() {
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path().join("p"));
    fs::create_dir_all(d.path().join("p/d1/d2")).unwrap();
    // Each link alone stays inside; through `up` (the project itself), `up/..` is not.
    root.symlink("d1/d2/up", "../..", None).unwrap();
    assert!(
        root.symlink("d1/d2/out", "up/..", None).is_err(),
        "refused by its form"
    );
    // Made anyway on the other side and resolved here: removed, not kept.
    symlink("d1/d2", d.path().join("p/deep")).unwrap();
    let e = root.symlink("deep/x", "../../..", None);
    assert!(e.is_err(), "{e:?}");
    assert!(fs::symlink_metadata(d.path().join("p/d1/d2/x")).is_err());
}

#[test]
fn a_replaced_file_keeps_its_mode_and_a_new_one_follows_the_umask() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    let e = put(&root, "a", b"1", None).unwrap();
    let mode = |p: &str| fs::metadata(d.path().join(p)).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        mode("a") & 0o022,
        0,
        "the umask (022 in tests) applies to new files"
    );
    fs::set_permissions(d.path().join("a"), fs::Permissions::from_mode(0o600)).unwrap();
    let e = root
        .write_file("a", true, 1_000_000_000, Some(&e), |f| {
            f.write_all(b"2")?;
            Ok((hash_of(b"2"), true))
        })
        .unwrap();
    assert_eq!(mode("a"), 0o700, "kept, only the executable bit follows");
    root.write_file("a", false, 1_000_000_000, Some(&e), |f| {
        f.write_all(b"3")?;
        Ok((hash_of(b"3"), true))
    })
    .unwrap();
    assert_eq!(mode("a"), 0o600);
}

#[test]
fn a_folder_is_never_removed_with_what_the_plan_did_not_name() {
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    root.mkdir("dir", None).unwrap();
    fs::create_dir_all(d.path().join("dir/node_modules/pkg")).unwrap();
    fs::write(d.path().join("dir/node_modules/pkg/i.js"), "ignored, still there").unwrap();
    let e = root.remove("dir", &Entry::Dir).unwrap_err();
    assert!(e.0.contains(KEPT_FOLDER), "{e:?}");
    assert!(d.path().join("dir/node_modules/pkg/i.js").exists());
    // Nor replaced by a file.
    assert!(put(&root, "dir", b"x", Some(&Entry::Dir)).is_err());
    assert!(d.path().join("dir/node_modules/pkg/i.js").exists());
}

#[test]
fn a_file_is_written_whole_with_time_and_bits_or_not_at_all() {
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    let e = put(&root, "a.txt", b"hello", None).unwrap();
    assert!(matches!(
        e,
        Entry::File {
            size: 5,
            mtime_ns: 1_000_000_000,
            ..
        }
    ));
    // The path changed since the scan (expected absent): refused, nothing touched.
    assert!(put(&root, "a.txt", b"other", None).is_err());
    assert_eq!(fs::read(d.path().join("a.txt")).unwrap(), b"hello");
    let e = root
        .write_file("a.txt", true, 2, Some(&e), |f| {
            f.write_all(b"partial")?;
            Ok((hash_of(b"partial"), false))
        })
        .unwrap_err();
    assert!(e.0.contains("while it was sent"), "{e:?}");
    let left: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left.len(), 1, "no temporary file left: {left:?}");
}

#[test]
fn kinds_can_replace_each_other_when_expected() {
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    let f = put(&root, "x", b"file", None).unwrap();
    root.mkdir("x", Some(&f)).unwrap();
    let inner = put(&root, "x/in", b"1", None).unwrap();
    assert!(
        put(&root, "x", b"file again", Some(&Entry::Dir)).is_err(),
        "not empty"
    );
    root.remove("x/in", &inner).unwrap();
    put(&root, "x", b"file again", Some(&Entry::Dir)).unwrap();
    assert!(d.path().join("x").is_file());
    root.remove("x", &Entry::Dir).unwrap_err();
    let now = d.path().join("x").symlink_metadata().unwrap();
    let e = Entry::File {
        size: now.len(),
        mtime_ns: mtime_ns(&now),
        hash: hash_of(b"file again"),
        exec: false,
    };
    root.rename("x", "y", &e).unwrap();
    root.remove("y", &e).unwrap();
    root.remove("y", &e).unwrap();
    root.remove("gone/under/here", &e).unwrap();
}

#[test]
fn special_mode_bits_are_stripped_on_overwrite() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let root = Root::new(d.path());
    let e = put(&root, "tool", b"v1", None).unwrap();
    let path = d.path().join("tool");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o1755)).unwrap();
    let before_mode = fs::symlink_metadata(&path).unwrap().permissions().mode() & 0o7777;
    assert_ne!(
        before_mode & 0o7000,
        0,
        "sticky bit should be set before overwrite"
    );
    root.write_file("tool", true, 1_000_000_000, Some(&e), |f| {
        f.write_all(b"v2")?;
        Ok((hash_of(b"v2"), true))
    })
    .unwrap();
    let after_mode = fs::symlink_metadata(&path).unwrap().permissions().mode() & 0o7777;
    assert_eq!(after_mode, 0o0755, "special bits must be stripped on overwrite");
}

#[test]
fn rejected_dangling_symlink_chain_never_clobbers_existing_file() {
    let d = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = Root::new(d.path().join("proj"));
    fs::create_dir_all(root.dir()).unwrap();
    // Existing host symlink pointing outside the project.
    symlink(outside.path(), root.dir().join("out")).unwrap();
    let existing = put(&root, "keep.txt", b"precious", None).unwrap();
    // A dangling symlink through `out` would lead outside the project.
    let err = root.symlink("keep.txt", "out/nonexistent", Some(&existing));
    assert!(err.is_err(), "{err:?}");
    // The existing host file must remain completely intact!
    assert_eq!(fs::read(root.dir().join("keep.txt")).unwrap(), b"precious");
    // A valid dangling symlink strictly inside the project is still allowed.
    root.symlink("ok_dangling", "future/file.txt", None).unwrap();
}
