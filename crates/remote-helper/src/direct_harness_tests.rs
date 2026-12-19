//! Unit tests for `DirectHost` multi-arch harness resolution, `/usr/local/bin`
//! safe symlink placement/cleanup, and native `ControlRequest::Accounts`.

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anclav_domain::{
    AccountAnswer, AccountAsk, Credential, DIRECT_HARNESS_DIR, Harness, SettledSet, install_plan,
};
use anclav_vmm_protocol::{ControlRequest, ControlResponse};

use super::*;
use crate::direct_browser::DirectBrowser;
use crate::direct_browser_sleep::BrowserSleepTracker;
use crate::direct_daemon::{ControlCtx, DirectConfig, dispatch_control};
use crate::direct_files::DirectFiles;

fn test_ctx(home: &Path, run_dir: &Path) -> ControlCtx {
    ControlCtx {
        stop: Arc::new(AtomicBool::new(false)),
        files: Arc::new(Mutex::new(DirectFiles::new(home.to_path_buf()))),
        browser: Arc::new(Mutex::new(DirectBrowser::new(
            home.to_path_buf(),
            run_dir.to_path_buf(),
        ))),
        browser_sleep: Arc::new(Mutex::new(BrowserSleepTracker::default())),
        cfg: Arc::new(Mutex::new(DirectConfig {
            profile_id: "vps1".into(),
            ..DirectConfig::default()
        })),
        secrets: Arc::default(),
        home: home.to_path_buf(),
        run_dir: run_dir.to_path_buf(),
        id: "vps1".into(),
        started: Instant::now(),
        proxy_port: 18080,
        processes: Arc::default(),
    }
}

#[test]
fn resolve_package_for_arch_selects_native_x86_64_or_arm64_for_all_harnesses() {
    for h in Harness::ALL {
        let arm_plan = install_plan(h, Credential::Key, None).unwrap().pop().unwrap();
        let (x86_url, x86_digest, _) = resolve_package_for_arch(&arm_plan, "x86_64");
        assert_eq!(x86_url, h.package().artifact_x86_64.url, "{h:?}");
        assert_eq!(x86_digest, h.catalog_digest_for("x86_64"), "{h:?}");

        let (arm_url, arm_digest, _) = resolve_package_for_arch(&arm_plan, "aarch64");
        assert_eq!(arm_url, h.package().artifact.url, "{h:?}");
        assert_eq!(arm_digest, h.catalog_digest_for("aarch64"), "{h:?}");
    }
}

#[test]
fn system_bin_symlink_never_overwrites_real_file_and_cleans_only_our_links() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let sys_bin = dir.path().join("usr-local-bin");
    fs::create_dir_all(&sys_bin).unwrap();

    let harness_root = home.join(DIRECT_HARNESS_DIR);
    let pkg_dir = harness_root.join("opencode");
    let bin_v1 = pkg_dir.join("2.2.4/opencode");
    let bin_v2 = pkg_dir.join("2.2.5/opencode");
    fs::create_dir_all(bin_v1.parent().unwrap()).unwrap();
    fs::create_dir_all(bin_v2.parent().unwrap()).unwrap();
    fs::write(&bin_v1, "#!/bin/sh\n").unwrap();
    fs::write(&bin_v2, "#!/bin/sh\n").unwrap();

    // Creating and upgrading our own symlink in system_bin succeeds.
    link_system_bin(&sys_bin, &harness_root, "opencode", &bin_v1);
    assert_eq!(fs::read_link(sys_bin.join("opencode")).unwrap(), bin_v1);
    link_system_bin(&sys_bin, &harness_root, "opencode", &bin_v2);
    assert_eq!(fs::read_link(sys_bin.join("opencode")).unwrap(), bin_v2);

    // An existing non-symlink real file is NEVER overwritten.
    let real_file = sys_bin.join("claude");
    fs::write(&real_file, b"REAL-SYSTEM-BINARY").unwrap();
    link_system_bin(&sys_bin, &harness_root, "claude", &bin_v2);
    assert!(!fs::symlink_metadata(&real_file).unwrap().file_type().is_symlink());
    assert_eq!(fs::read(&real_file).unwrap(), b"REAL-SYSTEM-BINARY");

    // A colliding foreign symlink pointing outside DIRECT_HARNESS_DIR is NEVER overwritten.
    let foreign_codex = sys_bin.join("codex");
    std::os::unix::fs::symlink("/opt/homebrew/bin/codex", &foreign_codex).unwrap();
    link_system_bin(&sys_bin, &harness_root, "codex", &bin_v2);
    assert_eq!(
        fs::read_link(&foreign_codex).unwrap(),
        Path::new("/opt/homebrew/bin/codex")
    );

    // Unrelated symlinks in system_bin survive uninstall cleanup.
    let foreign = sys_bin.join("foreign");
    std::os::unix::fs::symlink("/usr/bin/env", &foreign).unwrap();

    remove_harness_symlinks_in(&sys_bin, &pkg_dir);
    assert!(
        fs::symlink_metadata(sys_bin.join("opencode")).is_err(),
        "our symlink into DIRECT_HARNESS_DIR was removed"
    );
    assert!(
        fs::symlink_metadata(&foreign).is_ok(),
        "unrelated symlink stays untouched"
    );
    assert_eq!(
        fs::read_link(&foreign_codex).unwrap(),
        Path::new("/opt/homebrew/bin/codex")
    );
    assert_eq!(fs::read(&real_file).unwrap(), b"REAL-SYSTEM-BINARY");
}

