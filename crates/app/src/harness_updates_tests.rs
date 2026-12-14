use std::cell::RefCell;
use std::collections::BTreeSet;

use anclav_domain::Profile;

use super::*;
use crate::harnesses::tests::World;
use crate::ports::PortResult;
use crate::stored::update;

/// The machine's shell: what runs in it, as the in-use script prints it.
#[derive(Default)]
struct FakeShell {
    running: RefCell<String>,
    broken: bool,
}

impl GuestShell for FakeShell {
    fn run_script(&self, _: &Profile, script: &str) -> PortResult<String> {
        assert_eq!(script, in_use_script());
        if self.broken {
            return Err("ssh: connection refused".into());
        }
        Ok(self.running.borrow().clone())
    }
}

/// A running machine with Claude Code and Codex behind the catalog, `OpenCode`
/// at its version and Kimi at one no order can be told of.
fn world() -> (World, ProfileId) {
    let w = World::new();
    let id = w.profile();
    behind(&w, &id);
    (w, id)
}

fn behind(w: &World, id: &ProfileId) {
    w.start(id);
    update(&w.store, id, |p| {
        p.harnesses.insert(Harness::ClaudeCode, "2.1.300".into());
        p.harnesses.insert(Harness::Codex, "0.100.0".into());
        p.harnesses
            .insert(Harness::OpenCode, Harness::OpenCode.package().version.into());
        p.harnesses.insert(Harness::Kimi, "custom".into());
        Ok(())
    })
    .unwrap();
}

fn versions(w: &World, id: &ProfileId) -> Vec<(Harness, String)> {
    let p = w.store.load(id).unwrap().unwrap();
    p.harnesses.into_iter().collect()
}

#[test]
fn only_harnesses_the_catalog_has_newer_are_updated() {
    let (w, id) = world();
    let done = w
        .harnesses()
        .update_due(&FakeShell::default(), &id, true, &BTreeSet::new())
        .unwrap();
    let updated: Vec<_> = done
        .iter()
        .filter(|u| matches!(u.outcome, UpdateOutcome::Updated(_)))
        .map(|u| u.harness)
        .collect();
    assert_eq!(updated, [Harness::ClaudeCode, Harness::Codex]);
    let claude = Harness::ClaudeCode.package().version;
    let codex = Harness::Codex.package().version;
    assert_eq!(
        *w.runtime.calls.borrow(),
        [
            format!("install claude-code@{claude}"),
            format!("install codex@{codex}")
        ]
    );
    let now = versions(&w, &id);
    assert!(now.contains(&(Harness::ClaudeCode, claude.into())), "{now:?}");
    assert!(
        now.contains(&(Harness::Kimi, "custom".into())),
        "unknown order: left"
    );
    let again = w
        .harnesses()
        .update_due(&FakeShell::default(), &id, true, &BTreeSet::new())
        .unwrap();
    assert!(again.is_empty(), "up to date: {again:?}");
}

#[test]
fn a_harness_a_session_runs_is_left_for_later() {
    let (w, id) = world();
    let shell = FakeShell::default();
    *shell.running.borrow_mut() = "claude-code\n".into();
    let done = w
        .harnesses()
        .update_due(&shell, &id, true, &BTreeSet::new())
        .unwrap();
    assert!(matches!(
        done[0],
        HarnessUpdate {
            harness: Harness::ClaudeCode,
            outcome: UpdateOutcome::InUse
        }
    ));
    assert!(
        matches!(done[1].outcome, UpdateOutcome::Updated(_)),
        "the others go on"
    );
    assert!(versions(&w, &id).contains(&(Harness::ClaudeCode, "2.1.300".into())));
}

#[test]
fn failures_are_reported_and_change_nothing() {
    let (w, id) = world();
    *w.runtime.install_fails.borrow_mut() = Some("digest mismatch".into());
    let done = w
        .harnesses()
        .update_due(&FakeShell::default(), &id, true, &BTreeSet::new())
        .unwrap();
    assert_eq!(done.len(), 2);
    for u in &done {
        assert!(
            matches!(&u.outcome, UpdateOutcome::Failed(e) if e.to_string().contains("digest mismatch")),
            "{u:?}"
        );
    }
    assert!(versions(&w, &id).contains(&(Harness::Codex, "0.100.0".into())));

    let broken = FakeShell {
        broken: true,
        ..FakeShell::default()
    };
    *w.runtime.install_fails.borrow_mut() = None;
    let done = w
        .harnesses()
        .update_due(&broken, &id, true, &BTreeSet::new())
        .unwrap();
    assert!(
        done.iter().all(|u| matches!(u.outcome, UpdateOutcome::Failed(_))),
        "not known to be unused: not replaced"
    );
}

#[test]
fn with_the_setting_off_nothing_is_asked() {
    let (w, id) = world();
    let done = w
        .harnesses()
        .update_due(&FakeShell::default(), &id, false, &BTreeSet::new())
        .unwrap();
    assert!(done.is_empty());
    assert!(w.runtime.calls.borrow().is_empty());
}

#[test]
fn nothing_is_tried_or_reported_where_nothing_leaves_the_machine() {
    let w = World::new();
    let id = w.offline_profile();
    behind(&w, &id);
    let shell = FakeShell {
        broken: true,
        ..FakeShell::default()
    };
    let done = w
        .harnesses()
        .update_due(&shell, &id, true, &BTreeSet::new())
        .unwrap();
    assert!(done.is_empty(), "the person's choice, not a failure: {done:?}");
    assert!(w.runtime.calls.borrow().is_empty());
}

#[test]
fn a_harness_whose_download_host_the_exit_refuses_is_left_quietly() {
    let (w, id) = world();
    let refused = BTreeSet::from([Harness::ClaudeCode.download_host().to_owned()]);
    let done = w
        .harnesses()
        .update_due(&FakeShell::default(), &id, true, &refused)
        .unwrap();
    let harnesses: Vec<_> = done.iter().map(|u| u.harness).collect();
    assert_eq!(
        harnesses,
        [Harness::Codex],
        "Claude Code neither tried nor failed"
    );
}
