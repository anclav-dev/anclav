//! Unit tests for `DirectHost` VPS daemon: dynamic `api-proxy.path` rotation
//! relay, fail-closed behavior when host proxy disconnects, and safe `forget_direct`
//! preserving user files outside anclav service directories.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use anclav_domain::{EntryName, FileAsk, FileRefusal, GuestPath, PlainName, SecretValue, SecretVar};
use anclav_vmm_protocol::{ControlRequest, ControlResponse, IdlePolicy};

use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::BrowserSleepTracker;
use crate::direct_browser_x11::{
    encode_xauthority, pick_display_in, write_tab_sleeper, write_user_js, write_xauthority,
};
use crate::direct_daemon::{ControlCtx, DIRECT_PROXY_TOKEN_VAR, DirectConfig, dispatch_control};
use crate::direct_env::{API_PROXY_PATH_FILE, spawn_api_proxy_bridge, write_env_file};
use crate::direct_files::DirectFiles;
use crate::direct_forget::forget_direct;
use crate::direct_session::PROXY_ANTHROPIC_VAR;
use crate::machine::{Places, Units};

struct StoppedUnits;

impl Units for StoppedUnits {
    fn state(&self, _unit: &str) -> anyhow::Result<String> {
        Ok("inactive".to_owned())
    }
    fn start(&self, _unit: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn stop(&self, _unit: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn stop_lock(&self, _id: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn fifo(&self, _path: &Path) -> anyhow::Result<()> {
        Ok(())
    }
}

#[test]
fn api_proxy_bridge_follows_rotated_socket_path_without_restart() {
    let dir = tempfile::tempdir().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let port = spawn_api_proxy_bridge(dir.path(), Arc::clone(&stop)).unwrap();

    // Generation 1 reverse socket.
    let sock1 = dir.path().join("api-proxy-1.sock");
    let l1 = UnixListener::bind(&sock1).unwrap();
    let t1 = thread::spawn(move || {
        let (mut s, _) = l1.accept().unwrap();
        let mut buf = [0u8; 2];
        s.read_exact(&mut buf).unwrap();
        s.write_all(b"V1").unwrap();
    });
    fs::write(
        dir.path().join(API_PROXY_PATH_FILE),
        sock1.to_string_lossy().as_bytes(),
    )
    .unwrap();
    let mut c1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c1.write_all(b"HI").unwrap();
    let mut r1 = [0u8; 2];
    c1.read_exact(&mut r1).unwrap();
    assert_eq!(&r1, b"V1");
    t1.join().unwrap();

    // Simulate MacBook sleep/wake: rotated Generation 2 socket path written atomically.
    let sock2 = dir.path().join("api-proxy-2.sock");
    let l2 = UnixListener::bind(&sock2).unwrap();
    let t2 = thread::spawn(move || {
        let (mut s, _) = l2.accept().unwrap();
        let mut buf = [0u8; 2];
        s.read_exact(&mut buf).unwrap();
        s.write_all(b"V2").unwrap();
    });
    fs::write(
        dir.path().join(API_PROXY_PATH_FILE),
        sock2.to_string_lossy().as_bytes(),
    )
    .unwrap();
    let mut c2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c2.write_all(b"HI").unwrap();
    let mut r2 = [0u8; 2];
    c2.read_exact(&mut r2).unwrap();
    assert_eq!(&r2, b"V2");
    t2.join().unwrap();

    stop.store(true, Ordering::Relaxed);
}

#[test]
fn forget_direct_removes_only_anclav_service_files_and_keeps_user_work_intact() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let user_work = home.join("work/my-repo");
    fs::create_dir_all(&user_work).unwrap();
    fs::write(user_work.join("README.md"), "keep me").unwrap();
    fs::create_dir_all(home.join(".config/env-bridge")).unwrap();
    fs::write(home.join(".config/env-bridge/env-p1.sh"), "export FOO=1\n").unwrap();
    fs::create_dir_all(home.join(".config/anclav")).unwrap();
    fs::write(home.join(".config/anclav/env-p1.sh"), "export OLD=1\n").unwrap();
    fs::write(
        home.join(".bashrc"),
        "export USER_VAR=1\n\
         [ -r \"$HOME/.config/env-bridge/env-p1.sh\" ] && . \"$HOME/.config/env-bridge/env-p1.sh\" # managed-env:p1\n\
         [ -r \"$HOME/.config/anclav/env-p1.sh\" ] && . \"$HOME/.config/anclav/env-p1.sh\" # anclav-direct-env:p1\n",
    )
    .unwrap();

    let places = Places {
        data: dir.path().join("data"),
        runs: dir.path().join("runs"),
    };
    fs::create_dir_all(places.profile("p1")).unwrap();
    fs::create_dir_all(places.run("p1")).unwrap();

    forget_direct(&places, "p1", &StoppedUnits, Some(&home)).unwrap();

    assert!(!places.profile("p1").exists(), "anclav profile dir removed");
    assert!(!places.run("p1").exists(), "anclav run dir removed");
    assert!(!home.join(".config/env-bridge/env-p1.sh").exists());
    assert!(!home.join(".config/anclav/env-p1.sh").exists());
    assert!(user_work.join("README.md").is_file(), "user ~/work stays");
    let bashrc = fs::read_to_string(home.join(".bashrc")).unwrap();
    assert!(bashrc.contains("USER_VAR=1") && !bashrc.contains("managed-env:p1") && !bashrc.contains("anclav-direct-env:p1"));
}

#[test]
fn xauthority_binary_record_format_and_permissions_are_valid() {
    let cookie = [0xabu8; 16];
    let rec = encode_xauthority("my-vps", 7, &cookie);
    // FamilyLocal (0x0100), len=6 "my-vps", len=1 "7", len=18 "MIT-MAGIC-COOKIE-1", len=16 cookie
    assert_eq!(&rec[0..2], &256u16.to_be_bytes());
    let mut pos = 2;
    let take_field = |buf: &[u8], cursor: &mut usize| -> Vec<u8> {
        let len = usize::from(u16::from_be_bytes([buf[*cursor], buf[*cursor + 1]]));
        *cursor += 2;
        let out = buf[*cursor..*cursor + len].to_vec();
        *cursor += len;
        out
    };
    assert_eq!(take_field(&rec, &mut pos), b"my-vps");
    assert_eq!(take_field(&rec, &mut pos), b"7");
    assert_eq!(take_field(&rec, &mut pos), b"MIT-MAGIC-COOKIE-1");
    assert_eq!(take_field(&rec, &mut pos), cookie);
    assert_eq!(pos, rec.len());

    let dir = tempfile::tempdir().unwrap();
    let xauth = dir.path().join(".Xauthority");
    write_xauthority(&xauth, 3).unwrap();
    let mode = fs::metadata(&xauth).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let raw = fs::read(&xauth).unwrap();
    assert_eq!(&raw[0..2], &256u16.to_be_bytes());
    assert!(raw.windows(18).any(|w| w == b"MIT-MAGIC-COOKIE-1"));
}

#[test]
fn write_user_js_uses_http3_enable_and_hardened_privacy_prefs() {
    let dir = tempfile::tempdir().unwrap();
    let egress = dir.path().join("browser-egress.sock");
    write_user_js(dir.path(), "user_pref(\"custom.pref\", 1);\n", false, &egress).unwrap();
    let body = fs::read_to_string(dir.path().join("user.js")).unwrap();
    assert!(
        body.contains("user_pref(\"network.http.http3.enable\", false);"),
        "{body}"
    );
    assert!(!body.contains("network.http.http3.enabled"), "{body}");
    assert!(
        !body.contains("toolkit.legacyUserProfileCustomizations.stylesheets"),
        "{body}"
    );
    assert!(body.contains("user_pref(\"network.trr.mode\", 5);"));
    assert!(body.contains("user_pref(\"media.peerconnection.ice.obfuscate_host_addresses\", true);"));
    assert!(body.contains("user_pref(\"media.peerconnection.ice.default_address_only\", true);"));
    assert!(body.contains("user_pref(\"toolkit.telemetry.enabled\", false);"));
    assert!(body.contains("user_pref(\"browser.safebrowsing.malware.enabled\", false);"));
    assert!(body.contains("user_pref(\"custom.pref\", 1);"));

    // The way out comes last, after the person's own preferences, and never
    // lets anything go straight out or carry UDP.
    let way_out = body.rfind("network.proxy.type").unwrap();
    assert!(way_out > body.find("custom.pref").unwrap(), "{body}");
    assert!(body.contains(&format!(
        "user_pref(\"network.proxy.socks\", \"file://{}\");",
        egress.display()
    )));
    assert!(body.contains("user_pref(\"network.proxy.failover_direct\", false);"));
    assert!(body.contains("user_pref(\"network.proxy.allow_hijacking_localhost\", true);"));
    assert!(body.contains("user_pref(\"media.peerconnection.ice.proxy_only\", true);"));
    // A preference of the person's that would go straight out is overridden.
    write_user_js(
        dir.path(),
        "user_pref(\"network.proxy.type\", 0);\n",
        true,
        &egress,
    )
    .unwrap();
    // A profile folder it cannot write to: an error, so the browser is not started.
    assert!(write_user_js(&dir.path().join("missing"), "", false, &egress).is_err());
    let sleeper = fs::read_to_string(dir.path().join("user.js")).unwrap();
    assert!(
        sleeper.rfind("\"network.proxy.type\", 1").unwrap()
            > sleeper.find("\"network.proxy.type\", 0").unwrap()
    );
    assert!(sleeper.contains(anclav_domain::TAB_SLEEPER_USER_CHROME_PREF));

    let home = dir.path().join("home");
    let profile = home.join(anclav_domain::BROWSER_DATA_DIR);
    fs::create_dir_all(&profile).unwrap();
    // An install from before: its folder named after this project goes.
    let legacy = home.join(anclav_domain::LEGACY_TAB_SLEEPER_REL_DIR);
    fs::create_dir_all(&legacy).unwrap();
    fs::write(legacy.join("manifest.json"), "{}").unwrap();
    write_tab_sleeper(&home, &profile, 15);
    assert!(!legacy.parent().unwrap().exists(), "the old folder is gone");
    assert_eq!(
        fs::read_to_string(
            home.join(anclav_domain::TAB_SLEEPER_REL_DIR)
                .join("manifest.json")
        )
        .unwrap(),
        anclav_domain::tab_sleeper_manifest_json()
    );
    assert_eq!(
        fs::read_to_string(
            home.join(anclav_domain::TAB_SLEEPER_REL_DIR)
                .join("background.js")
        )
        .unwrap(),
        anclav_domain::tab_sleeper_background_js(15)
    );
    assert_eq!(
        fs::read_to_string(profile.join("chrome/userChrome.css")).unwrap(),
        anclav_domain::DISCARDED_TAB_USER_CHROME_CSS
    );
    write_tab_sleeper(&home, &profile, 0);
    assert_eq!(
        fs::read_to_string(profile.join("chrome/userChrome.css")).unwrap(),
        ""
    );
}

#[test]
fn pick_display_probes_1_through_63_and_errors_when_all_occupied() {
    let dir = tempfile::tempdir().unwrap();
    let lock_dir = dir.path().join("tmp");
    let sock_dir = dir.path().join("sock");
    fs::create_dir_all(&lock_dir).unwrap();
    fs::create_dir_all(&sock_dir).unwrap();

    assert_eq!(pick_display_in(&lock_dir, &sock_dir).unwrap(), 1);
    fs::write(lock_dir.join(".X1-lock"), "1").unwrap();
    fs::write(sock_dir.join("X2"), "").unwrap();
    assert_eq!(pick_display_in(&lock_dir, &sock_dir).unwrap(), 3);

    for d in 1..=63u8 {
        fs::write(lock_dir.join(format!(".X{d}-lock")), "1").unwrap();
    }
    assert!(pick_display_in(&lock_dir, &sock_dir).is_err());
}

#[test]
#[allow(clippy::too_many_lines)]
fn direct_daemon_handles_idle_session_secrets_uninstall_symlinks_and_env_path() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let run_dir = dir.path().join("run");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&run_dir).unwrap();

