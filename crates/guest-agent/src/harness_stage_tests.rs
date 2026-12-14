use std::fs;
use std::io::Read;
use std::time::{Duration, Instant};

use anclav_domain::{
    Digest, Harness, HarnessStageAnswer, Install, InstallStep, PlainName, install_plan, sha256_hex,
};

use super::*;

fn sample_install(payload: &[u8]) -> Install {
    let mut plan = install_plan(Harness::ClaudeCode, anclav_domain::Credential::Key, None).unwrap();
    let mut p = plan.pop().unwrap();
    p.digest = Digest::Sha256(sha256_hex(payload));
    p
}

fn transfer_id(answer: &HarnessStageAnswer) -> u64 {
    let id = match answer {
        HarnessStageAnswer::Transfer { transfer } => Some(*transfer),
        _ => None,
    };
    id.expect("expected transfer id")
}

#[test]
fn staged_upload_returns_verified_open_fd_and_unlinks_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let stage_dir = dir.path().join(".stage");
    let stages = HarnessStages::in_dir(stage_dir.clone());
    let payload = b"verified-binary-bytes-0123456789";
    let install = sample_install(payload);
    let t0 = Instant::now();

    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                t0,
            )
            .unwrap(),
    );

    let (ans, progress) = stages.chunk(transfer, &payload[..10], t0).unwrap();
    assert_eq!(ans, HarnessStageAnswer::Ack);
    assert!(matches!(
        progress,
        Some((_, InstallStep::FromCache { done: 10, total })) if total == payload.len() as u64
    ));

    let (ans, progress) = stages
        .chunk(transfer, &payload[10..], t0 + Duration::from_millis(300))
        .unwrap();
    assert_eq!(ans, HarnessStageAnswer::Ack);
    assert!(matches!(
        progress,
        Some((_, InstallStep::FromCache { done, total }))
            if done == payload.len() as u64 && total == payload.len() as u64
    ));

    let mut verified = stages.finish_verified(transfer, &install).unwrap();
    let mut got = Vec::new();
    verified.file.read_to_end(&mut got).unwrap();
    assert_eq!(got, payload);
    drop(verified);
    assert!(
        fs::read_dir(&stage_dir).unwrap().next().is_none(),
        "staging file auto-unlinked on drop"
    );
}

#[test]
fn tampered_or_incomplete_stage_is_refused_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let stage_dir = dir.path().join(".stage");
    let stages = HarnessStages::in_dir(stage_dir.clone());
    let payload = b"good-payload";
    let install = sample_install(payload);
    let now = Instant::now();

    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    stages.chunk(transfer, b"bad!-payload", now).unwrap();
    assert!(stages.finish_verified(transfer, &install).is_err());
    assert!(
        fs::read_dir(&stage_dir).unwrap().next().is_none(),
        "corrupt staging file deleted"
    );

    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    stages.chunk(transfer, b"short", now).unwrap();
    assert!(stages.finish_verified(transfer, &install).is_err());
    assert!(
        fs::read_dir(&stage_dir).unwrap().next().is_none(),
        "incomplete staging file deleted"
    );
}

#[test]
fn chunk_error_plan_mismatch_cancel_and_drop_cleanup_staging_files() {
    let dir = tempfile::tempdir().unwrap();
    let stage_dir = dir.path().join(".stage");
    let stages = HarnessStages::in_dir(stage_dir.clone());
    let payload = b"exact-bytes";
    let mut install = sample_install(payload);
    let now = Instant::now();

    assert!(
        stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                0,
                now,
            )
            .is_err()
    );

    // Chunk overrun immediately unlinks staging file.
    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    stages.chunk(transfer, payload, now).unwrap();
    assert!(stages.chunk(transfer, b"x", now).is_err());
    assert!(
        fs::read_dir(&stage_dir).unwrap().next().is_none(),
        "overrun transfer cleaned up immediately"
    );

    // Plan version mismatch fails closed.
    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    stages.chunk(transfer, payload, now).unwrap();
    install.version = PlainName::try_from("9.9.9".to_owned()).unwrap();
    assert!(stages.finish_verified(transfer, &install).is_err());
    assert!(fs::read_dir(&stage_dir).unwrap().next().is_none());

    // Cancel and Drop both clean up active transfers.
    let install = sample_install(payload);
    let transfer = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    assert_eq!(stages.cancel(transfer), HarnessStageAnswer::Ack);
    assert!(fs::read_dir(&stage_dir).unwrap().next().is_none());

    let _abandoned = transfer_id(
        &stages
            .begin(
                install.id.clone(),
                install.version.clone(),
                install.digest.clone(),
                payload.len() as u64,
                now,
            )
            .unwrap(),
    );
    drop(stages);
    assert!(
        fs::read_dir(&stage_dir).unwrap().next().is_none(),
        "dropping HarnessStages cleans up abandoned staging files"
    );
}
