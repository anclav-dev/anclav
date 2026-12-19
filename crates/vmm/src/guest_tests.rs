//! The guest agent's channel, from the agent's side of a socket pair.
#![allow(clippy::panic, reason = "a test fails by panicking")]

use super::*;
use anclav_domain::{EnvVar, GuestAddressing, Hostname, Locale, MachineId, Timezone, UserName, Uuid};
use anclav_guest_protocol::{BootMode, GuestDevice};
use std::sync::Arc;
use std::time::Duration;

fn device() -> GuestDevice {
    GuestDevice {
        revision: 3,
        hostname: Hostname::try_from("dev-1").unwrap(),
        user: UserName::try_from("dev").unwrap(),
        authorized_keys: vec!["ssh-ed25519 AAAA test".into()],
        machine_id: MachineId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
        fs_uuid: Uuid::try_from("01234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
        part_uuid: Uuid::try_from("11234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
        timezone: Timezone::try_from("UTC").unwrap(),
        locale: Locale::try_from("en_US.UTF-8").unwrap(),
    }
}

/// The host side of one agent session on a socket pair; returns the agent's end.
fn session_with(board: &Arc<StatusBoard>, link: &Arc<AgentLink>) -> (BufReader<UnixStream>, UnixStream) {
    let (host, agent) = UnixStream::pair().unwrap();
    let (b, l) = (Arc::clone(board), Arc::clone(link));
    std::thread::spawn(move || {
        let configure = |secrets, endpoints, computer_tools| HostMessage::Configure {
            mode: BootMode::Provision,
            device: device(),
            network: GuestAddressing::QEMU_USER,
            environment: vec![EnvVar::new("DO_NOT_TRACK", "1").unwrap()],
            secrets,
            endpoints,
            authority: None,
            computer_tools,
            codex_no_telemetry: false,
            accounts: BootAccounts::default(),
            browser_tabs: false,
        };
        let days = tempfile::tempdir().unwrap();
        let used = Use {
            idle: Arc::new(Idle::new(anclav_vmm_protocol::IdlePolicy::default())),
            book: Arc::new(Book::open(
                days.path().join("activity.json"),
                jiff::tz::TimeZone::UTC,
            )),
            trusted: Arc::default(),
            ports: crate::port_forward::PortManager::new(days.path().join("ports.sock"), Arc::clone(&b), &[]),
        };
        let _ = session(&host, &b, &l, &used, &configure);
    });
    (BufReader::new(agent.try_clone().unwrap()), agent)
}

fn hello(w: &mut UnixStream) {
    hello_with(w, false);
}

/// `current`: an agent of today, which sets the clock and moves files.
fn hello_with(w: &mut UnixStream, current: bool) {
    let msg = GuestMessage::Hello {
        protocol: PROTOCOL_VERSION,
        agent_version: "test".into(),
        applied_revision: None,
        sets_clock: current,
        moves_files: current,
    };
    send(w, &msg).unwrap();
}

fn settle(board: &StatusBoard, phase: Phase) -> anclav_vmm_protocol::VmStatus {
    for _ in 0..200 {
        let s = board.get();
        if s.phase == phase {
            return s;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never reached {phase:?}: {:?}", board.get());
}

#[test]
fn the_agent_gets_its_device_and_network_and_its_reports_become_phases() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    board.fail(Fault::AgentSilent, "left over from an earlier boot");
    let link = Arc::new(AgentLink::default());
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    let HostMessage::Configure {
        mode,
        device: d,
        network,
        environment,
        secrets,
        endpoints,
        authority,
        computer_tools,
        codex_no_telemetry,
        accounts,
        browser_tabs: _,
    } = recv(&mut r).unwrap()
    else {
        panic!("no configuration");
    };
    assert!(
        computer_tools.is_empty(),
        "provisioning never enables computer tools"
    );
    assert!(
        !codex_no_telemetry,
        "provisioning never enables codex telemetry config"
    );
    assert!(authority.is_none(), "a provisioning boot trusts nothing new");
    assert!(accounts.is_empty(), "accounts are made so on a run boot");
    assert!(
        secrets.is_empty() && endpoints.is_empty(),
        "no keys or endpoints were given"
    );
    assert_eq!(
        (mode, d.revision, network),
        (BootMode::Provision, 3, GuestAddressing::QEMU_USER)
    );
    assert_eq!(environment[0].to_string(), "DO_NOT_TRACK=1");
    assert_eq!(
        settle(&board, Phase::Booting).error,
        None,
        "hello clears the old error"
    );
    send(&mut w, &GuestMessage::Applied { revision: 3 }).unwrap();
    assert_eq!(settle(&board, Phase::Applied).applied_revision, Some(3));
    assert!(link.power_off());
    assert_eq!(recv::<HostMessage>(&mut r).unwrap(), HostMessage::PowerOff);
}

#[test]
fn a_failure_report_carries_the_agents_error_for_the_log_only() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let (mut r, mut w) = session_with(&board, &Arc::new(AgentLink::default()));
    hello(&mut w);
    let _: HostMessage = recv(&mut r).unwrap();
    let error = "locale: unknown locale xx_XX".to_owned();
    send(&mut w, &GuestMessage::Failed { error: error.clone() }).unwrap();
    let failed = settle(&board, Phase::Failed);
    assert_eq!(failed.error, Some(error), "the log's");
    assert_eq!(failed.fault, Some(Fault::AgentFailed), "the person's");
}

#[test]
fn an_ask_waits_for_its_own_answer_and_hears_when_the_agent_goes() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let link = Arc::new(AgentLink::default());
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    let _configure: HostMessage = recv(&mut r).unwrap();
    let first = Arc::clone(&link);
    let asked = std::thread::spawn(move || {
        first.ask(
            |request| HostMessage::Remove {
                request,
                packages: vec![],
                environment: vec![],
            },
            Duration::from_secs(5),
        )
    });
    let HostMessage::Remove { request, .. } = recv(&mut r).unwrap() else {
        panic!("no removal");
    };
    // Another request's answer is not this one's.
    send(
        &mut w,
        &GuestMessage::Done {
            request: request + 7,
            result: Ok(1),
        },
    )
    .unwrap();
    send(
        &mut w,
        &GuestMessage::Done {
            request,
            result: Ok(42),
        },
    )
    .unwrap();
    assert_eq!(asked.join().unwrap(), Ok(42));
    assert_eq!(
        link.ask(
            |request| HostMessage::Remove {
                request,
                packages: vec![],
                environment: vec![]
            },
            Duration::from_millis(50)
        ),
        Err(Unanswered::Late),
        "an ask the agent leaves unanswered is late"
    );
    let _late: HostMessage = recv(&mut r).unwrap();
    // The agent goes away: a waiting ask is told so at once.
    let second = Arc::clone(&link);
    let waiting = std::thread::spawn(move || {
        second.ask(
            |request| HostMessage::Remove {
                request,
                packages: vec![],
                environment: vec![],
            },
            Duration::from_secs(5),
        )
    });
    let _ask: HostMessage = recv(&mut r).unwrap();
    drop(w);
    drop(r);
    assert!(waiting.join().unwrap().is_err());
}

fn key(value: &str) -> SecretVar {
    SecretVar {
        name: "ANTHROPIC_API_KEY".into(),
        value: anclav_domain::SecretValue::try_from(value.to_owned()).unwrap(),
    }
}

fn configured_keys(r: &mut BufReader<UnixStream>) -> Vec<SecretVar> {
    match recv(r).unwrap() {
        HostMessage::Configure { secrets, .. } => secrets,
        other => panic!("no configuration: {other:?}"),
    }
}

#[test]
fn every_connection_of_the_agent_gets_the_keys_as_they_are_now() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let link = Arc::new(AgentLink::new(vec![key("first-key-1")], vec![], vec![]));
    // Set while the guest boots, before the agent is there: kept, not refused.
    link.set_secrets(vec![key("second-key-2")]);
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    assert_eq!(configured_keys(&mut r), [key("second-key-2")]);
    // Forgotten while it runs: the agent hears it now...
    link.set_secrets(vec![]);
    assert_eq!(
        recv::<HostMessage>(&mut r).unwrap(),
        HostMessage::Secrets { secrets: vec![] }
    );
    // ...and an agent that restarts does not get the old key back.
    drop((r, w));
    link.gone();
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    assert!(configured_keys(&mut r).is_empty());
}

