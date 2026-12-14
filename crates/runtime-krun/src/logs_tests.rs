//! The connection logs read from run directories.
use std::io::Write;

use anclav_app::{ConnectionOutcome, NotOut};

use super::*;
use crate::log_file::KEPT_ROWS;

fn logs(root: &Path) -> RunLogs {
    let root = root.to_owned();
    let dirs = root.clone();
    RunLogs::new(root, move |id| dirs.join(id.as_str()))
}

fn append(path: &Path, text: &str) {
    File::options()
        .create(true)
        .append(true)
        .open(path)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}

#[test]
fn connections_come_newest_first_with_their_bytes_and_refusals_with_why() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join(NET_LOG),
        concat!(
            r#"{"time":10.0,"event":"connect","id":1,"proto":"tcp","dest":"example.com:443","exit":"system"}"#,
            "\n",
            r#"{"time":11.0,"event":"exit","exit":"wg","state":"up"}"#,
            "\n",
            r#"{"time":12.0,"event":"connect","id":2,"proto":"tcp","dest":"deb.debian.org:80","exit":"system"}"#,
            "\n",
            r#"{"time":13.0,"event":"close","id":1,"sent":10,"received":20,"reset":false}"#,
            "\n",
            r#"{"time":14.0,"event":"fail","dest":"down.example:443","exit":"system","reason":"timed out"}"#,
            "\nnot json\n",
        ),
    )
    .unwrap();
    fs::write(
        dir.join(NET_REFUSED_LOG),
        concat!(
            r#"{"time":12.5,"event":"refuse","proto":"tcp","dest":"192.168.1.1:80","reason":"private network address","why":"privateNetwork"}"#,
            "\n"
        ),
    )
    .unwrap();
    let id = ProfileId::try_from("work").unwrap();
    let got = logs(home.path()).recent(&id, 10).unwrap();
    let dests: Vec<&str> = got.iter().map(|c| c.dest.as_str()).collect();
    assert_eq!(
        dests,
        [
            "down.example:443",
            "192.168.1.1:80",
            "deb.debian.org:80",
            "example.com:443"
        ]
    );
    assert_eq!(
        got[3].outcome,
        ConnectionOutcome::Allowed {
            sent: 10,
            received: 20,
            open: false
        }
    );
    assert!(matches!(
        got[2].outcome,
        ConnectionOutcome::Allowed { open: true, .. }
    ));
    assert_eq!(
        got[1].outcome,
        ConnectionOutcome::Refused(NotOut {
            why: "privateNetwork".into(),
            preset: None,
            hop: None,
        })
    );
    // A line of an older VMM has no code.
    assert_eq!(
        got[0].outcome,
        ConnectionOutcome::Failed(NotOut {
            why: "unknown".into(),
            preset: None,
            hop: None,
        })
    );
    assert_eq!(logs(home.path()).recent(&id, 1).unwrap().len(), 1);
}

#[test]
fn refusals_list_alone_and_what_the_settings_refused_is_counted_as_read() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    let refusal = |at: u32, dest: &str, why: &str, preset: &str| {
        format!(r#"{{"time":{at}.0,"event":"refuse","dest":"{dest}","why":"{why}"{preset}}}"#,) + "\n"
    };
    append(
        &dir.join(NET_LOG),
        r#"{"time":9.0,"event":"connect","id":1,"dest":"a.example:443"}"#,
    );
    append(&dir.join(NET_LOG), "\n");
    let preset = r#","preset":"claude-code""#;
    append(
        &dir.join(NET_REFUSED_LOG),
        &refusal(10, "statsig.anthropic.com:443", "blockedByPreset", preset),
    );
    append(
        &dir.join(NET_REFUSED_LOG),
        &refusal(11, "192.168.1.1:80", "privateNetwork", ""),
    );
    let (id, l) = (ProfileId::try_from("work").unwrap(), logs(home.path()));
    let refused = l.refused(&id, 10).unwrap();
    assert_eq!(refused.len(), 2);
    assert_eq!(refused[0].dest, "192.168.1.1:80");
    let blocked = l.blocked_since(&id, 0.0).unwrap();
    assert_eq!(blocked.count, 1, "a local address is not the settings' refusal");
    // Appended lines are counted once, on the read that finds them.
    append(
        &dir.join(NET_REFUSED_LOG),
        &refusal(12, "ads.example", "blockedByList", ""),
    );
    append(
        &dir.join(NET_REFUSED_LOG),
        &refusal(13, "ads.example:443", "blockedByList", ""),
    );
    append(
        &dir.join(NET_REFUSED_LOG),
        &refusal(14, "ads.example:80", "blockedByList", ""),
    );
    let blocked = l.blocked_since(&id, 0.0).unwrap();
    assert_eq!(blocked.count, 4);
    assert_eq!(
        blocked.most,
        Some(anclav_app::Refuser::Host("ads.example".into()))
    );
    assert_eq!(l.blocked_since(&id, 0.0).unwrap().count, 4);
}

