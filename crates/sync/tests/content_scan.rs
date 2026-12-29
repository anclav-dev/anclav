//! Measure a complete first sync with the usual host and private key markers.
//! `cargo test --release -p anclav-sync --test content_scan -- --ignored --nocapture`

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

mod common;

use std::fs;
use std::time::Instant;

use anclav_sync::{Changes, Engine, PRIVATE_KEY_MARKER};
use common::Pair;

#[test]
#[ignore = "copies 64 MiB over a socket pair for timing"]
fn first_sync_with_content_checks() {
    let mut pair = Pair::new();
    pair.project.markers = vec![
        "/home/devuser".into(),
        "devuser".into(),
        PRIVATE_KEY_MARKER.into(),
    ];
    let mut data = vec![0_u8; 8 * 1024 * 1024];
    for i in 0..8 {
        blake3::Hasher::new().update(&[i]).finalize_xof().fill(&mut data);
        fs::write(pair.host.join(format!("asset-{i}")), &data).unwrap();
    }
    let mut engine = Engine::new(pair.project.clone());
    let mut conn = pair.conn();
    let start = Instant::now();
    let cycle = engine.cycle(&mut conn, 0, Changes::All, Changes::All).unwrap();
    let elapsed = start.elapsed();
    assert_eq!((cycle.changes, cycle.refused), (8, 0));
    for i in 0..8 {
        let file = format!("asset-{i}");
        assert!(fs::read(pair.host.join(&file)).unwrap() == fs::read(pair.guest().join(file)).unwrap());
    }
    eprintln!("first sync: {} us", elapsed.as_micros());
}