#[test]
fn direct_daemon_handles_accounts_read_sign_out_and_rejects_settle() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let run_dir = dir.path().join("run");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&run_dir).unwrap();
    let ctx = test_ctx(&home, &run_dir);

    // Empty $HOME returns clean empty Accounts answer (never "not available in Direct VPS mode").
    let empty_resp = dispatch_control(
        ControlRequest::Accounts {
            ask: AccountAsk::Read {
                harnesses: Harness::ALL.to_vec(),
            },
        },
        &ctx,
    );
    assert_eq!(
        empty_resp,
        ControlResponse::Accounts {
            answer: AccountAnswer::Accounts {
                accounts: Vec::new(),
                unreadable: Vec::new(),
            },
        }
    );

    // Seed a Codex sign-in and verify Read finds it and SignOut forgets it.
    let codex_dir = home.join(".codex");
    fs::create_dir_all(&codex_dir).unwrap();
    fs::write(
        codex_dir.join("auth.json"),
        r#"{"OPENAI_API_KEY":"sk-SECRET-DIRECT-VPS"}"#,
    )
    .unwrap();
    let found_resp = dispatch_control(
        ControlRequest::Accounts {
            ask: AccountAsk::Read {
                harnesses: vec![Harness::Codex],
            },
        },
        &ctx,
    );
    let ControlResponse::Accounts {
        answer: AccountAnswer::Accounts { accounts, unreadable },
    } = found_resp
    else {
        unreachable!("expected Accounts response, got {found_resp:?}");
    };
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].harness, Harness::Codex);
    assert!(unreadable.is_empty());

    let sign_out_resp = dispatch_control(
        ControlRequest::Accounts {
            ask: AccountAsk::SignOut {
                harness: Harness::Codex,
                slot: None,
            },
        },
        &ctx,
    );
    assert_eq!(
        sign_out_resp,
        ControlResponse::Accounts {
            answer: AccountAnswer::SignedOut,
        }
    );
    assert!(!codex_dir.join("auth.json").exists());

    // Separate-slot Settle / Sweep return a clear Direct VPS error.
    let settle_resp = dispatch_control(
        ControlRequest::Accounts {
            ask: AccountAsk::Settle {
                sets: vec![SettledSet::none(Harness::Codex)],
                forget: false,
            },
        },
        &ctx,
    );
    assert!(matches!(
        settle_resp,
        ControlResponse::Error { ref message } if message.contains("multiple accounts")
    ));
    let sweep_resp = dispatch_control(
        ControlRequest::Accounts {
            ask: AccountAsk::Sweep,
        },
        &ctx,
    );
    assert!(matches!(
        sweep_resp,
        ControlResponse::Error { ref message } if message.contains("multiple accounts")
    ));
}

