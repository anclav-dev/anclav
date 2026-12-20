use std::path::{Path, PathBuf};

use anclav_domain::FolderGuard;
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::json;

use super::DISABLED_MSG;
use super::handlers_system::{check_allowed_project_dir, validate_project_path_input};
use super::payload::sanitize_text;
use super::tests::{call_tool, enable_mcp};
use crate::ctx::Ctx;

#[test]
fn tool_schemas_offer_no_secrets_and_no_destructive_actions() {
    let schema = serde_json::to_string(&super::tools::definitions())
        .unwrap()
        .to_ascii_lowercase();
    for forbidden in [
        "cookie",
        "login",
        "password",
        "private_key",
        "api_key",
        "secret",
        "reveal",
        "delete",
        "\"rm\"",
        "remove",
        "uninstall",
        "transfer",
    ] {
        assert!(
            !schema.contains(forbidden),
            "forbidden term '{forbidden}' found in MCP tool schema"
        );
    }
}

#[test]
fn disabling_mcp_mid_session_immediately_refuses_calls() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);

    let (ok, is_err) = call_tool(&ctx, 1, "system", &json!({ "action": "status" }));
    assert!(!is_err, "{ok}");

    ctx.settings.update(|s| s.mcp_enabled = false).unwrap();

    let (msg, is_err) = call_tool(&ctx, 2, "system", &json!({ "action": "status" }));
    assert!(is_err);
    assert_eq!(msg.as_str().unwrap(), DISABLED_MSG);
}

#[test]
fn project_add_rejects_relative_nul_system_sensitive_home_and_anclav_home() {
    let data = "/Users/tester/Library/Application Support/Anclav";
    let guard = FolderGuard {
        home: PathBuf::from("/Users/tester"),
        data_dir: PathBuf::from(data),
        personal: Vec::new(),
        extra_forbidden: Vec::new(),
    };

    for bad_input in [
        "",
        "   ",
        ".",
        "..",
        "../..",
        "relative/path",
        "/Users/tester/bad\0dir",
    ] {
        assert!(
            validate_project_path_input(bad_input).is_err(),
            "expected invalid input rejected: {bad_input:?}"
        );
    }

    for refused in [
        "/",
        "/etc",
        "/private/etc",
        "/System",
        "/Library",
        "/var",
        "/private/var",
        "/usr",
        "/bin",
        "/sbin",
        "/dev",
        "/proc",
        "/sys",
        "/root",
        "/Users/tester",
        "/Users/tester/.ssh",
        "/Users/tester/.SSH",
        "/Users/tester/.gnupg",
        "/Users/tester/Library",
        "/Users/tester/library",
        "/Users/tester/Library/Keychains",
        "/Volumes/External/repo",
        "/Applications/Xcode.app",
        "/opt/homebrew",
        "/Users/tester/Desktop",
        "/Users/tester/Desktop/project",
        "/Users/tester/Documents/notes",
        "/Users/tester/Downloads/drop",
        "/Users/tester/Pictures/photos",
        "/Users/tester/Movies/video",
        "/Users/tester/Music/audio",
        data,
    ] {
        assert!(
            check_allowed_project_dir(Path::new(refused), &guard).is_err(),
            "expected sensitive path refused: {refused}"
        );
    }

    assert!(check_allowed_project_dir(Path::new("/Users/tester/Code/my-app"), &guard).is_ok());

    // End-to-end tool call rejects relative paths and /etc cleanly.
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let p = ctx
        .profile_service()
        .create("Proj Box", &mut StdRng::seed_from_u64(19))
        .unwrap();
    for bad in [".", "../..", "/etc", "/Users/tester/bad\0dir"] {
        let (_, is_err) = call_tool(
            &ctx,
            1,
            "modules",
            &json!({ "action": "project_add", "id": p.id.as_str(), "path": bad }),
        );
        assert!(is_err, "project_add should reject {bad:?}");
    }
}

#[test]
fn sanitize_text_strips_bidi_isolates_arabic_letter_mark_and_bom() {
    let dirty = "\u{feff}ok\u{061c}\u{2066}hidden\u{2067}\u{2068}\u{2069}\u{202e}end";
    let clean = sanitize_text(dirty);
    for ch in [
        '\u{feff}', '\u{061c}', '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}', '\u{202e}',
    ] {
        assert!(
            !clean.contains(ch),
            "character U+{:04X} leaked in {clean:?}",
            ch as u32
        );
    }
    assert!(clean.contains("ok") && clean.contains("hidden") && clean.contains("end"));
}

#[test]
fn mcp_never_weakens_a_profiles_network_or_device_identity() {
    use anclav_domain::{Exit, ExitPin, PublicExit, TorConfig};
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());
    enable_mcp(&ctx);
    let svc = ctx.profile_service();
    let p = svc.create("Private", &mut StdRng::seed_from_u64(91)).unwrap();
    let pid = p.id.as_str().to_owned();
    svc.set_exit(&p.id, &Exit::Tor(TorConfig::default())).unwrap();
    let set_exit = |n: u64, exit: &str| {
        call_tool(
            &ctx,
            n,
            "network",
            &json!({ "action": "set_exit", "id": pid, "exit": exit }),
        )
    };

    // Never onto this computer's own address.
    let (err, is_err) = set_exit(1, "system");
    assert!(is_err && err.as_str().unwrap().contains("own address"), "{err}");
    assert!(matches!(svc.get(&p.id).unwrap().exit, PublicExit::Tor(_)));

    // A pinned exit stays as the person pinned it, and so does its pin.
    let pin = ExitPin::Ip {
        expected: Some("203.0.113.7".into()),
    };
    svc.set_exit_pin(&p.id, pin.clone()).unwrap();
    for (n, exit) in [(2, "none"), (3, "system")] {
        let (err, is_err) = set_exit(n, exit);
        assert!(is_err, "{exit}: {err}");
    }
    let (err, _) = set_exit(4, "none");
    assert!(err.as_str().unwrap().contains("pinned"), "{err}");
    let now = svc.get(&p.id).unwrap();
    assert!(matches!(now.exit, PublicExit::Tor(_)));
    assert_eq!(now.exit_pin, pin);
    let (same, is_err) = set_exit(5, "tor");
    assert!(!is_err, "setting the exit it has changes nothing: {same}");

    // The device identity is never turned off, and nothing else of the call is done.
    svc.set_persona_enabled(&p.id, true).unwrap();
    let before = svc.get(&p.id).unwrap();
    let (err, is_err) = call_tool(
        &ctx,
        6,
        "modules",
        &json!({ "action": "set_modules", "id": pid, "persona": false, "agents": !before.agents_enabled }),
    );
    assert!(
        is_err && err.as_str().unwrap().contains("never turned off"),
        "{err}"
    );
    let after = svc.get(&p.id).unwrap();
    assert!(after.persona_enabled);
    assert_eq!(after.agents_enabled, before.agents_enabled);

    // A profile the person already put on `system` keeps it.
    let plain = svc.create("Plain", &mut StdRng::seed_from_u64(92)).unwrap();
    svc.set_exit(&plain.id, &Exit::System).unwrap();
    let (ok, is_err) = call_tool(
        &ctx,
        7,
        "network",
        &json!({ "action": "set_exit", "id": plain.id.as_str(), "exit": "system" }),
    );
    assert!(!is_err, "{ok}");
}
