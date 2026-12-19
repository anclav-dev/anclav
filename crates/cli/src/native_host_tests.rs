use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use anclav_app::{
    BrowserCap, ENGINE_AND_EXIT_NOTE, MachinePhase, MachineReach, RuntimeStatus, SessionTransferRequest,
    SessionTransferResult,
};
use anclav_domain::{
    Component, Components, Device, EntryOverride, ExitPin, JournalSettings, Location, Presets, Profile,
    ProfileId, ProxyNames, PublicExit, PublicProxy, Resources, ServerId, VaultId,
};
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::{Value, json};

use super::*;

struct StubBackend {
    profiles: Vec<ProfileSummary>,
    last_transfer: RefCell<Option<SessionTransferRequest>>,
    last_staged: RefCell<Option<StageTransferRequest>>,
    contacts: RefCell<Vec<(String, String)>>,
}

impl HostBackend for StubBackend {
    fn list_profiles(&self) -> Result<Vec<ProfileSummary>> {
        Ok(self.profiles.clone())
    }
    fn transfer(&self, request: &SessionTransferRequest) -> Result<SessionTransferResult> {
        *self.last_transfer.borrow_mut() = Some(request.clone());
        Ok(SessionTransferResult {
            imported_cookies: request.cookies.len(),
            aligned_fields: if request.align_fingerprint {
                vec!["timezone".to_owned(), "screen".to_owned()]
            } else {
                Vec::new()
            },
            opened_url: request.url.is_some(),
            warnings: vec![ENGINE_AND_EXIT_NOTE.to_owned()],
        })
    }
    fn stage_transfer(&self, request: &StageTransferRequest) -> Result<StageTransferResult> {
        validate_transfer_parts(request.url.as_deref(), &request.cookies, request.hints.as_ref())?;
        *self.last_staged.borrow_mut() = Some(request.clone());
        let domains = summarize_staged_domains(&request.cookies);
        Ok(StageTransferResult {
            transfer_id: "0123456789abcdef0123456789abcdef".to_owned(),
            cookie_count: request.cookies.len(),
            domain_count: domains.len(),
        })
    }
    fn extension_version(&self) -> Option<String> {
        Some("0.2.0.7".to_owned())
    }
    fn record_contact(&self, named: Option<&str>, version: &str) {
        self.contacts
            .borrow_mut()
            .push((named.unwrap_or("?").to_owned(), version.to_owned()));
    }
}

fn frame_bytes(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_le_bytes());
    out.extend_from_slice(payload);
    out
}

