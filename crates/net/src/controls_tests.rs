use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

use tokio::sync::{Notify, mpsc};

use super::*;
use crate::Config;
use crate::entry::Entry;
use crate::exit::Exit;
use crate::health::ExitReport;
use crate::local::LocalRoutes;
use crate::locate::{Located, Verified};
use crate::pin::{ExitPin, PinGate, PinMismatch, PinMode};
use crate::tor::{TorConfig, TorExit};

fn test_stack(exit: Exit, exit_pin: ExitPin, dir: &std::path::Path) -> Stack {
    let (opened_tx, _opened_rx) = mpsc::unbounded_channel();
    let cfg = Config {
        exit,
        entry: Entry::Direct,
        guest_mac: [0x52, 0x54, 0, 1, 2, 3],
        guest: Ipv4Addr::new(10, 0, 2, 15),
        prefix_len: 24,
        gateway: Ipv4Addr::new(10, 0, 2, 2),
        dns: Ipv4Addr::new(10, 0, 2, 3),
        log: dir.join("conn.log"),
        log_keep_days: 7,
        log_rotate_bytes: crate::ROTATE_AT,
        blocked: Vec::new(),
        local: LocalRoutes::default(),
        echo: Some(ECHO),
        exit_pin,
        pin_check_interval: None,
        journal: None,
    };
    Stack::new(&cfg, opened_tx, Arc::new(Notify::new())).unwrap()
}

fn verified(ip: [u8; 4], country: &str) -> Verified {
    let loc = Located {
        ip: IpAddr::from(ip),
        country: Some(country.to_owned()),
        city: None,
        timezone: None,
        coords: None,
    };
    Verified {
        cross_checked: true,
        observations: vec![loc.clone(), loc.clone()],
        located: loc,
    }
}

#[tokio::test]
async fn stale_lookup_outcome_is_discarded_after_restart_on_set_pin() {
    let dir = tempfile::tempdir().unwrap();
    let mut stack = test_stack(Exit::None, ExitPin::Off, dir.path());
    let (found_tx, mut found_rx) = mpsc::unbounded_channel::<TaggedLookup>();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_sink = Arc::clone(&seen);
    let sink: LocatedSink = Box::new(move |loc| {
        seen_sink.lock().unwrap().push(loc.clone());
    });

    let mut lookup = Lookup::default();
    lookup.start(
        &mut stack,
        Some(ECHO),
        Some(done_tx),
        &found_tx,
        #[cfg(feature = "test-peer")]
        None,
    );
    let (gen1, _) = found_rx.recv().await.unwrap();
    assert_eq!(gen1, 1);

    // Enable an active pin live and restart lookup before gen 1 is delivered.
    stack.set_pin(ExitPin::Country {
        expected: Some("NL".into()),
    });
    assert_eq!(stack.exit_status(), ExitReport::from_pin_gate(&PinGate::Pending));
    lookup.restart(
        &mut stack,
        Some(ECHO),
        None,
        &found_tx,
        #[cfg(feature = "test-peer")]
        None,
    );
    let (gen2, _) = found_rx.recv().await.unwrap();
    assert_eq!(gen2, 2);

    // Delivering the stale gen 1 result (even matching NL) must be ignored completely.
    lookup.end(
        &mut stack,
        gen1,
        Ok(verified([203, 0, 113, 7], "NL")),
        Some(&sink),
    );
    assert_eq!(
        stack.exit_status(),
        ExitReport::from_pin_gate(&PinGate::Pending),
        "stale pre-pin lookup must not open the newly enabled pin"
    );
    assert!(seen.lock().unwrap().is_empty());
    assert!(done_rx.try_recv().is_err(), "carried waiter waits for gen 2");

    // Delivering the current gen 2 result opens the pin and wakes the carried waiter.
    lookup.end(
        &mut stack,
        gen2,
        Ok(verified([203, 0, 113, 7], "NL")),
        Some(&sink),
    );
    assert_eq!(stack.exit_status().and_then(|r| r.down), None);
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(done_rx.try_recv().is_ok());
}

#[test]
fn new_tor_circuit_regates_active_pin_pending_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let tor = TorExit::new(TorConfig {
        state_dir: dir.path().join("state"),
        cache_dir: dir.path().join("cache"),
        bridges: Vec::new(),
    });
    let mut stack = test_stack(
        Exit::Tor(tor),
        ExitPin::Country {
            expected: Some("NL".into()),
        },
        dir.path(),
    );
    stack.observe_location(verified([203, 0, 113, 7], "NL"));
    assert_eq!(
        stack.exit_status().and_then(|r| r.down),
        None,
        "open after matching NL verification"
    );

    assert!(stack.new_tor_circuit());
    assert_eq!(
        stack.exit_status(),
        ExitReport::from_pin_gate(&PinGate::Pending),
        "Tor circuit rotation must immediately re-gate active pin fail-closed"
    );

    // New circuit in another country must fail closed with Mismatch.
    stack.observe_location(verified([198, 51, 100, 9], "DE"));
    assert_eq!(
        stack.exit_status(),
        ExitReport::from_pin_gate(&PinGate::Mismatch(PinMismatch {
            mode: PinMode::Country,
            expected: "NL".into(),
            observed: "DE".into(),
        }))
    );
}

#[test]
fn new_tor_circuit_ignores_non_tor_and_keeps_unpinned_tor_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut sys = test_stack(
        Exit::System,
        ExitPin::Country {
            expected: Some("NL".into()),
        },
        dir.path(),
    );
    sys.observe_location(verified([203, 0, 113, 7], "NL"));
    assert!(!sys.new_tor_circuit());
    assert_eq!(sys.exit_status().and_then(|r| r.down), None);

    let tor = TorExit::new(TorConfig {
        state_dir: dir.path().join("tor-state"),
        cache_dir: dir.path().join("tor-cache"),
        bridges: Vec::new(),
    });
    let mut unpinned = test_stack(Exit::Tor(tor), ExitPin::Off, dir.path());
    assert!(unpinned.new_tor_circuit());
    assert_eq!(unpinned.exit_status().and_then(|r| r.down), None);
}
