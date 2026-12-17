use std::fs;
use std::path::Path;
use std::process::Command;

use anclav_store_fs::native_host::browser_app;

use super::*;

const FIREFOX_PAGE: &str = "about:debugging#/runtime/this-firefox";

fn args(cmd: &Command) -> Vec<String> {
    cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect()
}

/// A bundle folder (macOS) or program file (Linux) named `name` under `dir`.
fn install(dir: &Path, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    if cfg!(target_os = "macos") {
        fs::create_dir_all(path.join("Contents/Resources")).unwrap();
    } else {
        fs::write(&path, "").unwrap();
    }
    path
}

#[test]
fn the_answer_says_how_far_the_browser_opened() {
    assert_eq!(serde_json::to_value(Opened::Page).unwrap(), "page");
    assert_eq!(serde_json::to_value(Opened::Browser).unwrap(), "browser");
}

#[test]
fn a_firefox_family_page_reaches_the_browser_with_its_hash_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    for id in ["firefox", "librewolf", "firefox-dev", "zen"] {
        let app = browser_app(id).unwrap();
        assert_eq!(app.page, FIREFOX_PAGE);
        let installed = install(tmp.path(), id);
        let (cmd, opened) = command(way(app, &installed), app, &installed);
        assert_eq!(opened, Opened::Page, "{id}");
        let got = args(&cmd);
        // The page is its own argument, byte for byte: no `%23`, no shell.
        assert_eq!(got.last().map(String::as_str), Some(FIREFOX_PAGE), "{id}");
        assert!(got.iter().all(|a| !a.contains("%23")), "{id}");
        if cfg!(target_os = "macos") {
            assert_eq!(cmd.get_program(), "/usr/bin/osascript");
            let n = got.len();
            assert_eq!(got[n - 2], installed.to_string_lossy(), "{id}");
            // The script is fixed text: neither the page nor the path is in it.
            let script: Vec<&str> = got[..n - 2].iter().map(String::as_str).collect();
            let lines: Vec<&str> = script.iter().copied().filter(|a| *a != "-e").collect();
            assert_eq!(script.len(), lines.len() * 2);
            #[cfg(target_os = "macos")]
            assert_eq!(lines, LOCATION_SCRIPT);
        } else {
            assert_eq!(cmd.get_program(), installed.as_os_str());
            assert_eq!(got, [FIREFOX_PAGE]);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn tor_browser_is_told_the_page_the_same_way() {
    let tmp = tempfile::tempdir().unwrap();
    let app = browser_app("tor").unwrap();
    let installed = install(tmp.path(), "Tor Browser.app");
    assert_eq!(way(app, &installed), Way::Location);
}

#[cfg(target_os = "macos")]
#[test]
fn a_chromium_browser_gets_a_tab_only_when_it_speaks_chromiums_dictionary() {
    let tmp = tempfile::tempdir().unwrap();
    let app = browser_app("brave").unwrap();
    let installed = install(tmp.path(), "Brave Browser.app");

    // No dictionary: only the browser opens; the page is not passed (it
    // would be dropped).
    let (cmd, opened) = command(way(app, &installed), app, &installed);
    assert_eq!(opened, Opened::Browser);
    assert_eq!(cmd.get_program(), "/usr/bin/open");
    assert_eq!(
        args(&cmd),
        ["-a".to_owned(), installed.to_string_lossy().into_owned()]
    );

    // Another program's dictionary is not Chromium's.
    let sdef = installed.join("Contents/Resources/scripting.sdef");
    fs::write(&sdef, r#"<class name="document" code="docu"/>"#).unwrap();
    assert_eq!(way(app, &installed), Way::AppOnly);

    fs::write(
        &sdef,
        r#"<class name="tab" code="CrTb"><property name="URL" code="URL " type="text"/></class>"#,
    )
    .unwrap();
    assert_eq!(way(app, &installed), Way::ChromiumTab);
    let (cmd, opened) = command(way(app, &installed), app, &installed);
    assert_eq!(opened, Opened::Page);
    assert_eq!(cmd.get_program(), "/usr/bin/osascript");
    let got = args(&cmd);
    let n = got.len();
    assert_eq!(
        &got[n - 2..],
        [
            installed.to_string_lossy().into_owned(),
            "brave://extensions".to_owned()
        ]
    );
    let lines: Vec<&str> = got[..n - 2]
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "-e")
        .collect();
    assert_eq!(lines, CHROMIUM_TAB_SCRIPT);
    assert!(lines.iter().all(|l| !l.contains("brave") && !l.contains("Brave")));

    // A dictionary too large to be one is not read.
    let big = "x".repeat(usize::try_from(MAX_SDEF_BYTES).unwrap() + 1);
    fs::write(&sdef, format!("code=\"CrTb\" code=\"URL \" {big}")).unwrap();
    assert_eq!(way(app, &installed), Way::AppOnly);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn a_chromium_browser_on_linux_only_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let app = browser_app("chrome").unwrap();
    let installed = install(tmp.path(), "google-chrome");
    let (cmd, opened) = command(way(app, &installed), app, &installed);
    assert_eq!(opened, Opened::Browser);
    assert_eq!(cmd.get_program(), installed.as_os_str());
    assert!(args(&cmd).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn the_chromium_script_holds_its_window_and_leaves_the_front_to_open() {
    // The tab and the URL go to the window the script made or found by id,
    // never to whatever is «window 1» by then (a restored session window).
    let at_w: Vec<&str> = CHROMIUM_TAB_SCRIPT
        .iter()
        .copied()
        .filter(|l| l.contains("«class URL »"))
        .collect();
    assert_eq!(at_w.len(), 2);
    assert!(
        at_w.iter()
            .all(|l| l.contains(" of w") && !l.contains("«class cwin» 1"))
    );
    assert!(CHROMIUM_TAB_SCRIPT.contains(&"set «class pidx» of w to 1"));
    // Bringing the browser forward is `open -a`'s: a script's `activate` is
    // not let through while anclav is in front.
    for line in CHROMIUM_TAB_SCRIPT.iter().chain(&LOCATION_SCRIPT) {
        assert!(!line.contains("activate"), "{line}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_script_counts_as_worked_only_when_it_ends_well() {
    assert!(script_worked(Command::new("/usr/bin/true")));
    let mut refused = Command::new("/bin/sh");
    refused.args(["-c", "echo 'execution error: Not authorized (-1743)' >&2; exit 1"]);
    assert!(!script_worked(refused));
    assert!(!script_worked(Command::new("/nonexistent/osascript")));
}

#[cfg(target_os = "macos")]
#[test]
fn the_page_is_claimed_only_when_the_script_worked() {
    let failed = || -> CommandResult<()> { Err(CommandError::failed("could not open")) };
    // Worked: at the page, even if the browser could not be brought forward.
    assert!(matches!(settle(Opened::Page, true, Ok(())), Ok(Opened::Page)));
    assert!(matches!(settle(Opened::Page, true, failed()), Ok(Opened::Page)));
    // Refused: the browser alone (the person pastes the address), or the
    // error when even that did not open.
    assert!(matches!(settle(Opened::Page, false, Ok(())), Ok(Opened::Browser)));
    assert!(settle(Opened::Page, false, failed()).is_err());
}