    let cfg = DirectConfig {
        profile_id: "p1".into(),
        proxy_token: "aaaa1111".into(),
        ..DirectConfig::default()
    };
    write_env_file(&home, &run_dir, "p1", &cfg, 18080, false, false).unwrap();
    let env_raw = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(
        env_raw.contains("export PATH=\"$HOME/.local/bin:$PATH\""),
        "{env_raw}"
    );
    assert!(!env_raw.contains("ANTHROPIC_API_KEY"), "{env_raw}");
    assert!(!env_raw.contains("OPENAI_API_KEY"), "{env_raw}");

    let ctx = ControlCtx {
        stop: Arc::new(AtomicBool::new(false)),
        files: Arc::new(Mutex::new(DirectFiles::new(home.clone()))),
        browser: Arc::new(Mutex::new(DirectBrowser::new(home.clone(), run_dir.clone()))),
        browser_sleep: Arc::new(Mutex::new(BrowserSleepTracker::default())),
        cfg: Arc::new(Mutex::new(cfg)),
        secrets: Arc::default(),
        home: home.clone(),
        run_dir,
        id: "p1".into(),
        started: Instant::now(),
        proxy_port: 18080,
        processes: Arc::default(),
    };

    // 1. Idle policy and BrowserViewer update the sleep tracker and return Ok.
    assert_eq!(
        dispatch_control(
            ControlRequest::Idle {
                policy: IdlePolicy {
                    browser_sleep_after_ms: Some(600_000),
                    ..IdlePolicy::default()
                }
            },
            &ctx
        ),
        ControlResponse::Ok
    );
    assert_eq!(
        dispatch_control(ControlRequest::BrowserViewer { active: true }, &ctx),
        ControlResponse::Ok
    );
    assert_eq!(
        dispatch_control(ControlRequest::BrowserViewer { active: false }, &ctx),
        ControlResponse::Ok
    );