fn unix_ms() -> u64 {
    u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

#[test]
fn an_agent_that_sets_the_clock_is_told_the_time_once_ready_and_after_a_wake() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let link = Arc::new(AgentLink::default());
    let (mut r, mut w) = session_with(&board, &link);
    hello_with(&mut w, true);
    let _configure: HostMessage = recv(&mut r).unwrap();
    // Not before the agent's start-up is done: it reads the time only then.
    r.get_ref()
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    assert!(recv::<HostMessage>(&mut r).is_err(), "no clock before Ready");
    r.get_ref().set_read_timeout(None).unwrap();
    let before = unix_ms();
    send(&mut w, &GuestMessage::Ready).unwrap();
    let HostMessage::Clock { unix_ms: told } = recv(&mut r).unwrap() else {
        panic!("no clock once ready");
    };
    assert!((before..=unix_ms()).contains(&told), "{told}");
    // The idle loop saw a wake: told again.
    assert!(link.set_clock());
    assert!(matches!(recv(&mut r).unwrap(), HostMessage::Clock { .. }));
    // Gone: nothing is told until an agent says it sets the clock again.
    drop((r, w));
    link.gone();
    assert!(!link.set_clock());
}

#[test]
fn an_older_agent_is_never_sent_a_move_it_could_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let link = Arc::new(AgentLink::default());
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    let _configure: HostMessage = recv(&mut r).unwrap();
    let ask = anclav_domain::FileAsk::Move {
        path: anclav_domain::GuestPath::try_from("/home/dev/app").unwrap(),
        to: anclav_domain::GuestPath::try_from("/home/dev/work/app").unwrap(),
    };
    let answer = link.ask_files(ask, Duration::from_secs(1)).unwrap();
    assert_eq!(answer, Err(FileRefusal::OlderImage));
    r.get_ref()
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    assert!(recv::<HostMessage>(&mut r).is_err(), "nothing was sent");
}

