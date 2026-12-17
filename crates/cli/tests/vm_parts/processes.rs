//! What runs in a real machine (part of the `vm` test binary): a `sleep` the
//! machine's user started shows among its processes, ends when asked, and the
//! machine's init and its agent are never ended. Each view's numbers come
//! from the real kernel (an ssh session's TCP traffic, the storage bytes, the
//! open files), and what reading them costs the agent is measured.

use std::process::{Command, Stdio};
use std::time::Duration;

use super::{Anclav, one_vm};

const ID: &str = "processes-test";

/// What a refused command said.
fn refused(e: &Anclav, args: &[&str]) -> String {
    let out = e.run(args);
    assert!(!out.status.success(), "anclav {args:?} did not fail");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The line of the process whose arguments are `args`, if it runs.
fn line_of(listing: &str, args: &str) -> Option<String> {
    listing
        .lines()
        .find(|l| l.ends_with(&format!(" sleep {args}")))
        .map(str::to_owned)
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn a_sleep_shows_ends_when_asked_and_init_and_the_agent_stay() {
    let _one = one_vm();
    let e = Anclav::new("Processes Test", ID, &[]);
    e.ok(&["start", ID]);
    e.ok(&["ssh", ID, "nohup sleep 300 >/dev/null 2>&1 & echo started"]);

    let listing = e.ok(&["process", "ls", ID]);
    assert!(listing.starts_with("CPU "), "{listing}");
    let line = line_of(&listing, "300");
    assert!(line.is_some(), "no sleep in:\n{listing}");
    let line = line.unwrap();
    let pid = line.split_whitespace().next().unwrap().to_owned();
    assert!(!line.contains("protected") && !line.contains("system"), "{line}");
    let init = listing.lines().find(|l| l.split_whitespace().next() == Some("1"));
    assert!(init.is_some(), "no init in:\n{listing}");
    let init = init.unwrap();
    assert!(init.contains("protected"), "{init}");
    let lower = listing.to_lowercase();
    assert!(
        !lower.contains("anclav") && !lower.contains("enclave"),
        "nothing in the machine names Anclav"
    );

    e.ok(&["process", "kill", ID, &pid]);
    let after = e.ok(&["process", "ls", ID]);
    assert!(line_of(&after, "300").is_none(), "still runs:\n{after}");

    let said = refused(&e, &["process", "kill", ID, "1", "--force"]);
    assert!(said.contains("cannot be ended"), "{said}");
    let agent = after
        .lines()
        .find(|l| l.contains(" guest-agent") && l.contains("protected"));
    assert!(agent.is_some(), "no agent in:\n{after}");
    let agent = agent.unwrap();
    let agent_pid = agent.split_whitespace().next().unwrap();
    let said = refused(&e, &["process", "kill", ID, agent_pid]);
    assert!(said.contains("cannot be ended"), "{said}");
    views(&e);
    cost(&e, agent_pid);
    e.ok(&["stop", ID]);
}

/// The value of `key=` on `line`, when it was read.
fn number(line: &str, key: &str) -> Option<u64> {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(key))
        .and_then(|v| v.trim_end_matches("ms").parse().ok())
}

fn views(e: &Anclav) {
    // An ssh session open meanwhile: its sshd talks TCP over loopback.
    let mut session = Command::new(&e.bin)
        .args(["ssh", ID, "sleep 25"])
        .env("ANCLAV_HOME", e.data())
        .env("ANCLAV_VAULT", "file")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let net = e.ok(&["process", "ls", ID, "--view", "network", "--samples", "2"]);
    let sshd: Vec<&str> = net.lines().filter(|l| l.contains(" sshd")).collect();
    assert!(
        sshd.iter().any(|l| number(l, "received=").is_some_and(|b| b > 0)),
        "no TCP traffic of an sshd in:\n{net}"
    );
    let _ = session.kill();
    let _ = session.wait();

    let disk = e.ok(&["process", "ls", ID, "--view", "disk"]);
    // The agent may look into every process; one that ended while it was
    // read has none.
    let unread = disk
        .lines()
        .filter(|l| l.contains("read=") && number(l, "read=").is_none())
        .count();
    assert!(unread <= 2, "{disk}");
    let memory = e.ok(&["process", "ls", ID, "--view", "memory"]);
    let init = memory.lines().find(|l| l.split_whitespace().next() == Some("1"));
    assert!(
        init.and_then(|l| number(l, "files=")).is_some_and(|n| n > 0),
        "{memory}"
    );
    let cpu = e.ok(&["process", "ls", ID, "--view", "cpu", "--samples", "3"]);
    assert!(
        cpu.lines()
            .filter(|l| l.contains("threads="))
            .all(|l| number(l, "threads=").is_some_and(|n| n >= 1)),
        "{cpu}"
    );
    assert!(cpu.lines().any(|l| number(l, "wakeups=").is_some()), "{cpu}");
}

/// The agent's processor time so far (ticks) and its resident memory (kB).
fn agent_use(e: &Anclav, pid: &str) -> (u64, u64) {
    let out = e.ok(&[
        "ssh",
        ID,
        &format!("cat /proc/{pid}/stat; grep VmRSS /proc/{pid}/status"),
    ]);
    let stat = out.lines().next().unwrap_or_default();
    let rest: Vec<&str> = stat
        .rsplit_once(')')
        .map_or("", |r| r.1)
        .split_whitespace()
        .collect();
    let ticks = rest[11].parse::<u64>().unwrap() + rest[12].parse::<u64>().unwrap();
    let rss = out
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap_or(0);
    (ticks, rss)
}

/// What each view costs the agent: its processor time over 20 samples (the
/// guest's clock ticks are 100 a second), and its memory after them.
fn cost(e: &Anclav, pid: &str) {
    const SAMPLES: &str = "20";
    let (t0, _) = agent_use(e, pid);
    std::thread::sleep(Duration::from_secs(20));
    let (t1, rss) = agent_use(e, pid);
    eprintln!("PM-COST unwatched: {} ticks in 20 s, rss {rss} kB", t1 - t0);
    for view in [None, Some("cpu"), Some("memory"), Some("disk"), Some("network")] {
        let (before, _) = agent_use(e, pid);
        let mut args = vec!["process", "ls", ID, "--samples", SAMPLES];
        if let Some(v) = view {
            args.extend(["--view", v]);
        }
        e.ok(&args);
        let (after, rss) = agent_use(e, pid);
        eprintln!(
            "PM-COST {}: {} ticks over {SAMPLES} samples, rss {rss} kB",
            view.unwrap_or("basic"),
            after - before
        );
    }
}