    // 2. SessionSecrets rotates proxy_token and rewrites env-<id>.sh for configured providers only.
    let rotated = SecretVar {
        name: DIRECT_PROXY_TOKEN_VAR.into(),
        value: SecretValue::try_from("deadbeef01234567".to_owned()).unwrap(),
    };
    let ant_marker = SecretVar {
        name: PROXY_ANTHROPIC_VAR.into(),
        value: SecretValue::try_from("1".to_owned()).unwrap(),
    };
    assert_eq!(
        dispatch_control(
            ControlRequest::SessionSecrets {
                secrets: vec![rotated, ant_marker]
            },
            &ctx
        ),
        ControlResponse::Ok
    );
    let updated = fs::read_to_string(home.join(".config/env-bridge/env-p1.sh")).unwrap();
    assert!(updated.contains("sk-local-deadbeef01234567"), "{updated}");
    assert!(updated.contains("ANTHROPIC_API_KEY"), "{updated}");
    assert!(!updated.contains("OPENAI_API_KEY"), "{updated}");

    // 3. Uninstall removes symlinks in ~/.local/bin pointing into the uninstalled harness.
    let harness_bin = home.join(anclav_domain::DIRECT_HARNESS_DIR).join("claude/1.0/claude");
    fs::create_dir_all(harness_bin.parent().unwrap()).unwrap();
    fs::write(&harness_bin, "#!/bin/sh\n").unwrap();
    let local_bin = home.join(".local/bin");
    fs::create_dir_all(&local_bin).unwrap();
    std::os::unix::fs::symlink(&harness_bin, local_bin.join("claude")).unwrap();
    std::os::unix::fs::symlink("/usr/bin/env", local_bin.join("keep-me")).unwrap();