#[test]
fn relink_skips_download_writes_inner_launcher_prunes_old_and_preserves_on_restart() {
    use std::os::unix::fs::PermissionsExt;

    use anclav_domain::PermissionMode;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let run_dir = dir.path().join("run-a");
    let sys_bin = dir.path().join("sys-bin");
    fs::create_dir_all(&run_dir).unwrap();
    fs::create_dir_all(&sys_bin).unwrap();

    let mut plan = install_plan(Harness::ClaudeCode, Credential::Key, None)
        .unwrap()
        .pop()
        .unwrap();
    plan.permission_mode = PermissionMode::Auto;
    let ver = plan.version.as_str();
    let (cmd_name, inner) = &plan.commands[0];

    let pkg_root = home.join(DIRECT_HARNESS_DIR).join(plan.id.as_str());
    let dest = pkg_root.join(ver);
    let old_ver = pkg_root.join("0.0.1-old");
    fs::create_dir_all(&dest).unwrap();
    fs::create_dir_all(&old_ver).unwrap();
    let bin = dest.join(inner.as_str());
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "#!/bin/sh\necho ok\n").unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o644)).unwrap();

    let fake_exe = dir.path().join("anclav-remote");
    fs::write(&fake_exe, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&fake_exe, fs::Permissions::from_mode(0o755)).unwrap();

    // Existing dest skips download, writes .anclav-launch-<cmd>, links wrapper, prunes old version.
    run_harness_installs_in(&home, &run_dir, &sys_bin, &fake_exe, std::slice::from_ref(&plan)).unwrap();
    assert!(!old_ver.exists(), "older version directory pruned");
    assert_eq!(fs::metadata(&bin).unwrap().permissions().mode() & 0o777, 0o755);

    let launch = dest.join(format!(".anclav-launch-{}", cmd_name.as_str()));
    let wrap = dest.join(format!(".anclav-wrap-{}", cmd_name.as_str()));
    let launch_body = fs::read_to_string(&launch).unwrap();
    assert!(launch_body.contains("--permission-mode auto"), "{launch_body}");
    let wrap_body = fs::read_to_string(&wrap).unwrap();
    assert!(wrap_body.contains("ANCLAV_DIRECT_SESSION_SOCK"), "{wrap_body}");
    assert!(
        wrap_body.contains(launch.to_string_lossy().as_ref()),
        "{wrap_body}"
    );

    // Daemon restart refreshes wrapper while preserving the inner launcher script.
    let run_b = dir.path().join("run-b");
    fs::create_dir_all(&run_b).unwrap();
    ensure_harness_wrappers_in(&home, &run_b, &sys_bin, &fake_exe);
    assert_eq!(fs::read_to_string(&launch).unwrap(), launch_body);
    let wrap_after = fs::read_to_string(&wrap).unwrap();
    assert!(
        wrap_after.contains(launch.to_string_lossy().as_ref()),
        "{wrap_after}"
    );

    // Tar-slip symlink escaping dest is refused.
    let outside = dir.path().join("outside");
    fs::write(&outside, "nope").unwrap();
    std::os::unix::fs::symlink(&outside, dest.join("escape")).unwrap();
    assert!(verify_command_target(&dest, "escape").is_err());

    // forget_home also unlinks /usr/local/bin symlinks pointing into DIRECT_HARNESS_DIR.
    let foreign = sys_bin.join("foreign");
    std::os::unix::fs::symlink("/usr/bin/env", &foreign).unwrap();
    crate::direct_forget::forget_home_with_system_bin(&home, &sys_bin).unwrap();
    assert!(fs::symlink_metadata(sys_bin.join(cmd_name.as_str())).is_err());
    assert!(fs::symlink_metadata(&foreign).is_ok());
}

fn elf_header(endian: u8, e_machine: u16) -> [u8; 20] {
    let mut hdr = [0u8; 20];
    hdr[..4].copy_from_slice(b"\x7fELF");
    hdr[4] = 2; // 64-bit
    hdr[5] = endian;
    hdr[18..20].copy_from_slice(&e_machine.to_le_bytes());
    hdr
}

#[test]
fn command_matches_host_arch_rejects_wrong_arch_elf_and_accepts_scripts() {
    let dir = tempfile::tempdir().unwrap();
    let x86_elf = dir.path().join("bin-x86_64");
    let arm_elf = dir.path().join("bin-aarch64");
    let be_elf = dir.path().join("bin-be");
    let short_elf = dir.path().join("bin-short");
    let script_dir = dir.path().join("script-only");
    fs::create_dir_all(&script_dir).unwrap();
    let script = script_dir.join("bin-script");
    let garbage = dir.path().join("bin-garbage");

    fs::write(&x86_elf, elf_header(1, 62)).unwrap();
    fs::write(&arm_elf, elf_header(1, 183)).unwrap();
    fs::write(&be_elf, elf_header(2, 62)).unwrap();
    fs::write(&short_elf, b"\x7fELF\x02\x01").unwrap();
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::write(&garbage, b"NOT_AN_ELF_OR_SCRIPT_AT_ALL").unwrap();

    // Cursor-like `#!` wrapper beside a bundled `node` ELF must fail when sibling ELF mismatches arch.
    let cursor_arm = dir.path().join("cursor-arm");
    fs::create_dir_all(&cursor_arm).unwrap();
    let cursor_script = cursor_arm.join("cursor-agent");
    fs::write(&cursor_script, "#!/bin/sh\nexec ./node\n").unwrap();
    fs::write(cursor_arm.join("node"), elf_header(1, 183)).unwrap();
    assert!(pkg::command_matches_arch(&cursor_script, "aarch64"));
    assert!(!pkg::command_matches_arch(&cursor_script, "x86_64"));

    assert!(pkg::command_matches_arch(&x86_elf, "x86_64"));
    assert!(!pkg::command_matches_arch(&x86_elf, "aarch64"));
    assert!(pkg::command_matches_arch(&arm_elf, "aarch64"));
    assert!(!pkg::command_matches_arch(&arm_elf, "x86_64"));

    assert!(pkg::command_matches_arch(&script, "x86_64"));
    assert!(pkg::command_matches_arch(&script, "aarch64"));
    assert!(pkg::command_matches_host_arch(&script));

    assert!(!pkg::command_matches_arch(&be_elf, "x86_64"));
    assert!(!pkg::command_matches_arch(&short_elf, "x86_64"));
    assert!(!pkg::command_matches_arch(&garbage, "x86_64"));
    assert!(!pkg::command_matches_arch(&dir.path().join("missing"), "x86_64"));

    assert_eq!(
        pkg::command_matches_host_arch(&x86_elf),
        std::env::consts::ARCH == "x86_64"
    );
    assert_eq!(
        pkg::command_matches_host_arch(&arm_elf),
        std::env::consts::ARCH == "aarch64"
    );
}
