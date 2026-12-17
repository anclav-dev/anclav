use std::io;
use std::sync::{Arc, Mutex};

use super::*;

/// A procfs with one process (pid 9): two threads, two files
/// open (one a socket), storage counters.
fn procfs() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("9");
    std::fs::create_dir_all(dir.join("fd")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("socket:[500]", dir.join("fd/3")).unwrap();
        std::os::unix::fs::symlink("/dev/null", dir.join("fd/0")).unwrap();
    }
    std::fs::write(
        dir.join("io"),
        "rchar: 1\nwchar: 2\nsyscr: 3\nsyscw: 4\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 0\n",
    )
    .unwrap();
    switches(root.path(), 10, 3);
    root
}

fn switches(root: &Path, first: u64, second: u64) {
    for (tid, n) in [(9, first), (10, second)] {
        let task = root.join(format!("9/task/{tid}"));
        std::fs::create_dir_all(&task).unwrap();
        std::fs::write(task.join("status"), procfiles::status_text(tid, n)).unwrap();
    }
}

const NINE: ProcRef = ProcRef { pid: 9, started: 1 };

struct Sockets(Arc<Mutex<Vec<TcpSocket>>>);

impl SocketSource for Sockets {
    fn tcp(&mut self) -> io::Result<Vec<TcpSocket>> {
        Ok(self.0.lock().unwrap().clone())
    }
}

#[test]
fn nothing_is_read_for_a_view_not_asked_for() {
    let root = procfs();
    let mut r = DetailReader::new(root.path(), None);
    let (numbers, reads) = r.read(&[], &[NINE]);
    assert_eq!(
        (numbers[0], reads),
        (ProcessNumbers::default(), ProcessReads::default())
    );
}

#[cfg(unix)]
#[test]
fn the_memory_and_disk_views_read_files_and_storage_bytes() {
    let root = procfs();
    let mut r = DetailReader::new(root.path(), None);
    let gone = ProcRef { pid: 77, ..NINE };
    let (numbers, reads) = r.read(&[ProcessDetail::Memory, ProcessDetail::Disk], &[NINE, gone]);
    assert_eq!(reads.details, [ProcessDetail::Memory, ProcessDetail::Disk]);
    assert_eq!(numbers[0].open_files, Some(2));
    assert_eq!(
        (numbers[0].disk_read, numbers[0].disk_written),
        (Some(4096), Some(8192))
    );
    assert_eq!(
        numbers[1],
        ProcessNumbers::default(),
        "an ended process has no numbers, not zeros"
    );
}

#[test]
fn wakeups_are_counted_from_the_second_reading_over_all_threads() {
    let root = procfs();
    let mut r = DetailReader::new(root.path(), None);
    let (numbers, reads) = r.read(&[ProcessDetail::Cpu], &[NINE]);
    assert!(
        !reads.has(ProcessDetail::Cpu) && numbers[0].wakeups.is_none(),
        "the first reading only starts"
    );
    switches(root.path(), 14, 5);
    std::thread::sleep(std::time::Duration::from_millis(20));
    let (numbers, reads) = r.read(&[ProcessDetail::Cpu], &[NINE]);
    assert!(reads.has(ProcessDetail::Cpu));
    // 6 switches in a little over 20 ms: a rate a second, at most 300.
    let rate = numbers[0].wakeups.unwrap();
    assert!(rate > 0 && rate <= 300, "{rate}");
    // Another view in between forgets the count: it starts again.
    r.read(&[ProcessDetail::Disk], &[NINE]);
    assert!(!r.read(&[ProcessDetail::Cpu], &[NINE]).1.has(ProcessDetail::Cpu));
}

#[cfg(unix)]
#[test]
fn the_network_view_counts_each_processes_tcp_connections() {
    let root = procfs();
    let live = Arc::new(Mutex::new(vec![TcpSocket {
        inode: 500,
        sent: 10,
        received: 20,
        segs_out: 1,
        segs_in: 2,
    }]));
    let mut r = DetailReader::new(root.path(), Some(Box::new(Sockets(Arc::clone(&live)))));
    let (numbers, reads) = r.read(&[ProcessDetail::Network], &[NINE]);
    assert!(reads.has(ProcessDetail::Network));
    assert_eq!(numbers[0].net.map(|n| (n.sent, n.received)), Some((10, 20)));
    let unreadable = ProcRef { pid: 31, ..NINE };
    let (numbers, _) = r.read(&[ProcessDetail::Network], &[NINE, unreadable]);
    assert!(
        numbers[1].net.is_none(),
        "a process that cannot be looked into has no number"
    );
    // Without the kernel's connections the view has nothing to read.
    let mut none = DetailReader::new(root.path(), None);
    assert!(
        !none
            .read(&[ProcessDetail::Network], &[NINE])
            .1
            .has(ProcessDetail::Network)
    );
}

struct TooOld;

impl SocketSource for TooOld {
    fn tcp(&mut self) -> io::Result<Vec<TcpSocket>> {
        Err(diag::too_old())
    }
}

#[test]
fn a_kernel_without_connection_counters_is_said_not_shown_as_nothing() {
    let root = procfs();
    let mut r = DetailReader::new(root.path(), Some(Box::new(TooOld)));
    let (numbers, reads) = r.read(&[ProcessDetail::Network], &[NINE]);
    assert!(reads.network_unsupported && !reads.has(ProcessDetail::Network));
    assert!(numbers[0].net.is_none());
}
