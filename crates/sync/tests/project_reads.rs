//! Project completeness before command execution.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test fails by panicking")]

use std::fs;

use anclav_sync::Engine;
mod common;
use common::{Pair, write};

#[test]
fn python_discovery_can_miss_an_unreadable_test_even_with_a_passing_test_present() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let p = Pair::new();
    write(&p.host.join("test_ok.py"), "assert True");
    let hidden = p.host.join("test_fail.py");
    write(&hidden, "assert False");
    symlink("/outside", p.host.join("outside")).unwrap();
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o0)).unwrap();
    if fs::File::open(&hidden).is_ok() {
        return;
    }
    let mut engine = Engine::new(p.project.clone());
    Pair::settle(&mut engine, &mut p.conn());
    assert!(p.guest().join("test_ok.py").exists());
    assert!(!p.guest().join("test_fail.py").exists());
    assert_eq!(engine.status().skipped, 2);
    assert_eq!(engine.status().read_errors(), 1);
    fs::set_permissions(&hidden, fs::Permissions::from_mode(0o600)).unwrap();
    Pair::settle(&mut engine, &mut p.conn());
    assert!(p.guest().join("test_fail.py").exists());
    assert_eq!(engine.status().read_errors(), 0);
    assert_eq!(engine.status().external_links, 1);
}
