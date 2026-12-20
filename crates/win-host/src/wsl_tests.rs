use super::*;
use crate::ENGINE_DISTRO;

#[test]
fn cli_shim_spec_with_env_validates_keys_and_inserts_env_terminator() {
    let ok = cli_shim_spec_with_env(
        ENGINE_DISTRO,
        ["start", "--help"],
        &[("ANCLAV_VAULT_KEY_SOCK", "/run/v.sock")],
    )
    .expect("valid env");
    assert_eq!(
        ok.args,
        [
            "-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", "/usr/bin/env", "--",
            "ANCLAV_VAULT_KEY_SOCK=/run/v.sock", ENGINE_CLI_PATH, "start", "--help",
        ]
        .map(OsString::from)
    );
    for bad_key in ["", "-i", "--ignore-environment", "BAD=KEY", "BAD KEY", "A-B", "A.B"] {
        assert_eq!(cli_shim_spec_with_env(ENGINE_DISTRO, ["mcp"], &[(bad_key, "1")]), Err(InvalidDistroName));
    }
    assert_eq!(cli_shim_spec_with_env(ENGINE_DISTRO, ["mcp"], &[("GOOD_KEY", "bad\0val")]), Err(InvalidDistroName));
}

#[test]
fn daemon_stdio_spec_with_env_validates_env_and_clears_wslenv() {
    let env = [
        ("ANCLAV_WIN_HOME_WSL", "/mnt/c/Users/dev"),
        ("ANCLAV_WIN_SERVER_PARTS_WSL", "/mnt/c/Program Files/anclav/server-parts"),
    ];
    let spec = daemon_stdio_spec_with_env(ENGINE_DISTRO, &env).expect("valid daemon env");
    assert!(spec.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        spec.args,
        [
            "-d", ENGINE_DISTRO, "-u", ENGINE_USER, "--", "/usr/bin/env", "--",
            "ANCLAV_WIN_HOME_WSL=/mnt/c/Users/dev",
            "ANCLAV_WIN_SERVER_PARTS_WSL=/mnt/c/Program Files/anclav/server-parts",
            ENGINE_DAEMON_PATH, "--stdio",
        ]
        .map(OsString::from)
    );
    assert_eq!(daemon_stdio_spec_with_env(ENGINE_DISTRO, &[("-u", "1")]), Err(InvalidDistroName));
    assert_eq!(daemon_stdio_spec_with_env(ENGINE_DISTRO, &[("A", "x\0y")]), Err(InvalidDistroName));
}

#[test]
fn probe_spec_uses_exec_stdin_and_emits_bundle_sha_marker() {
    let spec = probe_spec(ENGINE_DISTRO).expect("probe spec");
    assert_eq!(
        spec.args,
        ["-d", ENGINE_DISTRO, "-u", ENGINE_USER, "-e", "/bin/sh", "-eu", "-s"].map(OsString::from)
    );
    let script = std::str::from_utf8(spec.stdin.as_deref().expect("probe stdin")).expect("utf-8");
    assert!(script.ends_with('\n') && !script.contains('\r'), "probe script must be LF-only");
    assert!(
        script.contains("BUNDLE_SHA=$(cat /usr/lib/anclav/.bundle_sha256 2>/dev/null || echo none)"),
        "PROBE_SCRIPT must emit BUNDLE_SHA: {script}"
    );
}

