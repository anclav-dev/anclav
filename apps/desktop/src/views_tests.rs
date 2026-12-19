use anclav_app::{BrowserStatus, Finding, HostValue};
use anclav_domain::{Device, Exit, Failure, Fault, Presets, PublicExit};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::device_views::{cpu_key, parse_cpu_key};

pub(crate) fn profile(id: &str) -> Profile {
    Profile {
        id: ProfileId::try_from(id).unwrap(),
        name: "Client A".into(),
        device: Device::generate(&mut StdRng::seed_from_u64(1), ""),
        resources: anclav_domain::Resources::default(),
        device_revision: 2,
        exit: PublicExit::None,
        entry: anclav_domain::EntryOverride::Inherit,
        exit_pin: ExitPin::Off,
        projects: vec![],
        presets: Presets::default(),
        browser: None,
        components: Components::default(),
        vault_id: None,
        harnesses: std::collections::BTreeMap::new(),
        providers: std::collections::BTreeSet::new(),
        signs_in: std::collections::BTreeSet::new(),
        accounts: std::collections::BTreeMap::new(),
        forget_other_accounts: false,
        endpoints: Vec::new(),
        claude_code_endpoint: None,
        endpoint_keys: std::collections::BTreeSet::new(),
        variables: std::collections::BTreeSet::new(),
        location: anclav_domain::Location::Local,
        runtime_mode: ServerMode::MicroVm,
        encrypted: false,
        journal: anclav_domain::JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: HostBuildMode::Off,
        persona_enabled: false,
        agents_enabled: true,
        vault_enabled: false,
        pinned_ports: vec![],
        ephemeral: false,
        ephemeral_expires_at: None,
        notes: None,
        tags: vec![],
        keep_awake: false,
    }
}

