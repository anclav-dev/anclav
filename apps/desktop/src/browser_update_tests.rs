use std::sync::Arc;
use std::sync::atomic::Ordering;

use anclav_app::{AppError, BrowserUpdateError, BrowserUpdateReport, CamoufoxRelease};

use super::*;
use crate::error::{Code, CommandError};

#[test]
fn serializes_browser_update_view_with_expected_camel_case_fields() {
    let view: BrowserUpdateView = BrowserUpdateReport {
        current_tag: "v159.0-beta.43".into(),
        latest: CamoufoxRelease {
            tag_name: "v159.0-beta.44".into(),
            name: Some("Camoufox v159.0-beta.44".into()),
            published_at: Some("2026-12-10T12:00:00Z".into()),
            html_url: Some("https://github.com/daijro/camoufox/releases/tag/v159.0-beta.44".into()),
            release_notes: "Notes".into(),
            prerelease: true,
            has_arm64_asset: true,
            asset_name: Some("camoufox-159.0-beta.44-lin.arm64.zip".into()),
            asset_url: Some(
                "https://github.com/daijro/camoufox/releases/download/v159.0-beta.44/camoufox-159.0-beta.44-lin.arm64.zip"
                    .into(),
            ),
            asset_bytes: Some(312_000_000),
            asset_sha256: Some("a".repeat(64)),
        },
        update_available: true,
        browser_installed_in_image: true,
        override_installed: false,
        override_tag: None,
    }
    .into();
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["currentTag"], "v159.0-beta.43");
    assert_eq!(json["latestTag"], "v159.0-beta.44");
    assert_eq!(json["updateAvailable"], true);
    assert_eq!(json["publishedAt"], "2026-12-10T12:00:00Z");
    assert_eq!(json["releaseNotes"], "Notes");
    assert_eq!(json["hasArm64Asset"], true);
    assert_eq!(json["assetBytes"], 312_000_000);
    assert_eq!(json["browserInstalledInImage"], true);
    assert_eq!(json["overrideInstalled"], false);
    assert!(json["overrideTag"].is_null());
}

#[test]
fn maps_all_browser_update_errors_to_typed_command_error_codes() {
    let cases = [
        (BrowserUpdateError::RateLimited, "rateLimited"),
        (BrowserUpdateError::Blocked, "blockedByNetwork"),
        (BrowserUpdateError::UntrustedCertificate, "untrustedCertificate"),
        (BrowserUpdateError::AutomaticProxy, "automaticProxy"),
        (BrowserUpdateError::NotFound, "notFound"),
        (BrowserUpdateError::TimedOut, "timedOut"),
        (BrowserUpdateError::Unreachable, "unreachable"),
        (BrowserUpdateError::Malformed, "malformed"),
        (BrowserUpdateError::NoArm64Asset, "noArm64Asset"),
        (BrowserUpdateError::TooLarge, "tooLarge"),
        (BrowserUpdateError::ChecksumMismatch, "checksumMismatch"),
        (BrowserUpdateError::InvalidArchive, "invalidArchive"),
        (BrowserUpdateError::Cancelled, "cancelled"),
    ];
    for (err, expected_why) in cases {
        let cmd = CommandError::from(AppError::BrowserUpdate(err));
        assert_eq!(cmd.code, Code::BrowserUpdate);
        assert_eq!(cmd.params.get("why").map(String::as_str), Some(expected_why));
    }
}

#[test]
fn deduplicates_concurrent_downloads_emits_initial_running_and_clears_on_terminal_event() {
    let updates = Arc::new(BrowserUpdates::default());
    assert_eq!(updates.running(), None);

    let mut initial_emitted = None;
    let (cancel, initial_tag) = updates
        .start_with(Some("v159.0-beta.44"), |ev| initial_emitted = Some(ev.clone()))
        .expect("first download acquires slot");
    assert_eq!(initial_tag, "v159.0-beta.44");
    let expected_initial = BrowserUpdateProgress::Running {
        tag: "v159.0-beta.44".into(),
        done: 0,
        total: 0,
    };
    assert_eq!(
        initial_emitted,
        Some(expected_initial.clone()),
        "initial Running progress is emitted immediately before spawning worker"
    );
    assert_eq!(
        updates.running(),
        Some(expected_initial),
        "running() is immediately populated with zero dead-click gap"
    );
    assert!(
        updates.start_with(Some("v159.0-beta.44"), |_| {}).is_none(),
        "second download is deduplicated while active"
    );

    let running = BrowserUpdateProgress::Running {
        tag: "v159.0-beta.44".into(),
        done: 50_000_000,
        total: 300_000_000,
    };
    updates.tell_with(running.clone(), |_| {});
    assert_eq!(updates.running(), Some(running));

    updates.cancel();
    assert!(cancel.load(Ordering::Relaxed));

    let done = BrowserUpdateProgress::Done {
        tag: "v159.0-beta.44".into(),
        done: 300_000_000,
        total: 300_000_000,
    };
    let mut emitted = None;
    updates.tell_with(done.clone(), |ev| emitted = Some(ev.clone()));
    assert_eq!(emitted, Some(done));
    assert_eq!(updates.running(), None);

    // Invalid expected_tag falls back to empty string rather than leaking untrusted text.
    let (_, sanitized) = updates
        .start_with(Some("../evil"), |_| {})
        .expect("slot is free again after completion");
    assert_eq!(sanitized, "");
    assert_eq!(
        updates.running(),
        Some(BrowserUpdateProgress::Running {
            tag: String::new(),
            done: 0,
            total: 0,
        })
    );
}

#[test]
fn check_release_cancellable_aborts_promptly_while_check_is_in_flight() {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_trigger = Arc::clone(&cancel);
    let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();

    let trigger = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        cancel_trigger.store(true, Ordering::Relaxed);
    });

    let started = Instant::now();
    let res = run::check_release_cancellable(&cancel, move || {
        // Simulates a slow GitHub API request blocked waiting on the network.
        let _ = gate_rx.recv_timeout(Duration::from_secs(5));
        Err(BrowserUpdateError::TimedOut)
    });
    let elapsed = started.elapsed();
    let _ = gate_tx.send(());
    trigger.join().unwrap();

    assert_eq!(res, Err(BrowserUpdateError::Cancelled));
    assert!(
        elapsed < Duration::from_secs(1),
        "cancel during check phase returned in {elapsed:?}"
    );
}
