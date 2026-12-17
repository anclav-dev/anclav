#![allow(clippy::panic, reason = "a test fails by panicking")]

use anclav_domain::BrowserChange;
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::browser::BrowserRequest;
use crate::browser::tests::made;
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};

#[test]
fn the_browser_asks_for_an_agents_limits_only_while_the_person_allows_its_control() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let agent_control = |runtime: &FakeRuntime| match runtime.last_browser(&p.id) {
        Some(BrowserRequest::Open { agent_control, .. }) => agent_control,
        other => panic!("no open: {other:?}"),
    };
    svc.open(&p.id, None, &mut StdRng::seed_from_u64(1)).unwrap();
    assert!(!agent_control(&runtime), "off unless the person turns it on");
    svc.change(
        &p.id,
        BrowserChange::AgentControl(true),
        &mut StdRng::seed_from_u64(2),
    )
    .unwrap();
    svc.open(&p.id, None, &mut StdRng::seed_from_u64(3)).unwrap();
    assert!(
        agent_control(&runtime),
        "the browser starts with the agent's limits"
    );
}
