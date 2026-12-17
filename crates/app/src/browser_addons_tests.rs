#![allow(clippy::panic, reason = "a test fails by panicking")]

use std::net::{IpAddr, Ipv4Addr};

use anclav_domain::{
    AddonError, BrowserChange, BrowserOs, ExitAddress, PublicExit, PublicProxy, PublicWireGuard, Setting,
    WebRtc, sha256_hex,
};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::*;
use crate::browser::tests::made;
use crate::browser::{BrowserRequest, BrowserStatus};
use crate::fakes::{FakeImages, FakeRuntime, FakeStore};

fn make_stored_xpi(manifest: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    let name = b"manifest.json";
    let crc = simple_crc32(manifest);
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&u32::try_from(manifest.len()).unwrap().to_le_bytes());
    out.extend_from_slice(&u32::try_from(manifest.len()).unwrap().to_le_bytes());
    out.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(manifest);

    cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    cd.extend_from_slice(&[20, 3]);
    cd.extend_from_slice(&20u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u32.to_le_bytes());
    cd.extend_from_slice(&crc.to_le_bytes());
    cd.extend_from_slice(&u32::try_from(manifest.len()).unwrap().to_le_bytes());
    cd.extend_from_slice(&u32::try_from(manifest.len()).unwrap().to_le_bytes());
    cd.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&0u16.to_le_bytes());
    cd.extend_from_slice(&(0o100_644u32 << 16).to_le_bytes());
    cd.extend_from_slice(&0u32.to_le_bytes());
    cd.extend_from_slice(name);

    let cd_off = u32::try_from(out.len()).unwrap();
    let cd_len = u32::try_from(cd.len()).unwrap();
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn simple_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

struct FakeFetcher {
    bytes: Vec<u8>,
    sha256: String,
}

impl AddonFetcher for FakeFetcher {
    fn fetch_amo(&self, _: &str) -> PortResult<FetchedAddon> {
        Ok(FetchedAddon {
            bytes: self.bytes.clone(),
            sha256: self.sha256.clone(),
        })
    }
}

#[test]
fn match_device_resets_browser_and_aligns_device_to_exit_with_zero_findings() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let mut p = made(&store);
    p.exit = PublicExit::System;
    store.save(&p).unwrap();
    runtime.set_ready(&p.id);
    let de = ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)),
        country: Some("DE".into()),
        city: None,
        timezone: None,
        coords: None,
    };
    *runtime.exit_addr.borrow_mut() = Some(de.clone());
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(3);
    svc.change(
        &p.id,
        BrowserChange::Os(Setting::Custom(BrowserOs::MacOs)),
        &mut rng,
    )
    .unwrap();
    svc.change(&p.id, BrowserChange::WebRtc(WebRtc::Off), &mut rng)
        .unwrap();
    let rev_before = store.load(&p.id).unwrap().unwrap().device_revision;

    let matched = svc.match_device(&p.id, true, &mut rng).unwrap();
    assert_eq!(matched.device.timezone.as_str(), "Europe/Berlin");
    assert_eq!(matched.device.locale.as_str(), "de_DE.UTF-8");
    assert_eq!(matched.device_revision, rev_before + 1);
    let persona = matched.browser.as_ref().unwrap();
    let resolved = persona.resolve(&matched.device, &matched.resources, Some(&de));
    assert!(resolved.findings.is_empty(), "{:?}", resolved.findings);
    assert_eq!(resolved.config["webrtc:ipv4"], "203.0.113.7");
}

