use std::io::{BufRead, Cursor, ErrorKind, Read};
use std::path::{Path, PathBuf};

use anclav_domain::FolderGuard;
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde_json::{Value, json};

use super::handlers_system::{check_allowed_project_dir, validate_project_path_input};
use super::protocol::{
    ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE, MAX_MCP_LINE_BYTES,
    sanitize_text,
};
use super::tests::{call, call_tool, enable_mcp};
use super::{DISABLED_MSG, handle_line, serve_io};
use crate::ctx::Ctx;

/// A `BufRead` test double that injects `Interrupted` once, then yields a fatal
/// I/O error so we verify `serve_io` retries `EINTR` and terminates on real errors.
struct FailingBufReader {
    interrupted_once: bool,
    emitted_ping: bool,
    ping_bytes: &'static [u8],
}

impl Read for FailingBufReader {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(ErrorKind::BrokenPipe, "broken pipe"))
    }
}

impl BufRead for FailingBufReader {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if !self.interrupted_once {
            self.interrupted_once = true;
            return Err(std::io::Error::new(ErrorKind::Interrupted, "eintr"));
        }
        if !self.emitted_ping {
            return Ok(self.ping_bytes);
        }
        Err(std::io::Error::new(ErrorKind::BrokenPipe, "stdin broken"))
    }

    fn consume(&mut self, amt: usize) {
        if amt >= self.ping_bytes.len() {
            self.emitted_ping = true;
        }
    }
}

#[test]
fn security_surface_jsonrpc_errors_and_oversized_line() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());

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

    assert_eq!(
        handle_line(&ctx, "{not-json").unwrap()["error"]["code"],
        ERR_PARSE
    );
    assert_eq!(
        call(&ctx, &json!({"jsonrpc": "2.0", "id": 1, "method": "nope/foo"}))["error"]["code"],
        ERR_METHOD_NOT_FOUND
    );
    assert_eq!(
        call(
            &ctx,
            &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "rm_all"}})
        )["error"]["code"],
        ERR_INVALID_PARAMS
    );
    assert_eq!(
        call(
            &ctx,
            &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": "bad"})
        )["error"]["code"],
        ERR_INVALID_PARAMS
    );

    let mut input = vec![b'a'; MAX_MCP_LINE_BYTES + 128];
    input.push(b'\n');
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#);
    input.push(b'\n');

    let mut out = Vec::new();
    serve_io(&ctx, Cursor::new(input), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "expected error + recovered ping: {text}");
    assert_eq!(
        serde_json::from_str::<Value>(lines[0]).unwrap()["error"]["code"],
        ERR_INVALID_REQUEST
    );
    let r1: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(r1["id"], 9);
    assert_eq!(r1["result"], json!({}));
}

#[test]
fn serve_io_recovers_from_invalid_utf8_and_terminates_on_io_error() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Ctx::for_tests(dir.path());

    // Invalid UTF-8 line yields -32700 parse error and stream recovers for next request.
    let mut input = vec![0xff, 0xfe, b'\n'];
    input.extend_from_slice(br#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
    input.push(b'\n');
    let mut out = Vec::new();
    serve_io(&ctx, Cursor::new(input), &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(
        serde_json::from_str::<Value>(lines[0]).unwrap()["error"]["code"],
        ERR_PARSE
    );
    assert_eq!(serde_json::from_str::<Value>(lines[1]).unwrap()["id"], 7);

    // Interrupted is retried cleanly; genuine reader I/O error propagates and exits.
    let reader = FailingBufReader {
        interrupted_once: false,
        emitted_ping: false,
        ping_bytes: br#"{"jsonrpc":"2.0","id":11,"method":"ping"}
"#,
    };
    let mut err_out = Vec::new();
    let err = serve_io(&ctx, reader, &mut err_out).unwrap_err();
    assert!(err.to_string().contains("stdin broken"), "{err}");
    let out_text = String::from_utf8(err_out).unwrap();
    assert!(out_text.contains("\"id\":11"), "{out_text}");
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
