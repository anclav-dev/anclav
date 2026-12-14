//! Space freed inside a machine comes back on this computer: the guest's file
//! system discards the blocks of what it deletes (mounted with `discard`) and
//! the VMM punches them out of the profile's disk file (part of the `vm` test
//! binary).

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

const WRITTEN_MIB: u64 = 1024;
/// Of what was written, what must be gone from the disk file: the rest may be
/// blocks the file system reuses for its own bookkeeping.
const FREED_AT_LEAST_MIB: u64 = 900;
const MIB: u64 = 1 << 20;
const WAIT: Duration = Duration::from_secs(20);

/// Bytes the disk file takes on this computer's disk.
fn allocated(disk: &Path) -> u64 {
    const BLOCK: u64 = 512;
    std::fs::metadata(disk).unwrap().blocks() * BLOCK
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn deleting_files_in_the_machine_frees_space_on_this_computer() {
    let _one = one_vm();
    let e = Anclav::new("Disk Space Test", "disk-space-test", &[]);
    e.ok(&["start", "disk-space-test"]);
    let disk = e.data().join("profiles/disk-space-test/disk.raw");

    e.ok(&[
        "ssh",
        "disk-space-test",
        &format!("head -c {WRITTEN_MIB}M /dev/urandom > big && sync"),
    ]);
    let written = allocated(&disk);
    e.ok(&["ssh", "disk-space-test", "rm big && sync"]);

    let deadline = Instant::now() + WAIT;
    loop {
        let freed = written.saturating_sub(allocated(&disk));
        if freed >= FREED_AT_LEAST_MIB * MIB {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{} MiB of {WRITTEN_MIB} came back on this computer",
            freed / MIB
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}
