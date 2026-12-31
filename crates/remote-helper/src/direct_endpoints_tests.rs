#![allow(clippy::unwrap_used, reason = "tests fail by panicking")]

use std::fs;

use anclav_domain::{Endpoint, EndpointKind, EndpointName, EndpointUrl};
use serde_json::Value;

use super::{LEGACY_STATE_REL, STATE_REL, sync_direct_endpoints};

fn sample_endpoint(name: &str, url: &str) -> Endpoint {
    Endpoint::new(
        EndpointName::try_from(name.to_owned()).unwrap(),
        EndpointKind::OpenAi,
        EndpointUrl::try_from(url.to_owned()).unwrap(),
        vec![],
    )
    .unwrap()
}

#[test]
fn migrates_legacy_state_file_and_removes_empty_legacy_config_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let oc_path = home.join(".config/opencode/opencode.json");
    let legacy_path = home.join(LEGACY_STATE_REL);
    fs::create_dir_all(oc_path.parent().unwrap()).unwrap();
    fs::create_dir_all(legacy_path.parent().unwrap()).unwrap();
    fs::write(
        &oc_path,
        r#"{"$schema":"https://opencode.ai/config.json","providers":{"old":{"name":"old"},"user":{"name":"user"}}}"#,
    )
    .unwrap();
    fs::write(&legacy_path, r#"{"opencode":["old"],"codex":[],"kimi":[]}"#).unwrap();

    let ep = sample_endpoint("fresh", "https://api.example/v1");
    sync_direct_endpoints(&home, &[ep]).unwrap();

    let merged: Value = serde_json::from_slice(&fs::read(&oc_path).unwrap()).unwrap();
    assert!(merged["providers"].get("old").is_none());
    assert!(merged["providers"].get("user").is_some());
    assert!(merged["providers"].get("fresh").is_some());
    assert!(home.join(STATE_REL).is_file());
    assert!(!legacy_path.exists());
    assert!(!home.join(".config/anclav").exists());
}

#[test]
fn clearing_with_legacy_state_prunes_providers_and_keeps_non_empty_legacy_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let oc_path = home.join(".config/opencode/opencode.json");
    let legacy_path = home.join(LEGACY_STATE_REL);
    fs::create_dir_all(oc_path.parent().unwrap()).unwrap();
    fs::create_dir_all(legacy_path.parent().unwrap()).unwrap();
    fs::write(
        &oc_path,
        r#"{"$schema":"https://opencode.ai/config.json","providers":{"old":{"name":"old"},"user":{"name":"user"}}}"#,
    )
    .unwrap();
    fs::write(&legacy_path, r#"{"opencode":["old"],"codex":[],"kimi":[]}"#).unwrap();
    let unrelated = home.join(".config/anclav/keep.txt");
    fs::write(&unrelated, "keep").unwrap();

    sync_direct_endpoints(&home, &[]).unwrap();

    let pruned: Value = serde_json::from_slice(&fs::read(&oc_path).unwrap()).unwrap();
    assert!(pruned["providers"].get("old").is_none());
    assert!(pruned["providers"].get("user").is_some());
    assert!(!home.join(STATE_REL).exists());
    assert!(!legacy_path.exists());
    assert!(unrelated.is_file(), "non-empty legacy dir must stay intact");
}

#[test]
fn empty_sync_removes_empty_legacy_state_file_and_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let legacy_path = home.join(LEGACY_STATE_REL);
    fs::create_dir_all(legacy_path.parent().unwrap()).unwrap();
    fs::write(&legacy_path, "{}").unwrap();

    sync_direct_endpoints(&home, &[]).unwrap();

    assert!(!legacy_path.exists());
    assert!(!home.join(".config/anclav").exists());
}
