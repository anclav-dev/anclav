//! What runs in a real machine (part of the `vm` test binary): a `sleep` the
//! machine's user started shows among its processes, ends when asked, and the
//! machine's init and its agent are never ended.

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
    e.ok(&["stop", ID]);
}
