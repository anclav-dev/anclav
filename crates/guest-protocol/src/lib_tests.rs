use super::*;
use std::io::BufReader;

fn device() -> GuestDevice {
    GuestDevice {
        revision: 2,
        hostname: Hostname::try_from("dev-1").unwrap(),
        user: UserName::try_from("dev").unwrap(),
        authorized_keys: vec!["ssh-ed25519 AAAA test".into()],
        machine_id: MachineId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
        fs_uuid: Uuid::try_from("01234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
        part_uuid: Uuid::try_from("11234567-89ab-4def-8123-456789abcdef".to_owned()).unwrap(),
        timezone: Timezone::try_from("UTC").unwrap(),
        locale: Locale::try_from("en_US.UTF-8").unwrap(),
    }
}

#[test]
fn messages_round_trip_as_lines() {
    let mut buf = Vec::new();
    let host = HostMessage::Configure {
        mode: BootMode::Provision,
        device: device(),
        network: GuestAddressing::QEMU_USER,
        environment: vec![EnvVar::new("DO_NOT_TRACK", "1").unwrap()],
        secrets: vec![],
        endpoints: vec![],
        authority: None,
        computer_tools: vec![],
        codex_no_telemetry: false,
        accounts: BootAccounts::default(),
        browser_tabs: false,
    };
    send(&mut buf, &host).unwrap();
    send(&mut buf, &GuestMessage::Ready).unwrap();
    let mut r = BufReader::new(buf.as_slice());
    assert_eq!(recv::<HostMessage>(&mut r).unwrap(), host);
    assert_eq!(recv::<GuestMessage>(&mut r).unwrap(), GuestMessage::Ready);
    assert!(matches!(recv::<GuestMessage>(&mut r), Err(WireError::Closed)));
}

#[test]
fn invalid_values_fail_while_decoding() {
    let json = serde_json::to_string(&HostMessage::Configure {
        mode: BootMode::Run,
        device: device(),
        network: GuestAddressing::QEMU_USER,
        environment: vec![],
        secrets: vec![],
        endpoints: vec![],
        authority: None,
        computer_tools: vec![],
        codex_no_telemetry: false,
        accounts: BootAccounts::default(),
        browser_tabs: false,
    })
    .unwrap()
    .replace("dev-1", "bad\\nhost");
    let bytes = format!("{json}\n").into_bytes();
    let mut r = BufReader::new(bytes.as_slice());
    assert!(matches!(recv::<HostMessage>(&mut r), Err(WireError::Json(_))));
}

#[test]
fn a_plan_with_a_bad_url_or_a_key_with_a_newline_is_refused() {
    let install = r#"{"type":"install","request":1,"environment":[],"packages":[{"id":"x","version":"1.0",
        "url":"http://x.example/a","digest":{"algorithm":"sha256","value":"00"},
        "packing":{"kind":"tar_gz"},"commands":[]}]}"#
        .replace('\n', "");
    assert!(serde_json::from_str::<HostMessage>(&install).is_err());
    let secrets = r#"{"type":"secrets","secrets":[{"name":"A","value":"sk-abc\ndef12"}]}"#;
    assert!(serde_json::from_str::<HostMessage>(secrets).is_err());
    let fine = r#"{"type":"secrets","secrets":[{"name":"A","value":"sk-abcdef12"}]}"#;
    let m: HostMessage = serde_json::from_str(fine).unwrap();
    assert!(!format!("{m:?}").contains("sk-abc"), "keys never show");
}

