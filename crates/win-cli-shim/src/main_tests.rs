use super::*;

#[test]
fn native_host_invocation_detection_handles_unicode_and_rejects_other_names() {
    let base = std::path::PathBuf::from("C:").join("Users");
    for yes in [
        base.join("dev").join("anclav-native-host.exe"),
        base.join("dev").join("ANCLAV-NATIVE-HOST.EXE"),
        base.join("Иван Петров")
            .join("AppData")
            .join("Local")
            .join("anclav")
            .join("native-host")
            .join("anclav-native-host.exe"),
        base.join("山田&%1").join("Anclav-Native-Host.exe"),
        std::path::PathBuf::from("/usr/local/bin/anclav-native-host"),
    ] {
        assert!(is_native_host_invoked_as(&yes), "expected true for {yes:?}");
    }
    for no in [
        base.join("dev").join("anclav.exe"),
        base.join("dev").join("anclav-native-host-extra.exe"),
        base.join("dev").join("my-anclav-native-host.exe"),
        base.join("dev").join("anclav-desktop.exe"),
        std::path::PathBuf::new(),
    ] {
        assert!(!is_native_host_invoked_as(&no), "expected false for {no:?}");
    }
    #[cfg(windows)]
    {
        assert!(is_native_host_invoked_as(Path::new(
            r"C:\Users\Иван\AppData\Local\anclav\native-host\anclav-native-host.exe"
        )));
        assert!(is_native_host_invoked_as(Path::new(
            r"C:\Users\山田\anclav\ANCLAV-NATIVE-HOST.EXE"
        )));
        assert!(!is_native_host_invoked_as(Path::new(
            r"C:\Program Files\anclav\anclav.exe"
        )));
    }
}

#[test]
fn metadata_only_skips_vault_key_helper() {
    let os = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
    assert!(is_metadata_only(&[]));
    for flag in ["--help", "-h", "--version", "-V", "help"] {
        assert!(is_metadata_only(&os(&[flag])), "{flag}");
    }
    for yes in [&["help", "start"][..], &["start", "--help"], &["mcp", "-h"]] {
        assert!(is_metadata_only(&os(yes)), "{yes:?}");
    }
    for no in [
        &["start"][..],
        &["mcp"],
        &["ssh", "dev"],
        &["ssh", "dev", "--", "ls", "--help"],
    ] {
        assert!(!is_metadata_only(&os(no)), "{no:?}");
    }
}

#[test]
fn parse_ready_line_validates_socket_path() {
    assert_eq!(
        parse_ready_line("R /home/anclav/.local/share/anclav/run/vault-key-cli-42.sock\n")
            .as_deref(),
        Some("/home/anclav/.local/share/anclav/run/vault-key-cli-42.sock")
    );
    assert_eq!(
        parse_ready_line("R /run/anclav/vault-key-cli-7.sock\r\n").as_deref(),
        Some("/run/anclav/vault-key-cli-7.sock")
    );
    for bad in [
        "R",
        "R ",
        "R relative.sock\n",
        "R /run/../etc/passwd\n",
        "X /run/ok.sock\n",
    ] {
        assert_eq!(parse_ready_line(bad), None, "{bad:?}");
    }
}

#[test]
fn win_path_env_translates_and_forwards_all_three_in_spec() {
    let pairs = collect_win_path_env(|k| match k {
        "USERPROFILE" => Some(r"  C:\Users\dev  ".into()),
        "APPDATA" => Some(r"D:\Users\dev\AppData\Roaming".into()),
        "LOCALAPPDATA" => Some(r"C:\Users\dev\AppData\Local".into()),
        _ => None,
    });
    assert_eq!(pairs.len(), 3);
    assert_eq!(win_path_to_wsl(""), None);
    assert_eq!(win_path_to_wsl(r"\\server\share"), None);
    let refs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let spec = cli_shim_spec_with_env(ENGINE_DISTRO, ["proxy", "--profile", "p1"], &refs)
        .expect("spec");
    for expected in [
        "ANCLAV_WIN_HOME_WSL=/mnt/c/Users/dev",
        "ANCLAV_WIN_APPDATA_WSL=/mnt/d/Users/dev/AppData/Roaming",
        "ANCLAV_WIN_LOCALAPPDATA_WSL=/mnt/c/Users/dev/AppData/Local",
    ] {
        assert!(spec.args.contains(&OsString::from(expected)), "missing {expected}");
    }
}

#[test]
fn panic_lock_detection_refuses_existing_sentinel_and_invalid_win_paths() {
    let p = std::env::temp_dir().join(format!("anclav-shim-prelock-{}.locked", std::process::id()));
    let _ = fs::remove_file(&p);
    assert!(!is_panic_locked(None) && !is_panic_locked(Some(&p)));
    fs::write(&p, b"locked").expect("write sentinel");
    assert!(is_panic_locked(Some(&p)) && PANIC_LOCK_ERR.contains("Panic Lock"));
    let _ = fs::remove_file(&p);
    #[cfg(windows)]
    for bad in [
        r"\\attacker.example\share\vault.locked",
        r"\\.\pipe\vault.locked",
        r"relative\vault.locked",
    ] {
        assert!(is_panic_locked(Some(Path::new(bad))), "must fail closed on {bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn wait_child_watching_lock_terminates_child_on_sentinel() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    struct RemoveOnDrop(std::path::PathBuf);
    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let sentinel =
        std::env::temp_dir().join(format!("anclav-shim-lock-{}.locked", std::process::id()));
    let _ = fs::remove_file(&sentinel);
    let _cleanup = RemoveOnDrop(sentinel.clone());
    let child = std::process::Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .expect("sleep");
    let bg = sentinel.clone();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        let _ = fs::write(&bg, b"locked");
    });
    let fired = AtomicBool::new(false);
    let started = Instant::now();
    let res = wait_child_watching_lock(child, &sentinel, || fired.store(true, Ordering::SeqCst))
        .expect("watch loop");
    let _ = writer.join();
    assert!(
        res.is_none()
            && fired.load(Ordering::SeqCst)
            && started.elapsed() < Duration::from_secs(5)
    );
}