#[test]
fn sync_engine_binaries_spec_validates_inputs_and_passes_positional_args() {
    let sha = "0123456789abcdef".repeat(4);
    let tar = "/mnt/c/Program Files/anclav/anclav-engine-linux-x86_64.tar.gz";
    let spec = sync_engine_binaries_spec(ENGINE_DISTRO, tar, &sha).expect("valid sync spec");

    assert!(spec.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        spec.args,
        ["-d", ENGINE_DISTRO, "-u", "root", "-e", "/bin/sh", "-eu", "-s", "--", tar, &sha]
            .map(OsString::from)
    );
    let script = std::str::from_utf8(spec.stdin.as_deref().expect("sync stdin")).expect("utf-8");
    assert!(script.ends_with('\n') && !script.contains('\r'), "sync script must be LF-only");
    assert!(script.starts_with("set -eu\numask 022\n"));
    let guard_idx = script
        .find("case \"$TMP\" in /usr/lib/.anclav-sync.??????)")
        .expect("missing $TMP guard");
    let trap_idx = script.find("trap ").expect("missing trap");
    assert!(guard_idx < trap_idx, "$TMP guard must precede trap");
    assert!(script.contains("HUP INT TERM"));
    assert!(script.contains("tar --force-local -tzf \"$1\""));
    assert!(script.contains("tar --force-local -xzf \"$1\" -C \"$TMP\" --no-same-owner \"$MEMBER\""));
    assert!(!script.contains("rm -rf \"$TMP/usr\""), "must never rm -rf $TMP/usr");
    assert!(script.contains("[ -L \"$p\" ] || [ ! -f \"$p\" ] || [ ! -x \"$p\" ]"));
    assert!(script.contains("libkrun.so.1"));
    assert!(script.contains("chown -Rh 0:0 \"$TMP/usr/lib/anclav\""));
    assert!(script.contains("mv -fT -- \"$f\" \"/usr/lib/anclav/${f##*/}\""));
    assert!(script.contains("/sbin/ldconfig"));
    assert!(script.contains("\"$TMP/.bundle_sha256.tmp\""));
    assert!(!script.contains("/home/anclav"), "sync script must never touch /home/anclav");
    assert!(!script.contains(tar), "tar path must not be shell-interpolated");
    assert!(!script.contains(&sha), "sha256 must not be shell-interpolated");

    // Rejects invalid distro names.
    assert_eq!(sync_engine_binaries_spec("-bad", tar, &sha), Err(InvalidDistroName));
    // Rejects non-/mnt/ paths, empty paths, bare /mnt/, and NUL bytes.
    for bad_tar in ["", "/mnt/", "/tmp/rootfs.tar.gz", r"C:\rootfs.tar.gz", "/mnt/c/a\0b.tar.gz"] {
        assert_eq!(
            sync_engine_binaries_spec(ENGINE_DISTRO, bad_tar, &sha),
            Err(InvalidDistroName),
            "must reject tar path: {bad_tar:?}"
        );
    }
    // Rejects invalid SHA-256 hex digests (length, uppercase, non-hex, NUL).
    let upper = sha.to_ascii_uppercase();
    let short = &sha[..63];
    let long = format!("{sha}a");
    let non_hex = format!("{}g", &sha[..63]);
    for bad_sha in ["", short, &long, &upper, &non_hex, "none"] {
        assert_eq!(
            sync_engine_binaries_spec(ENGINE_DISTRO, tar, bad_sha),
            Err(InvalidDistroName),
            "must reject sha256: {bad_sha:?}"
        );
    }
}

#[test]
fn stamp_bundle_sha256_spec_validates_inputs_and_passes_positional_arg() {
    let sha = "fedcba9876543210".repeat(4);
    let spec = stamp_bundle_sha256_spec(ENGINE_DISTRO, &sha).expect("valid stamp spec");

    assert!(spec.cleared_env.contains(&OsString::from("WSLENV")));
    assert_eq!(
        spec.args,
        ["-d", ENGINE_DISTRO, "-u", "root", "-e", "/bin/sh", "-eu", "-s", "--", &sha]
            .map(OsString::from)
    );
    let script = std::str::from_utf8(spec.stdin.as_deref().expect("stamp stdin")).expect("utf-8");
    assert!(script.ends_with('\n') && !script.contains('\r'), "stamp script must be LF-only");
    assert!(script.starts_with("set -eu\numask 022\n"));
    let guard_idx = script
        .find("case \"$TMP\" in /usr/lib/anclav/.bundle_sha256.??????)")
        .expect("missing $TMP guard");
    let trap_idx = script.find("trap ").expect("missing trap");
    assert!(guard_idx < trap_idx, "$TMP guard must precede trap");
    assert!(script.contains("HUP INT TERM"));
    assert!(script.contains("chmod 0644 \"$TMP\""));
    assert!(script.contains("chown 0:0 \"$TMP\""));
    assert!(script.contains("mv -f \"$TMP\" /usr/lib/anclav/.bundle_sha256"));
    assert!(!script.contains(&sha), "sha256 must not be shell-interpolated");
    assert!(!script.contains("tar "), "stamp script must not invoke tar");

    assert_eq!(stamp_bundle_sha256_spec("-bad", &sha), Err(InvalidDistroName));
    let upper = sha.to_ascii_uppercase();
    for bad_sha in ["", &sha[..63], &upper, "none"] {
        assert_eq!(stamp_bundle_sha256_spec(ENGINE_DISTRO, bad_sha), Err(InvalidDistroName));
    }
}

#[cfg(unix)]
#[test]
fn wsl_stdin_scripts_pass_posix_sh_syntax_check() {
    for (name, script) in [
        ("PROBE_SCRIPT", PROBE_SCRIPT),
        ("SYNC_ENGINE_SCRIPT", SYNC_ENGINE_SCRIPT),
        ("STAMP_BUNDLE_SHA_SCRIPT", STAMP_BUNDLE_SHA_SCRIPT),
    ] {
        let status = std::process::Command::new("/bin/sh")
            .args(["-n", "-c", script])
            .status()
            .expect("run sh -n");
        assert!(status.success(), "{name} has shell syntax error");
    }
}

#[tokio::test]
async fn bridge_handshake_times_out_when_peer_stalls() {
    let (_peer_a, client_read) = tokio::io::duplex(256);
    let (client_write, _peer_b) = tokio::io::duplex(256);
    let hello = HelloReq { protocol: anclav_win_bridge::PROTOCOL_VERSION, host_version: "0.0.0-test".into(), vault_key: None };
    let err = connect_bridge_with_timeout(client_read, client_write, hello, None, Duration::from_millis(25))
        .await
        .expect_err("stalled handshake must time out");
    assert!(matches!(err, WslLaunchError::HandshakeTimeout(_)), "unexpected error: {err}");
}