#[test]
fn a_browser_state_from_an_older_agent_reads() {
    let old: GuestMessage =
        serde_json::from_str(r#"{"type":"browser","state":{"state":"running"}}"#).unwrap();
    assert_eq!(
        old,
        GuestMessage::Browser {
            state: BrowserState::Running {
                opened: 0,
                run: 0,
                limited: false,
                dialog: false
            }
        }
    );
    let failed: BrowserState = serde_json::from_str(r#"{"state":"failed","error":"e"}"#).unwrap();
    assert_eq!(
        failed,
        BrowserState::Failed {
            error: "e".into(),
            why: BrowserFault::Failed
        },
        "an agent from before the codes"
    );
}

#[test]
fn a_browsers_cookies_fit_a_line_and_an_open_from_before_prefs_reads() {
    let cookie = anclav_domain::Cookie::new(
        ".example.com",
        "/",
        "sid",
        "v'\"<x>",
        Some(1),
        true,
        true,
        anclav_domain::SameSite::Lax,
    )
    .unwrap();
    let answer = GuestMessage::BrowserData {
        request: 3,
        result: Ok(DataAnswer::Cookies {
            cookies: vec![cookie; 5],
        }),
    };
    let mut buf = Vec::new();
    send(&mut buf, &answer).unwrap();
    assert_eq!(
        recv::<GuestMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        answer
    );
    let old = r#"{"type":"browser","command":{"do":"open","config":"{}","screen":[1440,900],"url":null}}"#;
    let HostMessage::Browser {
        command:
            BrowserCommand::Open {
                prefs,
                url,
                udp,
                tab_discard_minutes,
                agent_control,
                ..
            },
    } = serde_json::from_str(old).unwrap()
    else {
        unreachable!("not an open");
    };
    assert_eq!(
        (prefs.as_str(), url, udp, tab_discard_minutes, agent_control),
        ("", None, false, 0, false)
    );
    // An older guest's running browser never claims the agent's limits.
    let older: GuestMessage =
        serde_json::from_str(r#"{"type":"browser","state":{"state":"running","opened":1,"run":2}}"#).unwrap();
    assert_eq!(
        older,
        GuestMessage::Browser {
            state: BrowserState::Running {
                opened: 1,
                run: 2,
                limited: false,
                dialog: false
            }
        }
    );
    let with_sleeper = HostMessage::Browser {
        command: BrowserCommand::Open {
            config: "{}".into(),
            screen: (1440, 900),
            url: None,
            prefs: String::new(),
            fonts: None,
            font_disk: false,
            udp: true,
            tab_discard_minutes: 15,
            agent_control: true,
        },
    };
    let mut sbuf = Vec::new();
    send(&mut sbuf, &with_sleeper).unwrap();
    assert_eq!(
        recv::<HostMessage>(&mut BufReader::new(sbuf.as_slice())).unwrap(),
        with_sleeper
    );
}

#[test]
fn browser_addon_messages_and_protocol_version_round_trip() {
    assert_eq!(PROTOCOL_VERSION, 13);
    let id = anclav_domain::AddonId::try_from("dark-reader").unwrap();
    let begin = HostMessage::BrowserAddonInstall {
        request: 7,
        ask: AddonAsk::Begin {
            id: id.clone(),
            size: 1024,
            sha256: "a".repeat(64),
        },
    };
    let chunk = HostMessage::BrowserAddonInstall {
        request: 8,
        ask: AddonAsk::Chunk {
            transfer: 1,
            bytes: anclav_domain::Bytes(vec![1, 2, 3]),
        },
    };
    let remove = HostMessage::BrowserAddonInstall {
        request: 9,
        ask: AddonAsk::Remove { id },
    };
    for msg in [begin, chunk, remove] {
        let mut buf = Vec::new();
        send(&mut buf, &msg).unwrap();
        assert_eq!(
            recv::<HostMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
            msg
        );
    }
    let reply = GuestMessage::BrowserAddon {
        request: 7,
        result: Ok(AddonAnswer::Transfer { transfer: 1 }),
    };
    let mut buf = Vec::new();
    send(&mut buf, &reply).unwrap();
    assert_eq!(
        recv::<GuestMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        reply
    );
    let stage_req = HostMessage::HarnessStage {
        request: 10,
        ask: HarnessStageAsk::Cancel { transfer: 1 },
    };
    let mut sbuf = Vec::new();
    send(&mut sbuf, &stage_req).unwrap();
    assert_eq!(
        recv::<HostMessage>(&mut BufReader::new(sbuf.as_slice())).unwrap(),
        stage_req
    );
    let stage_reply = GuestMessage::HarnessStage {
        request: 10,
        result: Ok(HarnessStageAnswer::Installed { bytes: 42 }),
    };
    let mut rbuf = Vec::new();
    send(&mut rbuf, &stage_reply).unwrap();
    assert_eq!(
        recv::<GuestMessage>(&mut BufReader::new(rbuf.as_slice())).unwrap(),
        stage_reply
    );
}

#[test]
fn oversized_lines_are_refused() {
    let big = vec![b'x'; MAX_LINE + 10];
    let mut r = BufReader::new(big.as_slice());
    assert!(matches!(recv::<GuestMessage>(&mut r), Err(WireError::TooLong)));
}

#[test]
fn a_signal_and_its_refusal_read_back() {
    let ask = HostMessage::Signal {
        request: 4,
        pid: 1,
        started: 0,
        signal: ProcessSignal::Kill,
    };
    let json = serde_json::to_string(&ask).unwrap();
    assert_eq!(serde_json::from_str::<HostMessage>(&json).unwrap(), ask);
    let refused = GuestMessage::Signalled {
        request: 4,
        result: Err(SignalRefusal::Protected),
    };
    let json = serde_json::to_string(&refused).unwrap();
    assert_eq!(serde_json::from_str::<GuestMessage>(&json).unwrap(), refused);
}

#[test]
fn guest_ports_message_round_trips() {
    let msg = GuestMessage::Ports {
        ports: vec![
            GuestPort::new(3000, "node").unwrap(),
            GuestPort::new(5173, "vite").unwrap(),
        ],
    };
    let mut buf = Vec::new();
    send(&mut buf, &msg).unwrap();
    assert_eq!(
        recv::<GuestMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        msg
    );
}

#[test]
fn only_an_agent_that_says_so_sets_the_clock() {
    let older: GuestMessage = serde_json::from_str(
        r#"{"type":"hello","protocol":11,"agent_version":"0.3.7","applied_revision":null}"#,
    )
    .unwrap();
    assert!(matches!(
        older,
        GuestMessage::Hello {
            sets_clock: false,
            moves_files: false,
            ..
        }
    ));
    let clock = HostMessage::Clock {
        unix_ms: 1_765_000_000_123,
    };
    let mut buf = Vec::new();
    send(&mut buf, &clock).unwrap();
    assert_eq!(
        recv::<HostMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        clock
    );
}

#[test]
fn tabs_go_only_to_a_host_that_takes_them() {
    let configure = HostMessage::Configure {
        mode: BootMode::Run,
        device: device(),
        network: GuestAddressing::QEMU_USER,
        environment: vec![],
        secrets: vec![],
        endpoints: vec![],
        authority: None,
        computer_tools: vec![],
        codex_no_telemetry: false,
        accounts: BootAccounts::default(),
        browser_tabs: true,
    };
    let json = serde_json::to_string(&configure).unwrap();
    assert!(json.contains(r#""browser_tabs":true"#));
    // An older host never names it: the agent then sends no tabs.
    let older: HostMessage = serde_json::from_str(&json.replace(r#","browser_tabs":true"#, "")).unwrap();
    assert!(matches!(
        older,
        HostMessage::Configure {
            browser_tabs: false,
            ..
        }
    ));
    let update: TabsUpdate = serde_json::from_value(serde_json::json!({
        "tabs": [{ "title": "Docs", "url": "https://docs.example/", "active": true }],
        "total": 1,
    }))
    .unwrap();
    let msg = GuestMessage::Tabs { update };
    let mut buf = Vec::new();
    send(&mut buf, &msg).unwrap();
    assert_eq!(
        recv::<GuestMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        msg
    );
}

#[test]
fn a_processes_watch_names_its_views_and_one_from_before_still_reads() {
    let on = HostMessage::Processes {
        watch: true,
        details: vec![ProcessDetail::Disk],
    };
    let json = serde_json::to_string(&on).unwrap();
    assert_eq!(json, r#"{"type":"processes","watch":true,"details":["disk"]}"#);
    assert_eq!(serde_json::from_str::<HostMessage>(&json).unwrap(), on);
    let before: HostMessage = serde_json::from_str(r#"{"type":"processes","watch":false}"#).unwrap();
    assert_eq!(
        before,
        HostMessage::Processes {
            watch: false,
            details: vec![]
        }
    );
}

#[test]
fn computer_tools_configure_and_live_update_round_trip() {
    let configure = HostMessage::Configure {
        mode: BootMode::Run,
        device: device(),
        network: GuestAddressing::QEMU_USER,
        environment: vec![],
        secrets: vec![],
        endpoints: vec![],
        authority: None,
        computer_tools: vec!["xcodebuild".into(), "swift".into()],
        codex_no_telemetry: false,
        accounts: BootAccounts::default(),
        browser_tabs: false,
    };
    let json = serde_json::to_string(&configure).unwrap();
    assert!(json.contains(r#""computer_tools":["xcodebuild","swift"]"#));
    assert_eq!(serde_json::from_str::<HostMessage>(&json).unwrap(), configure);

    let live = HostMessage::ComputerTools {
        tools: vec!["blender".into()],
    };
    let mut buf = Vec::new();
    send(&mut buf, &live).unwrap();
    assert_eq!(
        recv::<HostMessage>(&mut BufReader::new(buf.as_slice())).unwrap(),
        live
    );
}