#[test]
fn open_sets_udp_true_only_for_wireguard_and_passes_exit_address() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let mut p = made(&store);
    p.exit = PublicExit::Socks5(PublicProxy {
        host: "127.0.0.1".into(),
        port: 1080,
        user: None,
        names: anclav_domain::ProxyNames::default(),
    });
    store.save(&p).unwrap();
    runtime.set_ready(&p.id);
    *runtime.exit_addr.borrow_mut() = Some(ExitAddress::Found {
        ip: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 9)),
        country: Some("NL".into()),
        city: None,
        timezone: None,
        coords: None,
    });
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let mut rng = StdRng::seed_from_u64(4);
    svc.open(&p.id, None, &mut rng).unwrap();
    let Some(BrowserRequest::Open { config, udp, .. }) = runtime.last_browser(&p.id) else {
        panic!("expected open");
    };
    assert!(!udp, "SOCKS5 does not carry UDP");
    assert!(config.contains("198.51.100.9"));

    // WireGuard sets udp = true.
    let mut wg_p = store.load(&p.id).unwrap().unwrap();
    let key =
        anclav_domain::WgKey::try_from("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_owned()).unwrap();
    let addr = anclav_domain::Ipv4Net {
        addr: Ipv4Addr::new(10, 9, 0, 2),
        prefix: 32,
    };
    let ep = anclav_domain::WgEndpoint {
        host: "198.51.100.1".into(),
        port: 51820,
    };
    wg_p.exit = PublicExit::WireGuard(Box::new(PublicWireGuard {
        address: addr,
        dns: vec![],
        mtu: None,
        peer_public_key: key,
        endpoint: ep,
        allowed_ips: vec![],
        keepalive_s: None,
        preshared: false,
    }));
    store.save(&wg_p).unwrap();
    svc.open(&p.id, None, &mut rng).unwrap();
    let Some(BrowserRequest::Open { udp, .. }) = runtime.last_browser(&p.id) else {
        panic!("expected open");
    };
    assert!(udp, "WireGuard carries UDP");
}

#[test]
fn addons_fetch_inspect_install_toggle_and_remove() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let xpi = make_stored_xpi(
        br#"{"name":"Sample Ext","version":"2.1.0","permissions":["tabs","<all_urls>"],"browser_specific_settings":{"gecko":{"id":"sample@ext.test"}}}"#,
    );
    let sha = sha256_hex(&xpi);

    // Bad hash from AMO is rejected before anything reaches the guest.
    let bad = FakeFetcher {
        bytes: xpi.clone(),
        sha256: "0".repeat(64),
    };
    assert!(matches!(
        BrowserService::<FakeStore, FakeRuntime, FakeImages>::fetch_and_inspect_amo("sample", &bad),
        Err(AppError::Addon(AddonError::HashMismatch))
    ));

    let good = FakeFetcher {
        bytes: xpi,
        sha256: sha,
    };
    let (inspected, bytes) = BrowserService::<FakeStore, FakeRuntime, FakeImages>::fetch_and_inspect_amo(
        "https://addons.mozilla.org/en-US/firefox/addon/sample/",
        &good,
    )
    .unwrap();
    assert_eq!(inspected.manifest.name, "Sample Ext");
    assert_eq!(inspected.manifest.permissions, ["tabs"]);
    assert_eq!(inspected.manifest.host_permissions, ["<all_urls>"]);

    let mut rng = StdRng::seed_from_u64(5);
    let (updated, installed) = svc.install_addon(&p.id, &bytes, &mut rng).unwrap();
    assert_eq!(installed.id.as_str(), "sample-ext.test");
    assert_eq!(updated.browser.as_ref().unwrap().addons().len(), 1);
    assert!(runtime.addons.borrow().contains_key("sample-ext.test"));

    // Duplicate install rejected.
    assert!(matches!(
        svc.install_addon(&p.id, &bytes, &mut rng),
        Err(AppError::Addon(AddonError::Duplicate(_)))
    ));

    // Toggle disabled.
    let toggled = svc
        .set_addon_enabled(&p.id, &installed.id, false, &mut rng)
        .unwrap();
    assert!(!toggled.browser.as_ref().unwrap().addons()[0].enabled);

    // Refused while browser is running.
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    assert!(matches!(
        svc.remove_addon(&p.id, &installed.id),
        Err(AppError::BrowserOpen(_))
    ));

    runtime.set_browser(None);
    let removed = svc.remove_addon(&p.id, &installed.id).unwrap();
    assert!(removed.browser.as_ref().unwrap().addons().is_empty());
    assert!(!runtime.addons.borrow().contains_key("sample-ext.test"));
}

