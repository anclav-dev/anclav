//! One process's files in `/proc` that its further numbers come from, read
//! here and parsed by `procfs-core`. A file that cannot be read or parsed
//! (the process ended, or the reader may not look into it) gives no number,
//! never a zero.

use std::collections::HashMap;
use std::path::Path;

use procfs_core::FromRead;
use procfs_core::process::{FDTarget, Io, Status};

/// `read_bytes` and `write_bytes` of `/proc/<pid>/io`: what reached storage
/// (or will, from the page cache), not what passed through `read`/`write` to
/// pipes and sockets.
pub fn disk(dir: &Path) -> Option<(u64, u64)> {
    let io = Io::from_file(dir.join("io")).ok()?;
    Some((io.read_bytes, io.write_bytes))
}

/// How many files, sockets and pipes the process holds.
pub fn open_files(dir: &Path) -> Option<u32> {
    let entries = std::fs::read_dir(dir.join("fd")).ok()?;
    u32::try_from(entries.count()).ok()
}

/// The inodes of the process's sockets; `None` when its descriptors may not
/// be looked into.
pub fn sockets(dir: &Path) -> Option<Vec<u64>> {
    let entries = std::fs::read_dir(dir.join("fd")).ok()?;
    Some(
        entries
            .flatten()
            .filter_map(|e| std::fs::read_link(e.path()).ok())
            .filter_map(|link| match link.to_str()?.parse::<FDTarget>() {
                Ok(FDTarget::Socket(inode)) => Some(inode),
                _ => None,
            })
            .collect(),
    )
}

/// Each of the process's threads' voluntary switches so far (each time it
/// went to sleep on its own, to be woken later), by thread id; false when
/// none could be read.
pub fn thread_switches(dir: &Path, into: &mut HashMap<u32, u64>) -> bool {
    let Ok(tasks) = std::fs::read_dir(dir.join("task")) else {
        return false;
    };
    let mut any = false;
    for task in tasks.flatten() {
        let Some(tid) = task.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        // A thread that ended meanwhile is simply not counted.
        let switches = Status::from_file(task.path().join("status"))
            .ok()
            .and_then(|s| s.voluntary_ctxt_switches);
        if let Some(n) = switches {
            into.insert(tid, n);
            any = true;
        }
    }
    any
}

/// A thread's `status` as the kernel writes it, for tests here and in the
/// crate.
#[cfg(test)]
pub fn status_text(tid: u32, voluntary: u64) -> String {
    format!(
        "Name:\tworker\nUmask:\t0022\nState:\tS (sleeping)\nTgid:\t9\nNgid:\t0\nPid:\t{tid}\nPPid:\t1\n\
         TracerPid:\t0\nUid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\nFDSize:\t64\n\
         Groups:\t1000\nNStgid:\t9\nNSpid:\t{tid}\nNSpgid:\t9\nNSsid:\t9\nKthread:\t0\nVmPeak:\t   10000 kB\n\
         VmSize:\t   10000 kB\nVmRSS:\t    4000 kB\nThreads:\t2\nSigQ:\t0/7000\nSigPnd:\t0000000000000000\n\
         ShdPnd:\t0000000000000000\nSigBlk:\t0000000000000000\nSigIgn:\t0000000000000000\n\
         SigCgt:\t0000000000000000\nCapInh:\t0000000000000000\nCapPrm:\t0000000000000000\n\
         CapEff:\t0000000000000000\nCapBnd:\t000001ffffffffff\nCapAmb:\t0000000000000000\n\
         NoNewPrivs:\t0\nSeccomp:\t0\nSeccomp_filters:\t0\nSpeculation_Store_Bypass:\tvulnerable\n\
         Cpus_allowed:\t3\nCpus_allowed_list:\t0-1\nMems_allowed:\t1\nMems_allowed_list:\t0\n\
         voluntary_ctxt_switches:\t{voluntary}\nnonvoluntary_ctxt_switches:\t9\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_process_directory_gives_its_files_sockets_storage_and_wakeups() {
        let dir = tempfile::tempdir().unwrap();
        let fd = dir.path().join("fd");
        std::fs::create_dir(&fd).unwrap();
        std::os::unix::fs::symlink("socket:[77]", fd.join("3")).unwrap();
        std::os::unix::fs::symlink("pipe:[78]", fd.join("4")).unwrap();
        std::os::unix::fs::symlink("/dev/null", fd.join("0")).unwrap();
        std::fs::write(
            dir.path().join("io"),
            "rchar: 9000\nwchar: 8000\nsyscr: 1\nsyscw: 2\nread_bytes: 4096\nwrite_bytes: 12288\ncancelled_write_bytes: 0\n",
        )
        .unwrap();
        let task = dir.path().join("task/12");
        std::fs::create_dir_all(&task).unwrap();
        std::fs::write(task.join("status"), status_text(12, 412)).unwrap();
        assert_eq!(open_files(dir.path()), Some(3));
        assert_eq!(
            sockets(dir.path()),
            Some(vec![77]),
            "only a socket link names a socket"
        );
        assert_eq!(
            disk(dir.path()),
            Some((4096, 12288)),
            "the storage bytes, not rchar/wchar"
        );
        let mut switches = HashMap::new();
        assert!(thread_switches(dir.path(), &mut switches));
        assert_eq!(switches, HashMap::from([(12, 412)]));
        assert_eq!(open_files(&dir.path().join("gone")), None);
        assert_eq!(disk(&dir.path().join("gone")), None);
    }
}