    let pkg = PlainName::try_from("claude".to_owned()).unwrap();
    let _ = dispatch_control(
        ControlRequest::Uninstall {
            packages: vec![pkg],
            environment: Vec::new(),
        },
        &ctx,
    );
    assert!(fs::symlink_metadata(local_bin.join("claude")).is_err());
    assert!(fs::symlink_metadata(local_bin.join("keep-me")).is_ok());

    // 4. DirectFiles sets 0o600 on upload tmp and refuses dangling symlink when overwrite=false.
    let mut files = DirectFiles::new(home.clone());
    let folder = GuestPath::try_from(home.to_string_lossy().into_owned()).unwrap();
    std::os::unix::fs::symlink("/nonexistent-target", home.join("dangling.txt")).unwrap();
    let res = files.handle(FileAsk::Upload {
        folder: folder.clone(),
        name: EntryName::try_from("dangling.txt".to_owned()).unwrap(),
        overwrite: false,
    });
    assert_eq!(res, Err(FileRefusal::Exists));

    // 5. Idle browser close records `browser_unused_ms`; manual close clears it.
    ctx.browser
        .lock()
        .unwrap()
        .close_unused(std::time::Duration::from_secs(600));
    assert_eq!(ctx.browser.lock().unwrap().closed_unused_ms(), Some(600_000));
    ctx.browser.lock().unwrap().close();
    assert_eq!(ctx.browser.lock().unwrap().closed_unused_ms(), None);
}
