//! No sentence of the core reaches a page as words to show: what a machine or a
//! sync says of its failures travels as a code, and its English only as the
//! `detail` behind «Copy details».

use anclav_app::{AppError, MachinePhase, MachineReach, ProjectSync, RuntimeStatus};
use anclav_domain::{Failure, Fault, Project, ProjectName, SyncReport};
use serde_json::Value;

use crate::error::CommandError;
use crate::{project_views, views};

/// Stands for any English the core writes.
const CORE_WORDS: &str = "core-words: the machine said this";

/// Where in `value` the core's words show, other than as a code's `detail`.
fn shown(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::String(s) if s.contains(CORE_WORDS) && !at.ends_with(".params.detail") => {
            out.push(at.to_owned());
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                shown(v, &format!("{at}[{i}]"), out);
            }
        }
        Value::Object(fields) => {
            for (k, v) in fields {
                shown(v, &format!("{at}.{k}"), out);
            }
        }
        _ => {}
    }
}

/// The core's words are nowhere in `value` but as a `detail`; `kept`: there.
fn assert_words_hidden(what: &str, value: &impl serde::Serialize, kept: bool) {
    let json = serde_json::to_value(value).unwrap();
    let mut found = Vec::new();
    shown(&json, what, &mut found);
    assert!(found.is_empty(), "the core's words shown at {found:?}");
    assert_eq!(json.to_string().contains(CORE_WORDS), kept, "{what}: {json}");
}

fn failed(fault: Fault) -> Failure {
    Failure::new(fault, CORE_WORDS)
}

fn status(phase: MachinePhase, error: Option<Failure>, report: SyncReport) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase,
        applied_revision: Some(1),
        error,
        exit: None,
        identity: None,
        network: None,
        projects: vec![ProjectSync {
            name: "app".into(),
            state: format!("error: {CORE_WORDS}"),
            report: Some(report),
        }],
        browser: None,
        install: None,
        outdated: false,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    }
}

#[test]
fn a_machines_and_a_syncs_failures_reach_the_page_as_codes_only() {
    let mut profile = views::tests::profile("work");
    profile.projects.push(
        Project::new(
            ProjectName::try_from("app".to_owned()).unwrap(),
            "/Users/me/code/app".into(),
            vec![],
            "b1".into(),
        )
        .unwrap(),
    );
    let stopped_sync = SyncReport {
        error: Some(CORE_WORDS.into()),
        fault: Some(Fault::SyncBroke),
        ..SyncReport::default()
    };
    let older_sync = SyncReport {
        error: Some(CORE_WORDS.into()),
        ..SyncReport::default()
    };
    let cases = [
        status(
            MachinePhase::Failed,
            Some(failed(Fault::NetworkStopped)),
            SyncReport::default(),
        ),
        status(
            MachinePhase::Failed,
            Some(failed(Fault::Unknown)),
            SyncReport::default(),
        ),
        status(MachinePhase::Ready, None, stopped_sync),
        status(MachinePhase::Ready, None, older_sync),
        RuntimeStatus::Stopped {
            last: Some(MachinePhase::Booting),
            applied_revision: None,
            error: Some(failed(Fault::BootStopped)),
            idle: false,
        },
    ];
    for s in &cases {
        assert_words_hidden("summary", &views::summary(&profile, s, None), false);
        assert_words_hidden("projects", &project_views::projects(&profile, s), true);
        if let Some(error) = views::failure(s) {
            assert_words_hidden("failure", &error, true);
        }
    }
    let start = AppError::Machine {
        id: profile.id.clone(),
        goal: "become ready",
        reason: CORE_WORDS.into(),
        fault: Some(Fault::AgentFailed),
    };
    assert_words_hidden("start", &CommandError::from(start), true);
}
