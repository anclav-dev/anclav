use super::*;

#[test]
fn control_messages_use_tagged_json() {
    assert_eq!(CONTROL_VERSION, 23);
    let json = serde_json::to_string(&ControlRequest::WaitSettled { timeout_ms: 5 }).unwrap();
    assert_eq!(json, r#"{"type":"wait_settled","timeout_ms":5}"#);
    let addon_req = ControlRequest::BrowserAddon {
        ask: anclav_domain::AddonAsk::Remove {
            id: anclav_domain::AddonId::try_from("dark-reader").unwrap(),
        },
    };
    let encoded = serde_json::to_string(&addon_req).unwrap();
    assert_eq!(
        serde_json::from_str::<ControlRequest>(&encoded).unwrap(),
        addon_req
    );
    let addon_resp = ControlResponse::BrowserAddon {
        result: Ok(anclav_domain::AddonAnswer::Done),
    };
    let encoded_resp = serde_json::to_string(&addon_resp).unwrap();
    assert_eq!(
        serde_json::from_str::<ControlResponse>(&encoded_resp).unwrap(),
        addon_resp
    );
    for req in [
        ControlRequest::PortOpen { guest_port: 5173 },
        ControlRequest::PortClose { guest_port: 5173 },
        ControlRequest::PinnedPorts {
            ports: vec![3000, 5173],
        },
        ControlRequest::NewTorCircuit,
        ControlRequest::TouchActivity {
            reason: anclav_domain::IdleReason::Terminal,
        },
        ControlRequest::Snooze { duration_ms: 900_000 },
        ControlRequest::BrowserViewer { active: true },
        ControlRequest::BrowserTabs,
        ControlRequest::RescanProject { name: "web".into() },
        ControlRequest::Idle {
            policy: IdlePolicy {
                reclaim_after_ms: Some(180_000),
                stop_after_ms: Some(1_800_000),
                keep_awake: true,
                browser_sleep_after_ms: Some(600_000),
            },
        },
    ] {
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(serde_json::from_str::<ControlRequest>(&json).unwrap(), req);
    }
    let opened = ControlResponse::PortOpened {
        guest_port: 5173,
        host_port: 5173,
    };
    let opened_json = serde_json::to_string(&opened).unwrap();
    assert_eq!(
        serde_json::from_str::<ControlResponse>(&opened_json).unwrap(),
        opened
    );
    let stage_req = ControlRequest::HarnessStage {
        ask: anclav_domain::HarnessStageAsk::Cancel { transfer: 2 },
    };
    let stage_json = serde_json::to_string(&stage_req).unwrap();
    assert_eq!(
        serde_json::from_str::<ControlRequest>(&stage_json).unwrap(),
        stage_req
    );
    let stage_resp = ControlResponse::HarnessStage {
        answer: anclav_domain::HarnessStageAnswer::Ack,
    };
    let stage_resp_json = serde_json::to_string(&stage_resp).unwrap();
    assert_eq!(
        serde_json::from_str::<ControlResponse>(&stage_resp_json).unwrap(),
        stage_resp
    );
    let ok_json = serde_json::to_string(&ControlResponse::Ok).unwrap();
    assert_eq!(ok_json, r#"{"type":"ok"}"#);
    assert_eq!(
        serde_json::from_str::<ControlResponse>(&ok_json).unwrap(),
        ControlResponse::Ok
    );
}

#[test]
fn secrets_read_the_old_form_and_never_quote_a_bad_one() {
    let old = VmSecrets::parse(br#"{"proxy_password":"pw"}"#).unwrap();
    assert_eq!(old.exit.proxy_password.as_deref(), Some("pw"));
    assert!(old.sessions.is_empty());
    let bad = br#"{"proxy_password": 1, "wg_private_key": "hunter2-not-a-key"}"#;
    let err = VmSecrets::parse(bad).unwrap_err();
    assert!(!err.contains("hunter2"));
    assert_eq!(VmSecrets::parse(b"").unwrap(), VmSecrets::default());
    assert_eq!(format!("{old:?}"), "VmSecrets(***)");
}

#[test]
fn vm_spec_midr_and_id_caps_are_optional_in_serde() {
    use anclav_domain::{Hostname, Locale, MachineId, Timezone, UserName, Uuid};
    let base = VmSpec {
        name: "remote-box".into(),
        cpus: 2,
        memory_mib: 1024,
        kernel: KernelSpec {
            path: PathBuf::from("/vmlinuz"),
            format: KernelFormat::Raw,
            initrd: None,
            cmdline: String::new(),
        },
        disks: Vec::new(),
        mac: [0x02, 0, 0, 0, 0, 1],
        midr: None,
        id_caps: None,
        boot: BootMode::Run,
        device: GuestDevice {
            revision: 1,
            hostname: Hostname::try_from("dev-1").unwrap(),
            user: UserName::try_from("dev").unwrap(),
            authorized_keys: Vec::new(),
            machine_id: MachineId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
            fs_uuid: Uuid::try_from("01234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
            part_uuid: Uuid::try_from("11234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
            timezone: Timezone::try_from("UTC").unwrap(),
            locale: Locale::try_from("en_US.UTF-8").unwrap(),
        },
        network: NetworkSpec {
            exit: PublicExit::None,
            exit_link: false,
            entry: NetworkEntrySpec::Direct,
            exit_pin: ExitPin::Off,
            addressing: GuestAddressing::QEMU_USER,
            log_keep_days: 7,
            log_file_mib: 5,
            blocked: Vec::new(),
        },
        projects: Vec::new(),
        host_markers: Vec::new(),
        environment: Vec::new(),
        endpoints: Vec::new(),
        idle: IdlePolicy::default(),
        journal: JournalSpec::default(),
        host_build: None,
        host_build_relay: None,
        pinned_ports: Vec::new(),
        accounts: BootAccounts::default(),
        records: None,
    };
    let json = serde_json::to_string(&base).unwrap();
    assert!(!json.contains("\"midr\""), "{json}");
    assert!(!json.contains("\"id_caps\""), "{json}");
    assert!(!json.contains("\"host_build_relay\""), "{json}");
    let decoded: VmSpec = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, base);

    let with_cpu = VmSpec {
        midr: Some(0x413f_d0c1),
        id_caps: Some([1, 2, 3, 4, 5, 6]),
        host_build_relay: Some(HostBuildRelaySpec {
            enabled_tools: vec!["cargo".into()],
        }),
        ..base
    };
    let encoded = serde_json::to_string(&with_cpu).unwrap();
    assert_eq!(serde_json::from_str::<VmSpec>(&encoded).unwrap(), with_cpu);
}

#[test]
fn vm_secrets_and_network_spec_round_trip_ssh_exit() {
    let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----\n";
    let secrets = VmSecrets {
        exit: ExitSecrets {
            ssh_private_key: Some(key.into()),
            ssh_passphrase: Some("ssh-pass-secret".into()),
            ..ExitSecrets::default()
        },
        ..VmSecrets::default()
    };
    let debug = format!("{secrets:?}");
    assert_eq!(debug, "VmSecrets(***)");
    assert!(!debug.contains("ssh-pass-secret"));
    let json = serde_json::to_vec(&secrets).unwrap();
    assert_eq!(VmSecrets::parse(&json).unwrap(), secrets);

    let ssh_exit = PublicExit::Ssh(Box::new(anclav_domain::PublicSshExit {
        host: "jump.example.com".into(),
        port: 2222,
        user: "ubuntu".into(),
        host_key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl".into(),
        names: anclav_domain::ProxyNames::Proxy,
        has_passphrase: true,
        jump: None,
        server: None,
    }));
    let exit_json = serde_json::to_string(&ssh_exit).unwrap();
    assert_eq!(serde_json::from_str::<PublicExit>(&exit_json).unwrap(), ssh_exit);
    let PublicExit::Ssh(mut target) = ssh_exit else {
        unreachable!()
    };
    let mut jump = target.clone();
    jump.host = "bastion.example".into();
    target.jump = Some(Box::new(anclav_domain::PublicSshJumpHost {
        host: jump.host,
        port: jump.port,
        user: jump.user,
        host_key: jump.host_key,
        has_passphrase: jump.has_passphrase,
    }));
    let routed = PublicExit::Ssh(target);
    let wire = serde_json::to_value(&routed).unwrap();
    assert!(wire["host"].is_object());
    assert_eq!(serde_json::from_value::<PublicExit>(wire).unwrap(), routed);
}

#[test]
fn the_tabs_answer_and_the_status_marks_round_trip_and_stay_out_when_unset() {
    let tabs: anclav_domain::BrowserTabs = serde_json::from_value(serde_json::json!({
        "tabs": [{ "title": "Docs", "url": "https://docs.example/", "sleeping": true }],
    }))
    .unwrap();
    let answer = ControlResponse::BrowserTabs { tabs };
    let json = serde_json::to_string(&answer).unwrap();
    assert_eq!(serde_json::from_str::<ControlResponse>(&json).unwrap(), answer);
    assert_eq!(
        serde_json::to_string(&ControlRequest::BrowserTabs).unwrap(),
        r#"{"type":"browser_tabs"}"#
    );
    let older =
        r#"{"version":16,"phase":"ready","pid":1,"phase_at_ms":0,"applied_revision":null,"error":null}"#;
    let status: VmStatus = serde_json::from_str(older).unwrap();
    assert_eq!((status.browser_tabs, status.browser_unused_ms), (0, None));
    let marked = VmStatus {
        browser_tabs: 3,
        browser_unused_ms: Some(1_200_000),
        ..status.clone()
    };
    let json = serde_json::to_string(&marked).unwrap();
    assert!(json.contains(r#""browser_tabs":3"#) && json.contains(r#""browser_unused_ms":1200000"#));
    assert!(!serde_json::to_string(&status).unwrap().contains("browser_"));
    assert_eq!(serde_json::from_str::<VmStatus>(&json).unwrap(), marked);
}

#[test]
fn a_processes_watch_names_its_views_and_a_vmm_from_before_still_reads_it() {
    #[derive(Debug, serde::Deserialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Before {
        WatchProcesses,
    }
    let watch = ControlRequest::WatchProcesses {
        details: vec![anclav_domain::ProcessDetail::Network],
    };
    let json = serde_json::to_string(&watch).unwrap();
    assert_eq!(json, r#"{"type":"watch_processes","details":["network"]}"#);
    assert_eq!(serde_json::from_str::<ControlRequest>(&json).unwrap(), watch);
    assert_eq!(
        serde_json::from_str::<ControlRequest>(r#"{"type":"watch_processes"}"#).unwrap(),
        ControlRequest::WatchProcesses { details: vec![] }
    );
    // A VMM of control version 16 knew the watch without views: it still
    // serves it (without the costlier numbers), so an older machine shows fewer
    // columns instead of failing.
    assert!(matches!(
        serde_json::from_str::<Before>(&json),
        Ok(Before::WatchProcesses)
    ));
}

#[test]
fn computer_tools_control_messages_and_status_seqs_round_trip() {
    for req in [
        ControlRequest::ComputerTools {
            enabled_tools: vec![EnabledToolSpec {
                id: "apple/xcodebuild".into(),
                name: "xcodebuild".into(),
                program_path: PathBuf::from("/usr/bin/xcodebuild"),
            }],
            read_roots: vec![PathBuf::from("/Applications/Xcode.app/Contents/Developer")],
        },
        ControlRequest::ToolGrant {
            tool_id: "apple/xcodebuild".into(),
            grant: anclav_domain::Grant::Session,
        },
        ControlRequest::ToolAsks,
        ControlRequest::AnswerToolAsk {
            ask_id: "ask-1".into(),
            answer: anclav_domain::Answer::Once,
        },
        ControlRequest::DrainToolRuns,
    ] {
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(serde_json::from_str::<ControlRequest>(&json).unwrap(), req);
    }

    let ask = anclav_domain::ToolAsk {
        id: "ask-1".into(),
        profile_id: "p1".into(),
        kind: anclav_domain::ToolAskKind::Run,
        tool_id: "apple/xcodebuild".into(),
        tool_name: "xcodebuild".into(),
        version: Some("16.0".into()),
        project: Some("web-shop".into()),
        args: Some(vec!["-list".into()]),
        changed_scripts: None,
        scripts_digest: None,
        sandboxed: Some(true),
        longest: Some(anclav_domain::Grant::Always),
        asked_at: 1_765_000_000,
        waits_for: 120,
    };
    let run = anclav_domain::ToolRun {
        id: "run-1".into(),
        tool_name: "xcodebuild".into(),
        project: "web-shop".into(),
        args: vec!["-list".into()],
        at: 1_765_000_001,
        duration_ms: Some(250),
        result: anclav_domain::ToolRunResult::Succeeded,
        allowed_by: Some(anclav_domain::AllowedBy::Once),
    };
    for resp in [
        ControlResponse::ToolAsks { asks: vec![ask] },
        ControlResponse::ToolRuns { runs: vec![run] },
    ] {
        let json = serde_json::to_string(&resp).unwrap();
        assert_eq!(serde_json::from_str::<ControlResponse>(&json).unwrap(), resp);
    }

    let older =
        r#"{"version":19,"phase":"ready","pid":1,"phase_at_ms":0,"applied_revision":null,"error":null}"#;
    let status: VmStatus = serde_json::from_str(older).unwrap();
    assert_eq!((status.tool_asks_seq, status.tool_runs_seq), (0, 0));
    assert!(!serde_json::to_string(&status).unwrap().contains("tool_"));
    let updated = VmStatus {
        tool_asks_seq: 2,
        tool_runs_seq: 5,
        ..status
    };
    let json = serde_json::to_string(&updated).unwrap();
    assert!(json.contains(r#""tool_asks_seq":2"#) && json.contains(r#""tool_runs_seq":5"#));
    assert_eq!(serde_json::from_str::<VmStatus>(&json).unwrap(), updated);
}

#[path = "protocol_pin_tests.rs"]
mod protocol_pin;
