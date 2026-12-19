use anclav_app::MachinePhase;
use anclav_domain::BrowserFault;

use super::*;

fn running(reach: MachineReach, browser: Option<BrowserStatus>) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: Some(1),
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: Vec::new(),
        browser,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

fn stopped() -> RuntimeStatus {
    RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    }
}

#[test]
fn startup_then_live_dedups_publish_and_exits_when_browser_closes() {
    let mut state = PollState::default();
    let launching = running(
        MachineReach::Connected,
        Some(BrowserStatus::Stopped { closed_unused: None }),
    );
    assert_eq!(
        step(&mut state, Some(&launching), Duration::from_secs(1)),
        PollAction::Wait {
            delay: REMOTE_START_POLL,
            publish: true,
        }
    );
    // Unchanged while still launching skips redundant publish.
    assert_eq!(
        step(&mut state, Some(&launching), Duration::from_secs(2)),
        PollAction::Wait {
            delay: REMOTE_START_POLL,
            publish: false,
        }
    );
    // Past startup grace backs off to live cadence.
    assert_eq!(
        step(&mut state, Some(&launching), REMOTE_START_GRACE),
        PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: false,
        }
    );

    let live = running(
        MachineReach::Connected,
        Some(BrowserStatus::Running {
            opened: 0,
            run: 1,
            limited: false,
            dialog: false,
            tabs: 0,
        }),
    );
    assert_eq!(
        step(&mut state, Some(&live), Duration::from_secs(3)),
        PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: true,
        }
    );
    // Quiet live tick skips redundant publish.
    assert_eq!(
        step(&mut state, Some(&live), Duration::from_secs(5)),
        PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: false,
        }
    );

    // Once browser closes after having run, publish once and stop the watcher.
    assert_eq!(
        step(&mut state, Some(&launching), Duration::from_secs(7)),
        PollAction::Stop { publish: true }
    );
}

#[test]
fn failure_stop_unreachable_and_errors_behave_cleanly() {
    let mut state = PollState::default();
    assert_eq!(
        step(&mut state, None, Duration::from_secs(1)),
        PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: false,
        }
    );
    let unreached = running(MachineReach::Unreachable { since: 10 }, None);
    assert_eq!(
        step(&mut state, Some(&unreached), Duration::from_secs(1)),
        PollAction::Wait {
            delay: REMOTE_LIVE_POLL,
            publish: true,
        }
    );
    let failed = running(
        MachineReach::Connected,
        Some(BrowserStatus::Failed {
            error: "boom".into(),
            why: BrowserFault::Failed,
        }),
    );
    assert_eq!(
        step(&mut state, Some(&failed), Duration::from_secs(2)),
        PollAction::Stop { publish: true }
    );
    let mut stop_state = PollState::default();
    assert_eq!(
        step(&mut stop_state, Some(&stopped()), Duration::from_secs(1)),
        PollAction::Stop { publish: true }
    );
}

#[test]
fn watcher_guard_clears_active_entry_on_drop() {
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    let key = "guard-drop-test-id";
    let (token, _) = register_watcher(key).expect("first registration succeeds");
    {
        let _guard = RemoteWatcherGuard {
            id: key.to_owned(),
            token,
        };
        assert!(
            active
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(key)
        );
    }
    assert!(
        !active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(key)
    );
}

#[test]
fn generation_bump_rearms_stopping_watcher_instead_of_exiting() {
    let key = "rearm-generation-test-id";
    let (token, mut seen_gen) = register_watcher(key).expect("first registration succeeds");
    let guard = RemoteWatcherGuard {
        id: key.to_owned(),
        token,
    };

    // Reopen while existing watcher is running/sleeping bumps generation instead of spawning a second one.
    assert_eq!(register_watcher(key), None);
    assert_eq!(rearmed_generation(key, token, seen_gen), Some(1));

    // Stopping check sees the bump and re-arms rather than removing the entry.
    let next = finish_or_rearm(key, token, seen_gen);
    assert_eq!(next, Some(1));
    seen_gen = next.unwrap_or(seen_gen);
    assert_eq!(rearmed_generation(key, token, seen_gen), None);

    // Once no further reopen happened, finish_or_rearm removes the entry atomically and allows exit.
    assert_eq!(finish_or_rearm(key, token, seen_gen), None);

    // A new watcher registered before the old guard drops must not be removed by the old guard.
    let (next_token, _) = register_watcher(key).expect("new watcher after clean finish");
    drop(guard);
    let active = REMOTE_BROWSER_WATCHERS.get_or_init(Mutex::default);
    assert_eq!(
        active
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .map(|e| e.token),
        Some(next_token)
    );
    assert_eq!(finish_or_rearm(key, next_token, 0), None);
}
