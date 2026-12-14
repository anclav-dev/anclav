//! The browser on a disk an older image made (part of the `vm` test binary,
//! ADR 0009): its root is the layer over the profile's own disk, so a library
//! the current base has and an older disk lacks must come from the layer. Such
//! a disk is made by removing two from a fresh one: `libatomic1` (Camoufox
//! loads it; images before it was in the base lacked it) and `libsqlite3-0`
//! (work on the browser's data runs `sqlite3`). Needs build/image with the
//! browser layer.

use super::{Anclav, one_vm};

const ID: &str = "old-disk-test";
const AS_AN_OLDER_DISK: &str = "sudo -n dpkg --purge --force-depends libatomic1 libsqlite3-0 >/dev/null 2>&1; \
     ls /usr/lib/aarch64-linux-gnu/libatomic.so.1 /usr/lib/aarch64-linux-gnu/libsqlite3.so.0 2>/dev/null | wc -l";

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn the_browser_runs_on_a_disk_without_the_libraries_it_loads() {
    let _one = one_vm();
    let e = Anclav::with_browser("Old Disk Test", ID, &[]);
    e.ok(&["start", ID]);
    assert_eq!(
        e.ok(&["ssh", ID, AS_AN_OLDER_DISK]).trim(),
        "0",
        "the disk lacks both"
    );

    // The browser itself starts and takes pages.
    let started = e.ok(&["browser", ID, "--check"]);
    assert!(started.contains("browser running"), "{started}");
    e.ok(&["browser", ID, "--close"]);

    // Work on its data (sqlite3, as the user) once it is closed.
    let file = e.home.path().join("cookies.txt");
    std::fs::write(&file, "old.example\tFALSE\t/\tFALSE\t4102444800\tkept\tyes\n").unwrap();
    e.ok(&["browser", "cookies", "import", ID, file.to_str().unwrap()]);
    let out = e.home.path().join("cookies.json");
    e.ok(&["browser", "cookies", "export", ID, out.to_str().unwrap()]);
    let exported = std::fs::read_to_string(&out).unwrap();
    assert!(exported.contains("\"name\": \"kept\""), "{exported}");
    e.ok(&["stop", ID]);
}