#[test]
fn computer_tools_push_live_and_persist_across_agent_reconnects() {
    let dir = tempfile::tempdir().unwrap();
    let board = Arc::new(StatusBoard::new(dir.path().join("status.json")));
    let link = Arc::new(AgentLink::new(vec![], vec![], vec!["cargo".into()]));
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    match recv::<HostMessage>(&mut r).unwrap() {
        HostMessage::Configure { computer_tools, .. } => assert_eq!(computer_tools, ["cargo"]),
        other => panic!("expected Configure, got {other:?}"),
    }

    link.set_computer_tools(2, vec!["cargo".into(), "xcodebuild".into()]);
    assert_eq!(
        recv::<HostMessage>(&mut r).unwrap(),
        HostMessage::ComputerTools {
            tools: vec!["cargo".into(), "xcodebuild".into()]
        }
    );

    // An older generation arriving out of order must not overwrite the newer tool list.
    link.set_computer_tools(1, vec!["stale".into()]);
    r.get_ref()
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    assert!(
        recv::<HostMessage>(&mut r).is_err(),
        "stale generation must not be sent"
    );

    drop((r, w));
    link.gone();
    let (mut r, mut w) = session_with(&board, &link);
    hello(&mut w);
    match recv::<HostMessage>(&mut r).unwrap() {
        HostMessage::Configure { computer_tools, .. } => {
            assert_eq!(computer_tools, ["cargo", "xcodebuild"]);
        }
        other => panic!("expected Configure on reconnect, got {other:?}"),
    }
}
