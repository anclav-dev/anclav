use super::*;

#[test]
fn state_reports_not_installed_when_deps_are_missing() {
    let dir = tempfile::tempdir().unwrap();
    let mut browser = DirectBrowser::new(dir.path().join("home"), dir.path().join("run"));
    let state = browser.state();
    assert!(
        matches!(state, BrowserState::Failed { why: BrowserFault::NotInstalled, ref error } if !error.is_empty()),
        "expected NotInstalled failure, got {state:?}"
    );
}

#[test]
fn state_clears_not_installed_once_deps_exist_and_keeps_runtime_errors() {
    let dir = tempfile::tempdir().unwrap();
    let mut browser = DirectBrowser::new(dir.path().join("home"), dir.path().join("run"));
    browser.last_error = Some(("missing deps".into(), BrowserFault::NotInstalled));
    browser.deps.record(None);
    assert_eq!(browser.state(), BrowserState::Stopped);
    assert!(browser.last_error.is_none());

    browser.last_error = Some(("start camoufox: boom".into(), BrowserFault::Failed));
    assert_eq!(
        browser.state(),
        BrowserState::Failed {
            error: "start camoufox: boom".into(),
            why: BrowserFault::Failed,
        }
    );
}

#[test]
fn fox_command_removes_content_sandbox_disable_var() {
    let cmd = build_fox_command(
        Jail::Unshare,
        Path::new("camoufox"),
        1,
        Path::new("/tmp/a"),
        Path::new("/tmp/p"),
    );
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "MOZ_DISABLE_CONTENT_SANDBOX" && v.is_none())
    );
}

fn reap_case(run_dir: &Path, log: Option<&str>, fox_sh: &str, xvnc_sh: &str) -> BrowserState {
    let sh = |s: &str| {
        Command::new("sh")
            .args(["-c", s])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    if let Some(body) = log {
        fs::write(run_dir.join("browser.log"), body).unwrap();
    }
    let mut browser = DirectBrowser::new(run_dir.with_file_name("home"), run_dir.to_path_buf());
    browser.deps.record(None);
    browser.running = Some(RunningBrowser {
        jail: Jail::Unshare,
        display: 1,
        xauth: run_dir.join(".Xauthority"),
        xvnc: sh(xvnc_sh),
        wm: None,
        fox: sh(fox_sh),
    });
    for _ in 0..40 {
        let state = browser.state();
        if !matches!(state, BrowserState::Running { .. }) {
            return state;
        }
        thread::sleep(Duration::from_millis(25));
    }
    browser.state()
}

#[test]
fn reap_if_exited_reports_crash_with_log_and_clears_on_clean_exit() {
    let dir = tempfile::tempdir().unwrap();
    let run = dir.path().join("run");
    fs::create_dir_all(&run).unwrap();

    let fox_crash = reap_case(&run, Some("missing libatomic.so.1\n"), "exit 127", "sleep 30");
    assert!(matches!(
        fox_crash,
        BrowserState::Failed { why: BrowserFault::Failed, ref error }
            if error.contains("camoufox exited unexpectedly") && error.contains("missing libatomic.so.1")
    ));

    let xvnc_crash = reap_case(&run, Some("Xvnc fatal error\n"), "sleep 30", "exit 1");
    assert!(matches!(
        xvnc_crash,
        BrowserState::Failed { why: BrowserFault::Failed, ref error }
            if error.contains("Xvnc exited unexpectedly") && error.contains("Xvnc fatal error")
    ));

    assert_eq!(reap_case(&run, None, "exit 0", "sleep 30"), BrowserState::Stopped);
}