fn running(phase: MachinePhase, revision: u32, exit: PublicExit) -> RuntimeStatus {
    RuntimeStatus::Running {
        phase,
        applied_revision: Some(revision),
        error: None,
        exit: Some(exit),
        identity: None,
        network: None,
        projects: vec![],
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
fn the_state_follows_the_machine_unless_the_app_is_starting_or_stopping_it() {
    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    assert_eq!(state(&stopped, None), ProfileState::Stopped);
    assert_eq!(state(&stopped, Some(Doing::Starting)), ProfileState::Starting);
    let unused = RuntimeStatus::Stopped {
        last: Some(MachinePhase::Stopping),
        applied_revision: Some(1),
        error: None,
        idle: true,
    };
    let p = profile("work");
    let row = serde_json::to_value(summary(&p, &unused, None)).unwrap();
    assert_eq!(
        (
            row["state"].as_str(),
            row["stoppedIdle"].as_bool(),
            row["stopReason"].as_str()
        ),
        (Some("stopped"), Some(true), Some("idle"))
    );
    assert!(row.get("stopBatteryPercent").is_none());
    let asked = serde_json::to_value(summary(&p, &stopped, None)).unwrap();
    assert!(
        asked.get("stoppedIdle").is_none() && asked.get("stopReason").is_none(),
        "a stop the person asked for says nothing more"
    );
    let ready = running(MachinePhase::Ready, 2, PublicExit::None);
    assert_eq!(state(&ready, None), ProfileState::Running);
    assert_eq!(state(&ready, Some(Doing::Stopping)), ProfileState::Stopping);
    assert_eq!(
        state(&running(MachinePhase::Booting, 2, PublicExit::None), None),
        ProfileState::Starting
    );
    let crashed = RuntimeStatus::Stopped {
        last: Some(MachinePhase::Booting),
        applied_revision: None,
        error: Some(Failure::new(Fault::BootStopped, "no kernel")),
        idle: false,
    };
    assert_eq!(state(&crashed, None), ProfileState::Failed);
    let shown = failure(&crashed).unwrap();
    assert_eq!(shown.code, Code::BootStopped);
    assert_eq!(
        shown.params["detail"], "no kernel",
        "the log's words, to copy only"
    );
}

#[test]
fn rows_serialize_with_the_names_the_page_reads() {
    let p = profile("client-a");
    let mut status = running(MachinePhase::Ready, 1, PublicExit::None);
    let json = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(json["id"], "client-a");
    assert!(json.get("browserWaiting").is_none());
    if let RuntimeStatus::Running { browser, .. } = &mut status {
        let url = anclav_domain::BrowserUrl::try_from("https://claude.ai/x".to_owned()).unwrap();
        *browser = Some(BrowserStatus::Wanted { url, opened: 1 });
    }
    let waiting = serde_json::to_value(summary(&p, &status, None)).unwrap();
    // The page hears which page waits, for the person to confirm (ADR 0010).
    assert_eq!(waiting["browserWaiting"], true);
    assert_eq!(waiting["browserPage"], "https://claude.ai/x");
    assert_eq!(waiting["browserOpened"], 1);
    if let RuntimeStatus::Running { browser, .. } = &mut status {
        *browser = Some(BrowserStatus::Running {
            opened: 2,
            run: 1,
            limited: false,
            dialog: false,
            tabs: 4,
        });
    }
    let shown = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert!(shown.get("browserWaiting").is_none() && shown.get("browserPage").is_none());
    // Open, with its tabs' revision for the page to ask the list by.
    assert_eq!(shown["browserOpen"], true);
    assert_eq!(shown["browserTabs"], 4);
    assert!(shown["browserClosedIdle"].is_null(), "always told, null too");
    assert_eq!(waiting["browserOpen"], false);
    if let RuntimeStatus::Running { browser, .. } = &mut status {
        *browser = Some(BrowserStatus::Stopped {
            closed_unused: Some(std::time::Duration::from_secs(20 * 60 + 1)),
        });
    }
    let idle = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(
        idle["browserClosedIdle"], 20,
        "closed for going unused, rounded to the nearest minute"
    );
    assert_eq!(idle["browserOpen"], false);
    assert_eq!(idle["browserTabs"], 0);
    assert_eq!(idle["browserFailed"], false);
    if let RuntimeStatus::Running { browser, .. } = &mut status {
        *browser = Some(BrowserStatus::Failed {
            error: "it crashed".into(),
            why: anclav_domain::BrowserFault::Failed,
        });
    }
    let failed = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(failed["browserFailed"], true);
    assert!(failed["browserClosedIdle"].is_null());
    assert!(json.get("exitDown").is_none());
    assert!(
        json.get("imageOlder").is_none(),
        "quiet while the machine is on the current image"
    );
    let mut older = summary(&p, &status, None);
    older.image_older = true;
    assert_eq!(serde_json::to_value(older).unwrap()["imageOlder"], true);
    if let RuntimeStatus::Running { network, .. } = &mut status {
        *network = Some(anclav_app::ExitState {
            text: "exit down: cannot reach the proxy: refused".into(),
            down: Some("proxyUnreachable".into()),
            hop: Some("exit".into()),
            pin_mismatch: None,
        });
    }
    // The page gets the code, never the system's words.
    let down = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(down["exitDown"], "proxyUnreachable");
    assert!(down.get("pinMismatch").is_none());
    if let RuntimeStatus::Running { network, .. } = &mut status {
        *network = Some(anclav_app::ExitState {
            text: "exit paused: expected NL, observed RU".into(),
            down: Some("exitPinMismatch".into()),
            hop: Some("exit".into()),
            pin_mismatch: Some(PinMismatch {
                mode: anclav_domain::PinMode::Country,
                expected: "NL".into(),
                observed: "RU".into(),
            }),
        });
    }
    let paused = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(paused["exitDown"], "exitPinMismatch");
    assert_eq!(
        paused["pinMismatch"],
        serde_json::json!({"mode": "country", "expected": "NL", "observed": "RU"})
    );
    assert_eq!(json["state"], "running");
    assert_eq!(json["exit"], "none");
    assert_eq!(json["hardware"]["cpu"], "Neoverse-N1");
    assert!(json["hardware"]["memoryMib"].is_u64(), "{json}");
    let d = serde_json::to_value(device(&p.device)).unwrap();
    assert_eq!(d["cpu"], "neoverse-n1");
    for key in ["machineId", "diskSerial"] {
        assert!(d.get(key).is_some(), "{key} in {d}");
    }
    let r = serde_json::to_value(ResourcesView::from(p.resources)).unwrap();
    for key in ["cores", "memoryMib", "diskMib"] {
        assert!(r.get(key).is_some(), "{key} in {r}");
    }
}

#[test]
fn an_exit_view_never_carries_the_password() {
    let e: Exit = "socks5://alice:s3cret@proxy.example:1080".parse().unwrap();
    let v = exit(&e.public());
    assert_eq!(v.endpoint.as_deref(), Some("proxy.example:1080"));
    assert_eq!((v.user.as_deref(), v.has_password), (Some("alice"), true));
    let json = serde_json::to_string(&v).unwrap();
    assert!(!json.contains("s3cret"), "{json}");
    assert!(json.contains("\"hasPassword\":true"), "{json}");
    let ipv6: Exit = "http://[::1]:3128".parse().unwrap();
    assert_eq!(exit(&ipv6.public()).endpoint.as_deref(), Some("[::1]:3128"));
}

#[test]
fn cpu_keys_round_trip_and_unknown_ones_are_refused() {
    for m in cpu_models() {
        assert_eq!(cpu_key(parse_cpu_key(&m.key).unwrap()), m.key);
    }
    assert_eq!(parse_cpu_key("pentium").unwrap_err().code, Code::UnknownCpu);
}

#[test]
fn findings_reach_the_page_as_data_it_words() {
    let host = Finding::HostValue {
        what: HostValue::User,
        value: "alice".into(),
    };
    assert_eq!(
        serde_json::to_value(finding(&host)).unwrap(),
        serde_json::json!({"kind": "hostValue", "what": "user", "value": "alice"})
    );
    let midr = Finding::Midr {
        seen: None,
        profile: 0x413f_d0c1,
    };
    assert_eq!(
        serde_json::to_value(finding(&midr)).unwrap(),
        serde_json::json!({"kind": "midr", "seen": null, "profile": "0x413fd0c1"})
    );
    assert_eq!(
        serde_json::to_value(finding(&Finding::Ipv6)).unwrap(),
        serde_json::json!({"kind": "ipv6"})
    );
}

#[test]
fn server_reach_is_shown_only_for_remote_running_machines() {
    let p = profile("client-a");
    let mut s = running(MachinePhase::Ready, 2, PublicExit::None);
    let local = serde_json::to_value(summary(&p, &s, None)).unwrap();
    assert!(local.get("reach").is_none());
    assert!(local.get("unreachableSince").is_none());
    if let RuntimeStatus::Running { reach, .. } = &mut s {
        *reach = MachineReach::Connected;
    }
    let connected = serde_json::to_value(summary(&p, &s, None)).unwrap();
    assert_eq!(connected["reach"], "connected");
    assert!(connected.get("unreachableSince").is_none());
    if let RuntimeStatus::Running { reach, .. } = &mut s {
        *reach = MachineReach::Unreachable { since: 1_700_000_000 };
    }
    let away = serde_json::to_value(summary(&p, &s, None)).unwrap();
    assert_eq!(away["reach"], "unreachable");
    assert_eq!(away["unreachableSince"], 1_700_000_000);
}

#[test]
fn browser_cap_serializes_as_camel_case() {
    assert_eq!(serde_json::to_value(BrowserCap::Ready).unwrap(), "ready");
    assert_eq!(
        serde_json::to_value(BrowserCap::NeedsRestart).unwrap(),
        "needsRestart"
    );
    assert_eq!(
        serde_json::to_value(BrowserCap::NotInstalled).unwrap(),
        "notInstalled"
    );
    assert_eq!(serde_json::to_value(BrowserCap::NoLayer).unwrap(), "noLayer");
    assert_eq!(serde_json::to_value(BrowserCap::OnServer).unwrap(), "onServer");
}

#[test]
fn profile_detail_serializes_encrypted_flag() {
    let mut p = profile("remote-enc");
    p.encrypted = true;
    let status = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    let make_detail = |profile: &Profile, location: &'static str, server_name: Option<String>| {
        let mut sum = summary(profile, &status, None);
        sum.location = location;
        sum.server_name = server_name;
        ProfileDetail {
            summary: sum,
            server_info: ServerProfileInfo::default(),
            device: device(&profile.device),
            resources: profile.resources.into(),
            sizes: SizesView {
                max_cores: 8,
                min_memory_mib: 512,
                max_memory_mib: 16384,
                comfortable_memory_mib: 8192,
                min_disk_mib: 8192,
                comfortable_disk_mib: 65536,
                max_disk_mib: 131_072,
                recommended: ResourcesView {
                    cores: 4,
                    memory_mib: 4096,
                    disk_mib: 32768,
                },
            },
            exit_view: exit(&profile.exit),
            exit_pin: profile.exit_pin.clone(),
            ssh_alias: "anclav-remote-enc".into(),
            ssh_config_enabled: false,
            host_build_enabled: false,
            host_build_mode: HostBuildMode::Off,
            stale: false,
            exit_changed: false,
            outdated: false,
            error: None,
            check: None,
            privacy: crate::privacy::view(&profile.presets),
            names_host: Vec::new(),
            ports: Vec::new(),
            notes: profile.notes.clone(),
            cleanup_warnings: Vec::new(),
        }
    };
    let enc_json = serde_json::to_value(make_detail(&p, "server", Some("hetzner-1".into()))).unwrap();
    assert_eq!(enc_json["location"], "server");
    assert_eq!(enc_json["serverName"], "hetzner-1");
    assert_eq!(enc_json["encrypted"], true);
    // The page's work-area store knows only summaries: the flag is there too.
    let summary_json = serde_json::to_value(summary(&p, &status, None)).unwrap();
    assert_eq!(summary_json["encrypted"], true);
    assert!(enc_json.get("icon").is_none());
    assert!(enc_json.get("color").is_none());
    p.icon = Some(ProfileIcon::Rocket);
    p.color = Some(ProfileColor::Copper);
    let styled_json = serde_json::to_value(make_detail(&p, "local", None)).unwrap();
    assert_eq!(styled_json["icon"], "rocket");
    assert_eq!(styled_json["color"], "copper");
    assert_eq!(styled_json["diskMib"], p.resources.disk_mib);

    p.encrypted = false;
    let plain_json = serde_json::to_value(make_detail(&p, "local", None)).unwrap();
    assert_eq!(plain_json["location"], "local");
    assert!(plain_json.get("serverName").is_none());
    assert_eq!(plain_json["encrypted"], false);
}

#[path = "views_summary_tests.rs"]
mod summary;
