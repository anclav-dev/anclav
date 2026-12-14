//! The host's engine against the guest's server over a socket pair, on two folders.
#![allow(dead_code, reason = "each test file uses some of these")]

use std::fs;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use anclav_sync::client::Conn;
use anclav_sync::{Changes, Engine, Limits, Project, WORK_DIR, serve};

pub struct Pair {
    pub _dirs: tempfile::TempDir,
    pub host: PathBuf,
    pub guest_home: PathBuf,
    pub project: Project,
}

impl Pair {
    pub fn new() -> Self {
        let dirs = tempfile::tempdir().unwrap();
        let host = dirs.path().join("host/proj");
        let guest_home = dirs.path().join("guest");
        fs::create_dir_all(&host).unwrap();
        fs::create_dir_all(&guest_home).unwrap();
        let project = Project {
            name: "proj".into(),
            host_dir: host.clone(),
            guest_dir: guest_home
                .join(WORK_DIR)
                .join("proj")
                .to_string_lossy()
                .into_owned(),
            ignore: vec!["*.log".into()],
            markers: vec![dirs.path().join("host").to_string_lossy().into_owned()],
            state_file: dirs.path().join("state.json"),
            binding: "b1".into(),
            limits: Limits {
                min_free: 0,
                ..Limits::default()
            },
            keep_git_identity: false,
        };
        Self {
            _dirs: dirs,
            host,
            guest_home,
            project,
        }
    }

    pub fn guest(&self) -> PathBuf {
        self.guest_home.join(WORK_DIR).join("proj")
    }

    /// A stream to a fresh server on the guest's folder.
    pub fn conn(&self) -> Conn {
        let (host, guest) = UnixStream::pair().unwrap();
        let home = self.guest_home.clone();
        std::thread::spawn(move || {
            let out = guest.try_clone().unwrap();
            let _ = serve(guest, out, &home);
        });
        Conn::open(host, &self.project.name, &self.project.ignore, false).unwrap()
    }

    /// Cycles until nothing is left to do; returns the changes made.
    pub fn settle(engine: &mut Engine, conn: &mut Conn) -> usize {
        let mut total = 0;
        for _ in 0..5 {
            let c = engine
                .cycle(conn, 1_796_743_812, Changes::All, Changes::All)
                .unwrap();
            total += c.changes - c.refused;
            // Done, or only what stays refused (a folder kept on purpose) is left.
            if c.changes == c.refused {
                return total;
            }
        }
        panic!("never settled: {:?}", engine.status());
    }
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

/// Sets a file's time, so which edit is newer does not depend on the clock.
pub fn touch(path: &Path, secs: u64) {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}