#[test]
fn framing_handles_eof_truncation_zero_len_oversized_and_round_trip() {
    // Clean EOF.
    let mut empty = Cursor::new(Vec::<u8>::new());
    assert!(read_frame(&mut empty).unwrap().is_none());

    // Truncated length prefix.
    let mut short = Cursor::new(vec![1u8, 2]);
    assert!(read_frame(&mut short).is_err());

    // Zero-length frame.
    let mut zero = Cursor::new(0u32.to_le_bytes().to_vec());
    assert!(read_frame(&mut zero).is_err());

    // Oversized (> 1 MiB) and hostile u32::MAX headers rejected before allocation.
    for huge in [u32::try_from(MAX_MESSAGE_BYTES + 1).unwrap(), u32::MAX] {
        let mut bad = Cursor::new(huge.to_le_bytes().to_vec());
        let err = read_frame(&mut bad).unwrap_err();
        assert!(err.to_string().contains("1 MiB"), "{err}");
    }

    // Valid round-trip of two frames.
    let mut buf = Vec::new();
    write_frame(&mut buf, br#"{"op":"ping"}"#).unwrap();
    write_frame(&mut buf, br#"{"op":"list_profiles"}"#).unwrap();
    let mut cursor = Cursor::new(buf);
    assert_eq!(read_frame(&mut cursor).unwrap().unwrap(), br#"{"op":"ping"}"#);
    assert_eq!(
        read_frame(&mut cursor).unwrap().unwrap(),
        br#"{"op":"list_profiles"}"#
    );
    assert!(read_frame(&mut cursor).unwrap().is_none());
}

#[test]
fn serve_round_trips_ping_list_transfer_and_errors() {
    let backend = StubBackend {
        profiles: vec![ProfileSummary {
            id: "work-1".to_owned(),
            name: "Work".to_owned(),
            has_browser: true,
            running: true,
        }],
        last_transfer: RefCell::new(None),
        last_staged: RefCell::new(None),
        contacts: RefCell::new(Vec::new()),
    };

    let mut input = Vec::new();
    input.extend_from_slice(&frame_bytes(
        br#"{"op":"ping","browser":"brave","extVersion":"0.2.0.1"}"#,
    ));
    input.extend_from_slice(&frame_bytes(br#"{"op":"list_profiles","extVersion":"0.2.0.1"}"#));
    input.extend_from_slice(&frame_bytes(
        br#"{
            "op":"transfer",
            "profileId":"work-1",
            "url":"https://claude.ai/chat",
            "alignFingerprint":true,
            "hints":{"language":"en-US","timezone":"America/New_York","screen":{"width":1920,"height":1080},"cores":8},
            "cookies":[{
                "domain":".claude.ai",
                "hostOnly":false,
                "path":"/",
                "name":"sessionKey",
                "value":"sk-test",
                "expirationDate":1893456000.5,
                "session":false,
                "secure":true,
                "httpOnly":true,
                "sameSite":"lax"
            }]
        }"#,
    ));
    input.extend_from_slice(&frame_bytes(b"not json"));
    input.extend_from_slice(&frame_bytes(br#"{"op":"nope"}"#));

    let mut output = Vec::new();
    serve(&mut Cursor::new(input), &mut output, &backend).unwrap();

    let mut reader = Cursor::new(output);
    let mut responses = Vec::new();
    while let Some(frame) = read_frame(&mut reader).unwrap() {
        responses.push(serde_json::from_slice::<Value>(&frame).unwrap());
    }
    assert_eq!(responses.len(), 5);
    assert_eq!(responses[0]["ok"], json!(true));
    assert_eq!(responses[0]["version"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(responses[0]["extensionVersion"], json!("0.2.0.7"));
    assert_eq!(responses[1]["extensionVersion"], json!("0.2.0.7"));
    assert_eq!(
        *backend.contacts.borrow(),
        vec![
            ("brave".to_owned(), "0.2.0.1".to_owned()),
            ("?".to_owned(), "0.2.0.1".to_owned())
        ],
        "kept from a message naming its version, the browser told by the host"
    );

    assert_eq!(responses[1]["ok"], json!(true));
    assert_eq!(
        responses[1]["profiles"],
        json!([{"id":"work-1","name":"Work","hasBrowser":true,"running":true}])
    );

    assert_eq!(responses[2]["ok"], json!(true));
    assert_eq!(responses[2]["importedCookies"], json!(1));
    assert_eq!(responses[2]["openedUrl"], json!(true));
    assert_eq!(responses[2]["alignedFields"], json!(["timezone", "screen"]));

    let captured = backend.last_transfer.borrow().clone().unwrap();
    assert_eq!(captured.profile_id.as_str(), "work-1");
    assert_eq!(captured.cookies.len(), 1);
    assert_eq!(captured.cookies[0].expiry, Some(1_893_456_000));
    assert!(captured.cookies[0].http_only);
    assert_eq!(captured.hints.unwrap().screen, Some((1920, 1080)));

    assert_eq!(responses[3]["ok"], json!(false));
    assert_eq!(responses[4]["ok"], json!(false));
}

fn sample_profile(id: &str, name: &str, rng: &mut StdRng) -> Profile {
    Profile {
        id: ProfileId::try_from(id).unwrap(),
        name: name.to_owned(),
        device: Device::generate(rng, ""),
        resources: Resources::default(),
        device_revision: 1,
        exit: PublicExit::None,
        entry: EntryOverride::default(),
        exit_pin: ExitPin::Off,
        projects: Vec::new(),
        presets: Presets::default(),
        browser: None,
        components: Components::default(),
        vault_id: Some(VaultId::generate(rng)),
        harnesses: BTreeMap::new(),
        signs_in: BTreeSet::new(),
        accounts: BTreeMap::new(),
        forget_other_accounts: false,
        providers: BTreeSet::new(),
        endpoints: Vec::new(),
        endpoint_keys: BTreeSet::new(),
        claude_code_endpoint: None,
        variables: BTreeSet::new(),
        location: Location::Local,
        runtime_mode: anclav_domain::ServerMode::MicroVm,
        encrypted: false,
        journal: JournalSettings::default(),
        folder: None,
        icon: None,
        color: None,
        host_build_mode: anclav_domain::HostBuildMode::Off,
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

#[test]
fn list_profiles_exposes_only_minimal_metadata_and_never_secrets_or_host_paths() {
    let mut rng = StdRng::seed_from_u64(99);
    let mut local = sample_profile("alpha", "Alpha", &mut rng);
    local.components.set(Component::Browser, true);
    local.exit = PublicExit::Socks5(PublicProxy {
        host: "proxy.secret.internal".to_owned(),
        port: 1080,
        user: Some("secret-proxy-user".to_owned()),
        names: ProxyNames::default(),
    });

    let mut remote = sample_profile("beta", "Beta", &mut rng);
    remote.components.set(Component::Browser, true);
    remote.location = Location::Server(ServerId::generate(&mut rng));

    let ready_status = |outdated| RuntimeStatus::Running {
        phase: MachinePhase::Ready,
        applied_revision: None,
        error: None,
        exit: None,
        identity: None,
        network: None,
        projects: Vec::new(),
        browser: None,
        install: None,
        outdated,
        memory_given_back: 0,
        reach: MachineReach::Local,
        ports: vec![],
        idle: None,
        tool_asks_seq: 0,
        tool_runs_seq: 0,
    };
    assert_eq!(
        transfer_readiness(BrowserCap::Ready, &ready_status(false)),
        (true, true)
    );
    assert_eq!(
        transfer_readiness(BrowserCap::Ready, &ready_status(true)),
        (true, false)
    );
    assert_eq!(
        transfer_readiness(BrowserCap::NeedsRestart, &ready_status(false)),
        (false, true)
    );
    assert_eq!(
        transfer_readiness(BrowserCap::OnServer, &ready_status(false)),
        (false, true)
    );

    let summaries = profile_summaries(&[local.clone(), remote], |p| {
        if p.id.as_str() == "alpha" {
            transfer_readiness(BrowserCap::Ready, &ready_status(false))
        } else {
            transfer_readiness(
                BrowserCap::OnServer,
                &RuntimeStatus::Stopped {
                    last: None,
                    applied_revision: None,
                    error: None,
                    idle: false,
                },
            )
        }
    });
    assert_eq!(summaries.len(), 2);
    assert!(summaries[0].has_browser && summaries[0].running);
    assert!(!summaries[1].has_browser && !summaries[1].running);

    let backend = StubBackend {
        profiles: summaries,
        last_transfer: RefCell::new(None),
        last_staged: RefCell::new(None),
        contacts: RefCell::new(Vec::new()),
    };
    let resp = dispatch(&json!({"op": "list_profiles"}), &backend);
    let serialized = resp.to_string();
    assert!(!serialized.contains("proxy.secret.internal"));
    assert!(!serialized.contains("secret-proxy-user"));
    assert!(!serialized.contains(local.vault_id.as_ref().unwrap().as_str()));
    assert!(!serialized.contains(local.device.hostname.as_str()));
    for item in resp["profiles"].as_array().unwrap() {
        let keys: Vec<&str> = item.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys.len(), 4);
        assert!(keys.contains(&"id"));
        assert!(keys.contains(&"name"));
        assert!(keys.contains(&"hasBrowser"));
        assert!(keys.contains(&"running"));
    }
}

#[test]
fn stage_transfer_validates_and_returns_counts_and_bundle_detection_works() {
    let backend = StubBackend {
        profiles: Vec::new(),
        last_transfer: RefCell::new(None),
        last_staged: RefCell::new(None),
        contacts: RefCell::new(Vec::new()),
    };
    let ok_resp = dispatch(
        &json!({
            "op": "stage_transfer",
            "profileId": "work-1",
            "url": "https://claude.ai/chat",
            "hints": {
                "os": "macos",
                "language": "en-US",
                "timezone": "Europe/Berlin",
                "screen": {"width": 1920, "height": 1080},
                "hardwareConcurrency": 10,
                "userAgent": "Mozilla/5.0"
            },
            "cookies": [
                {"domain": ".claude.ai", "path": "/", "name": "sessionKey", "value": "sk-1", "secure": true, "httpOnly": true, "sameSite": "lax"},
                {"domain": "accounts.google.com", "path": "/", "name": "SID", "value": "g-1", "secure": true, "httpOnly": true, "sameSite": "none"}
            ]
        }),
        &backend,
    );
    assert_eq!(ok_resp["ok"], json!(true));
    assert_eq!(ok_resp["cookieCount"], json!(2));
    assert_eq!(ok_resp["domainCount"], json!(2));
    assert_eq!(ok_resp["transferId"], json!("0123456789abcdef0123456789abcdef"));
    let staged = backend.last_staged.borrow().clone().unwrap();
    assert_eq!(staged.preferred_profile_id.as_deref(), Some("work-1"));
    let hints = staged.hints.unwrap();
    assert_eq!(hints.os.as_deref(), Some("macos"));
    assert_eq!(hints.cores, Some(10));

    // Bad URL rejected before staging.
    let bad_resp = dispatch(
        &json!({"op": "stage_transfer", "url": "javascript:alert(1)", "cookies": []}),
        &backend,
    );
    assert_eq!(bad_resp["ok"], json!(false));

    // App bundle resolution (including via Homebrew symlink).
    assert_eq!(
        enclosing_app_bundle(Path::new("/Applications/anclav.app/Contents/MacOS/anclav")),
        Some(PathBuf::from("/Applications/anclav.app"))
    );
    assert_eq!(enclosing_app_bundle(Path::new("/usr/local/bin/anclav")), None);

    #[cfg(unix)]
    {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("anclav.app");
        let real_cli = app.join("Contents/MacOS/anclav");
        let brew_bin = tmp.path().join("bin");
        std::fs::create_dir_all(real_cli.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&brew_bin).unwrap();
        std::fs::write(&real_cli, "").unwrap();
        let link = brew_bin.join("anclav");
        std::os::unix::fs::symlink(&real_cli, &link).unwrap();
        let resolved = crate::ctx::canonical_exe(link);
        assert_eq!(
            enclosing_app_bundle(&resolved),
            Some(std::fs::canonicalize(&app).unwrap())
        );
    }
}
