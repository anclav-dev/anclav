//! What a large project's sync state costs in memory, both sides in one process:
//! `cargo test --release -p anclav-sync --test memory -- --ignored --nocapture`.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;
use std::os::unix::net::UnixStream;
use std::process::Command;

use anclav_sync::client::Conn;
use anclav_sync::{Changes, Engine, Limits, Project, WORK_DIR, serve};

fn rss_mib() -> f64 {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .unwrap()
        / 1024.0
}

#[test]
#[ignore = "makes 50 000 files; a measurement"]
fn the_state_of_fifty_thousand_files() {
    let dirs = tempfile::tempdir().unwrap();
    let host = dirs.path().join("host");
    let home = dirs.path().join("guest");
    for i in 0..50_000 {
        let d = host.join(format!("src/d{:03}", i / 500));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("f{i}.txt")), format!("line {i}\n")).unwrap();
    }
    fs::create_dir_all(&home).unwrap();
    let project = Project {
        name: "proj".into(),
        host_dir: host.clone(),
        guest_dir: home.join(WORK_DIR).join("proj").to_string_lossy().into_owned(),
        ignore: vec![],
        markers: vec!["/nonexistent-marker".into()],
        state_file: dirs.path().join("state.json"),
        binding: "b".into(),
        limits: Limits::default(),
        keep_git_identity: false,
        unsynced_marker: None,
    };
    let before = rss_mib();
    let (a, b) = UnixStream::pair().unwrap();
    let h = home.clone();
    std::thread::spawn(move || {
        let out = b.try_clone().unwrap();
        let _ = serve(b, out, &h);
    });
    let mut conn = Conn::open(a, "proj", &[], false).unwrap();
    let mut engine = Engine::new(project);
    let t = std::time::Instant::now();
    engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    let first = t.elapsed();
    engine.save();
    let after = rss_mib();
    eprintln!("first sync {first:?}, RSS {before:.0} -> {after:.0} MiB (both sides' state and caches)");
    let path = "src/d000/f0.txt";
    let guest = home.join(WORK_DIR).join("proj");
    for from_host in [true, false] {
        let (src, dst) = if from_host {
            (&host, &guest)
        } else {
            (&guest, &host)
        };
        let mut times = Vec::new();
        for i in 0..21 {
            let text = format!("edit {i} from host {from_host}");
            let changed = Changes::Paths([path.to_owned()].into());
            let (host_changes, guest_changes) = if from_host {
                (changed, Changes::Nothing)
            } else {
                (Changes::Nothing, changed)
            };
            let t = std::time::Instant::now();
            fs::write(src.join(path), &text).unwrap();
            let cycle = engine.cycle(&mut conn, 0, host_changes, guest_changes).unwrap();
            times.push(t.elapsed());
            assert_eq!((cycle.changes, cycle.refused), (1, 0));
            assert_eq!(fs::read_to_string(dst.join(path)).unwrap(), text);
        }
        times.sort_unstable();
        let source = if from_host { "host" } else { "guest" };
        eprintln!(
            "one edit on {source}, median {:?}, p95 {:?}",
            times[10], times[19]
        );
    }
}