#[test]
fn addons_install_and_remove_close_open_browser_when_requested() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let svc = BrowserService::new(&store, &runtime, &FakeImages);
    let xpi = make_stored_xpi(
        br#"{"name":"Close Ext","version":"1.0.0","permissions":["tabs"],"browser_specific_settings":{"gecko":{"id":"close@ext.test"}}}"#,
    );
    let mut rng = StdRng::seed_from_u64(9);

    // Refused when browser is open and close_if_open is false.
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 1,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    assert!(matches!(
        svc.install_addon_with_close(&p.id, &xpi, false, &mut rng),
        Err(AppError::BrowserOpen(_))
    ));

    // Closes open browser cleanly and installs when close_if_open is true.
    let (updated, installed) = svc.install_addon_with_close(&p.id, &xpi, true, &mut rng).unwrap();
    assert_eq!(installed.id.as_str(), "close-ext.test");
    assert_eq!(updated.browser.as_ref().unwrap().addons().len(), 1);
    assert!(runtime.addons.borrow().contains_key("close-ext.test"));

    // Duplicate install with close_if_open=true must fail BEFORE closing the browser.
    runtime.set_browser(Some(BrowserStatus::Running {
        opened: 0,
        run: 2,
        limited: false,
        dialog: false,
        tabs: 0,
    }));
    assert!(matches!(
        svc.install_addon_with_close(&p.id, &xpi, true, &mut rng),
        Err(AppError::Addon(AddonError::Duplicate(_)))
    ));
    assert!(
        svc.ready(&p.id).unwrap(),
        "browser must stay open on duplicate error"
    );

    // Refused remove when close_if_open is false, succeeds when true.
    assert!(matches!(
        svc.remove_addon_with_close(&p.id, &installed.id, false),
        Err(AppError::BrowserOpen(_))
    ));
    let removed = svc.remove_addon_with_close(&p.id, &installed.id, true).unwrap();
    assert!(removed.browser.as_ref().unwrap().addons().is_empty());
    assert!(!runtime.addons.borrow().contains_key("close-ext.test"));
}

#[test]
fn tab_discard_minutes_injects_tab_sleeper_addon_and_user_chrome_pref_only_when_nonzero() {
    let (store, runtime) = (FakeStore::default(), FakeRuntime::default());
    let p = made(&store);
    runtime.set_ready(&p.id);
    let expected_dir = format!(
        "/home/{}/{}",
        p.device.user.as_str(),
        anclav_domain::TAB_SLEEPER_REL_DIR
    );
    let mut rng = StdRng::seed_from_u64(8);

    // Enabled (15 min): injects tab-sleeper dir into CAMOU_CONFIG addons, enables userChrome.css,
    // and passes tab_discard_minutes = 15.
    let enabled = BrowserService::new(&store, &runtime, &FakeImages).with_tab_discard_minutes(15);
    enabled.open(&p.id, None, &mut rng).unwrap();
    let Some(BrowserRequest::Open {
        config,
        prefs,
        tab_discard_minutes,
        ..
    }) = runtime.last_browser(&p.id)
    else {
        panic!("expected BrowserRequest::Open");
    };
    assert_eq!(tab_discard_minutes, 15);
    assert!(
        config.contains(&expected_dir),
        "expected {expected_dir} in config: {config}"
    );
    assert!(
        prefs.contains("toolkit.legacyUserProfileCustomizations.stylesheets"),
        "expected userChrome pref in prefs: {prefs}"
    );

    // Disabled (0): omits tab-sleeper dir and userChrome pref, passes tab_discard_minutes = 0.
    let disabled = BrowserService::new(&store, &runtime, &FakeImages).with_tab_discard_minutes(0);
    disabled.open(&p.id, None, &mut rng).unwrap();
    let Some(BrowserRequest::Open {
        config,
        prefs,
        tab_discard_minutes,
        ..
    }) = runtime.last_browser(&p.id)
    else {
        panic!("expected BrowserRequest::Open");
    };
    assert_eq!(tab_discard_minutes, 0);
    assert!(
        !config.contains(anclav_domain::TAB_SLEEPER_REL_DIR),
        "tab-sleeper must be omitted when disabled: {config}"
    );
    assert!(
        !prefs.contains("toolkit.legacyUserProfileCustomizations.stylesheets"),
        "userChrome pref must be omitted when disabled: {prefs}"
    );
}
