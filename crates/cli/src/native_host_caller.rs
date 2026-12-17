//! Which browser started the native host: browsers start it themselves, so
//! its parent process is the browser, and the name of the application in the
//! path of that process's executable tells it apart (Chrome from Chrome Beta,
//! Opera from Chrome although both read Chrome's folder). What the extension
//! names itself is only the fallback: Chromium's forks look alike from inside.

use std::path::PathBuf;

use anclav_store_fs::native_host::browser_of_exe;

/// The browser that started this process, when its executable is known.
pub(super) fn parent_browser() -> Option<&'static str> {
    let exe = exe_of(std::os::unix::process::parent_id())?;
    browser_of_exe(&exe).map(|app| app.id)
}

#[cfg(target_os = "linux")]
fn exe_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// macOS: `ps` prints the executable's full path as the command's name.
#[cfg(not(target_os = "linux"))]
fn exe_of(pid: u32) -> Option<PathBuf> {
    let out = std::process::Command::new("/bin/ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let path = String::from_utf8(out.stdout).ok()?;
    let path = path.trim();
    (out.status.success() && path.starts_with('/')).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_shell_or_test_runner_is_no_browser() {
        // The tests run under cargo, not a browser.
        assert_eq!(super::parent_browser(), None);
    }
}
