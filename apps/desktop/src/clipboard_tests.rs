use super::*;

#[test]
fn ephemeral_clear_guard_requires_matching_generation_and_digest() {
    let secret = "cookie-secret-json";
    let digest = sha256_hex(secret.as_bytes());
    assert!(should_clear(5, 5, Some(secret), &digest));
    assert!(!should_clear(6, 5, Some(secret), &digest));
    assert!(!should_clear(5, 5, Some("user copied something else"), &digest));
    assert!(!should_clear(5, 5, None, &digest));
}

#[test]
fn clear_last_ephemeral_respects_digest_and_generation() {
    let secret = "vault-secret-pw";
    let digest = sha256_hex(secret.as_bytes());
    let state = Mutex::new(ClipboardState {
        generation: 3,
        last_ephemeral: Some((3, digest.clone())),
    });
    let mut cleared = false;
    assert!(clear_last_ephemeral(
        &state,
        || {
            assert!(
                state.try_lock().is_ok(),
                "mutex must not be held during clipboard read"
            );
            Some(Zeroizing::new(secret.to_owned()))
        },
        || {
            assert!(
                state.try_lock().is_ok(),
                "mutex must not be held during clipboard clear"
            );
            cleared = true;
        },
    ));
    assert!(cleared);
    let inner = state.lock().unwrap();
    assert_eq!(inner.generation, 4);
    assert!(inner.last_ephemeral.is_none());
    drop(inner);

    // User replaced clipboard before panic lock -> must NOT wipe user's clipboard.
    let state2 = Mutex::new(ClipboardState {
        generation: 7,
        last_ephemeral: Some((7, digest)),
    });
    let mut cleared2 = false;
    assert!(!clear_last_ephemeral(
        &state2,
        || Some(Zeroizing::new("other user text".to_owned())),
        || cleared2 = true,
    ));
    assert!(!cleared2);
    assert!(state2.lock().unwrap().last_ephemeral.is_none());
}

#[test]
fn clear_if_matching_aborts_when_generation_advances_during_read() {
    let secret = "racing-secret";
    let digest = sha256_hex(secret.as_bytes());
    let state = Mutex::new(ClipboardState {
        generation: 10,
        last_ephemeral: Some((10, digest.clone())),
    });
    let mut cleared = false;
    assert!(!clear_if_matching(
        &state,
        10,
        &digest,
        || {
            // Simulate a concurrent clipboard write completing while `read_zeroizing` ran.
            let mut locked = state.lock().unwrap();
            locked.generation = 11;
            locked.last_ephemeral = None;
            Some(Zeroizing::new(secret.to_owned()))
        },
        || cleared = true,
    ));
    assert!(!cleared);
}

#[test]
fn linux_backend_commands_respect_wayland_and_x11_env() {
    let names = |wayland: bool, display: bool, op: ClipboardOp| -> Vec<&str> {
        linux_backend_commands(wayland, display, op)
            .into_iter()
            .map(|(cmd, _)| cmd)
            .collect()
    };

    assert_eq!(
        names(true, true, ClipboardOp::Read),
        vec!["wl-paste", "xclip", "xsel"]
    );
    assert_eq!(names(true, false, ClipboardOp::Read), vec!["wl-paste"]);
    assert_eq!(names(false, true, ClipboardOp::Read), vec!["xclip", "xsel"]);
    assert_eq!(
        names(false, false, ClipboardOp::Read),
        vec!["wl-paste", "xclip", "xsel"]
    );

    assert_eq!(
        names(true, true, ClipboardOp::Write),
        vec!["wl-copy", "xclip", "xsel"]
    );
    assert_eq!(names(true, false, ClipboardOp::Write), vec!["wl-copy"]);
    assert_eq!(names(false, true, ClipboardOp::Write), vec!["xclip", "xsel"]);
    assert_eq!(
        names(false, false, ClipboardOp::Write),
        vec!["wl-copy", "xclip", "xsel"]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn ephemeral_pasteboard_item_marks_concealed_and_transient_types() {
    objc2::rc::autoreleasepool(|_| {
        let item = build_ephemeral_pasteboard_item("ephemeral-secret");
        let types: Vec<String> = item.types().iter().map(|s| s.to_string()).collect();
        assert!(types.iter().any(|t| t == PASTEBOARD_UTF8_TYPE), "{types:?}");
        assert!(types.iter().any(|t| t == PASTEBOARD_CONCEALED_TYPE), "{types:?}");
        assert!(types.iter().any(|t| t == PASTEBOARD_TRANSIENT_TYPE), "{types:?}");
    });
}

#[test]
fn clipboard_write_rejects_payloads_over_limit() {
    let exact = "a".repeat(CLIPBOARD_WRITE_MAX);
    assert!(check_write_len(&exact).is_ok());

    let over = "a".repeat(CLIPBOARD_WRITE_MAX + 1);
    let err = check_write_len(&over).unwrap_err();
    assert_eq!(err.code, Code::Clipboard);
}
