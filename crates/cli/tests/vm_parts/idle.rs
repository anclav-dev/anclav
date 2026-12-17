//! A machine nobody uses stops by itself, the orderly way, and says so; an open
//! ssh session keeps it running however long it lasts (part of the `vm` test
//! binary).

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{Anclav, one_vm};

/// Short, so the test is: the settings keep any number of seconds.
const STOP_AFTER: Duration = Duration::from_secs(8);
const GIVE_BACK_AFTER: Duration = Duration::from_secs(3);
/// How often the test looks: the machine itself times its idle.
const LOOK: Duration = Duration::from_secs(1);
/// After its last use a machine counts as in use for 30 s more, then warns for
/// 60 s before it stops (ADR 0033); its activity is probed every 15 s.
const ACTIVE_THEN_WARNED: Duration = Duration::from_secs(30 + 60 + 15);

impl Anclav {
    fn state(&self) -> String {
        let list = self.ok(&["list"]);
        list.lines()
            .find(|l| l.starts_with(self.id))
            .unwrap_or_default()
            .to_owned()
    }
}

#[test]
#[ignore = "boots a VM; run with cargo xtask vm-test"]
fn an_unused_machine_stops_by_itself_and_an_open_session_keeps_it_running() {
    let _one = one_vm();
    let e = Anclav::new("Idle Test", "idle-test", &[]);
    let settings = format!(
        r#"{{"idle":{{"stop":true,"stop_after_s":{},"give_back_memory":true,"give_back_after_s":{}}}}}"#,
        STOP_AFTER.as_secs(),
        GIVE_BACK_AFTER.as_secs()
    );
    std::fs::write(e.data().join("settings.json"), settings).unwrap();
    e.ok(&["start", "idle-test"]);

    // A session that does nothing for three times the idle time, as a
    // terminal left alone does, then ends.
    let opened = Instant::now();
    let session = Command::new(&e.bin)
        .args([
            "ssh",
            "idle-test",
            &format!("sleep {}", (STOP_AFTER * 3).as_secs()),
        ])
        .env("ANCLAV_HOME", e.data())
        .env("ANCLAV_VAULT", "file")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(session.status.success(), "{session:?}");
    assert!(opened.elapsed() >= STOP_AFTER * 3);
    let state = e.state();
    assert!(
        state.contains("running"),
        "an open session kept it running: {state}"
    );

    let ended = Instant::now();
    let deadline = ended + ACTIVE_THEN_WARNED + STOP_AFTER * 4;
    let stopped = loop {
        let state = e.state();
        if !state.contains("running") {
            break state;
        }
        assert!(
            Instant::now() < deadline,
            "still running long after its last use: {state}"
        );
        std::thread::sleep(LOOK);
    };
    assert!(stopped.contains("stopped while unused"), "{stopped}");
    assert!(
        ended.elapsed() >= STOP_AFTER - LOOK,
        "it waited for the idle time after the session ended: {:?}",
        ended.elapsed()
    );
    // A start the person asks for is an ordinary start again.
    e.ok(&["start", "idle-test"]);
    let state = e.state();
    assert!(state.contains("running"), "{state}");
}
