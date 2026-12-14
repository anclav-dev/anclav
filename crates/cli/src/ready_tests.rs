use std::collections::BTreeMap;

use anclav_app::{
    Finding, HostValue, IsolationCheck, NetworkCheck, PrivacyReport, ProfileReadyReport, ReadyStatus,
};
use anclav_domain::{Harness, HostOutcome, HostReach, NeededBy, NeededHost, ProfileId, Reached};

use super::*;

fn clean() -> IsolationCheck {
    IsolationCheck::Checked(PrivacyReport {
        facts: BTreeMap::from([("ipv4".into(), "10.0.2.15/24".into())]),
        findings: Vec::new(),
        markers_checked: 20,
    })
}

#[test]
fn formats_ready_offline_non_agent_stopped_warn_and_leak_summaries() {
    let ready = ProfileReadyReport {
        status: ReadyStatus::Ready,
        isolation: clean(),
        network: NetworkCheck::Endpoints(vec![HostReach {
            needed: NeededHost {
                host: "api.anthropic.com".into(),
                port: 443,
                by: vec![NeededBy::Harness(Harness::ClaudeCode)],
            },
            reached: Reached {
                outcome: HostOutcome::Open,
                why: None,
                detail: None,
            },
        }]),
        elapsed_ms: 145,
    };
    assert_eq!(
        format_lines(&ready),
        vec!["ready · 0 leaks · 1/1 endpoints (145 ms)"]
    );

    let offline = ProfileReadyReport {
        status: ReadyStatus::Ready,
        isolation: clean(),
        network: NetworkCheck::Offline,
        elapsed_ms: 90,
    };
    assert_eq!(format_lines(&offline), vec!["ready · 0 leaks · offline (90 ms)"]);

    let verified = ProfileReadyReport {
        status: ReadyStatus::Ready,
        isolation: clean(),
        network: NetworkCheck::ExitVerified,
        elapsed_ms: 85,
    };
    assert_eq!(
        format_lines(&verified),
        vec!["ready · 0 leaks · exit verified (85 ms)"]
    );

    let stopped = ProfileReadyReport {
        status: ReadyStatus::Stopped,
        isolation: IsolationCheck::Stopped,
        network: NetworkCheck::Skipped,
        elapsed_ms: 1,
    };
    assert_eq!(
        format_lines(&stopped),
        vec!["stopped · machine is not running (1 ms)"]
    );

    let warn = ProfileReadyReport {
        status: ReadyStatus::Warn,
        isolation: clean(),
        network: NetworkCheck::Endpoints(vec![HostReach {
            needed: NeededHost {
                host: "api.openai.com".into(),
                port: 443,
                by: vec![NeededBy::Harness(Harness::Codex)],
            },
            reached: Reached {
                outcome: HostOutcome::Refused,
                why: None,
                detail: Some("denied for https://u:s3cret-pw@proxy.example\x1b[31m".into()),
            },
        }]),
        elapsed_ms: 210,
    };
    let warn_lines = format_lines(&warn);
    assert_eq!(warn_lines.len(), 2);
    assert_eq!(warn_lines[0], "warn · 0 leaks · 0/1 endpoints (210 ms)");
    assert!(warn_lines[1].contains("api.openai.com:443 refused"));
    assert!(!warn_lines[1].contains("s3cret-pw"));
    assert!(!warn_lines[1].chars().any(char::is_control));

    let leak = ProfileReadyReport {
        status: ReadyStatus::Fail,
        isolation: IsolationCheck::Checked(PrivacyReport {
            facts: BTreeMap::new(),
            findings: vec![Finding::HostValue {
                what: HostValue::User,
                value: "alice".into(),
            }],
            markers_checked: 10,
        }),
        network: NetworkCheck::Offline,
        elapsed_ms: 110,
    };
    let leak_lines = format_lines(&leak);
    assert_eq!(leak_lines.len(), 2);
    assert_eq!(leak_lines[0], "fail · 1 leak · offline (110 ms)");
    assert!(leak_lines[1].contains("leak: host user (alice)"));

    let pid = ProfileId::try_from("work").unwrap();
    let json = serde_json::to_string(&to_json(&pid, &warn)).unwrap();
    assert!(!json.contains("10.0.2.15"));
    assert!(!json.contains("s3cret-pw"));
}