#[test]
fn a_later_read_adds_what_was_appended_and_closes_what_it_names() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    let log = dir.join(NET_LOG);
    append(
        &log,
        "{\"time\":1.0,\"event\":\"connect\",\"id\":7,\"dest\":\"a.example:443\"}\n",
    );
    let l = logs(home.path());
    let id = ProfileId::try_from("work").unwrap();
    assert_eq!(l.recent(&id, 10).unwrap().len(), 1);
    append(
        &log,
        "{\"time\":2.0,\"event\":\"close\",\"id\":7,\"sent\":5,\"received\":6}\n\
         {\"time\":3.0,\"event\":\"connect\",\"id\":8,\"dest\":\"b.example:443\"}\n",
    );
    let got = l.recent(&id, 10).unwrap();
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].dest, "b.example:443");
    assert_eq!(
        got[1].outcome,
        ConnectionOutcome::Allowed {
            sent: 5,
            received: 6,
            open: false
        }
    );
    // Moved aside for a new one: the rows are the new file's.
    fs::rename(&log, dir.join(format!("{NET_LOG}{ROTATED_SUFFIX}"))).unwrap();
    append(
        &log,
        "{\"time\":4.0,\"event\":\"fail\",\"dest\":\"c.example:443\",\"reason\":\"x\"}\n",
    );
    let got = l.recent(&id, 10).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].dest, "c.example:443");
    // Cleared here: nothing is left, and what comes next is read.
    l.clear().unwrap();
    assert!(l.recent(&id, 10).unwrap().is_empty());
    append(
        &log,
        "{\"time\":5.0,\"event\":\"fail\",\"dest\":\"d.example:443\",\"reason\":\"x\"}\n",
    );
    assert_eq!(l.recent(&id, 10).unwrap()[0].dest, "d.example:443");
}

#[test]
fn only_the_newest_rows_are_kept_between_reads() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    let line = |i: usize| format!("{{\"time\":{i}.0,\"event\":\"connect\",\"id\":{i},\"dest\":\"h{i}\"}}\n");
    let many: String = (0..KEPT_ROWS + 10).map(line).collect();
    append(&dir.join(NET_LOG), &many);
    let l = logs(home.path());
    let id = ProfileId::try_from("work").unwrap();
    let got = l.recent(&id, usize::MAX).unwrap();
    assert_eq!(got.len(), KEPT_ROWS);
    assert_eq!(got[0].dest, format!("h{}", KEPT_ROWS + 9));
    // A close for a row no longer kept changes nothing; one kept is closed.
    append(
        &dir.join(NET_LOG),
        &format!(
            "{{\"time\":9999.0,\"event\":\"close\",\"id\":0,\"sent\":1,\"received\":1}}\n\
             {{\"time\":9999.0,\"event\":\"close\",\"id\":{},\"sent\":1,\"received\":1}}\n",
            KEPT_ROWS + 9
        ),
    );
    let got = l.recent(&id, 1).unwrap();
    assert!(matches!(
        got[0].outcome,
        ConnectionOutcome::Allowed { open: false, .. }
    ));
}

#[test]
fn clearing_empties_current_files_and_removes_rotated_ones() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("work");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(NET_LOG), "x\n").unwrap();
    fs::write(dir.join(format!("{NET_LOG}{ROTATED_SUFFIX}")), "y\n").unwrap();
    let l = logs(home.path());
    assert_eq!(l.size_bytes().unwrap(), 4);
    assert_eq!(l.prune(Duration::from_secs(3600)).unwrap(), 0, "nothing is old");
    l.clear().unwrap();
    assert_eq!(l.size_bytes().unwrap(), 0);
    assert!(dir.join(NET_LOG).exists(), "the VMM keeps appending to it");
    assert!(!dir.join(format!("{NET_LOG}{ROTATED_SUFFIX}")).exists());
}
