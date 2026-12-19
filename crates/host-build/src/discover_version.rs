//! A found tool's version without starting it ([`crate::discover`]): from where
//! it lives (`~/.nvm/versions/node/v22.12.0/bin/node`, `MacOSX15.2.sdk`), or
//! from an app's `Info.plist` (XML or binary `bplist00` on macOS). And an app's
//! own program, named by the same file.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

/// An `Info.plist` larger than this is not read.
const PLIST_MAX_BYTES: u64 = 256 * 1024;
#[cfg(target_os = "macos")]
const PLUTIL: &str = "/usr/bin/plutil";
#[cfg(target_os = "macos")]
const PLUTIL_TIMEOUT: Duration = Duration::from_secs(2);

/// The last part of `path` that reads as a version (`v22.12.0`, `3.11.11`,
/// `MacOSX15.2.sdk` → `15.2`): digits and dots, at least one dot.
pub fn version_in_path(path: &Path) -> Option<String> {
    path.components()
        .rev()
        .find_map(|part| version_in(&part.as_os_str().to_string_lossy()))
}

fn version_in(part: &str) -> Option<String> {
    let digits = if let Some(stem) = part.strip_suffix(".sdk") {
        // `MacOSX15.2.sdk`: the platform's name, then its version.
        stem.trim_start_matches(|c: char| c.is_ascii_alphabetic())
    } else {
        // A folder named for its version (`v22.12.0`, `3.11.11`); a program's name
        // with a version in it (`python3.13`) is a name, not a version.
        part.strip_prefix('v').unwrap_or(part)
    };
    let version = digits.contains('.')
        && digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !digits.contains("..");
    version.then(|| digits.to_owned())
}

/// The app's `CFBundleShortVersionString`.
pub fn app_version(app: &Path) -> Option<String> {
    plist_string(app, "CFBundleShortVersionString")
}

/// The app's own program (`Contents/MacOS/<CFBundleExecutable>`).
pub fn app_executable(app: &Path) -> Option<PathBuf> {
    let name = plist_string(app, "CFBundleExecutable")?;
    if name.contains('/') || name.starts_with('.') {
        return None;
    }
    let program = app.join("Contents/MacOS").join(name);
    program.is_file().then_some(program)
}

fn read_plist_xml(plist_path: &Path) -> Option<String> {
    let file = fs::File::open(plist_path).ok()?;
    let mut raw = Vec::new();
    file.take(PLIST_MAX_BYTES).read_to_end(&mut raw).ok()?;
    if !raw.starts_with(b"bplist")
        && let Ok(text) = String::from_utf8(raw)
    {
        return Some(text);
    }
    convert_binary_plist_xml(plist_path)
}

#[cfg(target_os = "macos")]
fn convert_binary_plist_xml(plist_path: &Path) -> Option<String> {
    let mut child = Command::new(PLUTIL)
        .args(["-convert", "xml1", "-o", "-", "--"])
        .arg(plist_path)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.take(PLIST_MAX_BYTES).read_to_end(&mut buf);
        buf
    });
    let deadline = Instant::now() + PLUTIL_TIMEOUT;
    let ok = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break false,
        }
    };
    let bytes = reader.join().ok()?;
    if !ok {
        return None;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(not(target_os = "macos"))]
fn convert_binary_plist_xml(_plist_path: &Path) -> Option<String> {
    None
}

/// The string value immediately following `<key>{key}</key>` in an XML `Info.plist`.
fn plist_string(app: &Path, key: &str) -> Option<String> {
    let text = read_plist_xml(&app.join("Contents/Info.plist"))?;
    plist_string_in_xml(&text, key)
}

fn plist_string_in_xml(text: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = text.find(&needle)? + needle.len();
    let mut rest = text[start..].trim_start();
    while let Some(after_comment) = rest.strip_prefix("<!--") {
        let end = after_comment.find("-->")?;
        rest = after_comment[end + 3..].trim_start();
    }
    let after_open = rest.strip_prefix("<string>")?;
    let close = after_open.find("</string>")?;
    let value = after_open[..close].trim();
    (!value.is_empty() && value.len() <= 64 && value.chars().all(|c| !c.is_control()))
        .then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_lookup_does_not_skip_past_non_string_values() {
        let xml = r"<plist><dict>
            <key>CFBundleExecutable</key>
            <false/>
            <key>CFBundleShortVersionString</key>
            <string>16.2</string>
        </dict></plist>";
        assert_eq!(plist_string_in_xml(xml, "CFBundleExecutable"), None);
        assert_eq!(
            plist_string_in_xml(xml, "CFBundleShortVersionString").as_deref(),
            Some("16.2")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_binary_bplist_info_plist_via_plutil() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Demo.app");
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        fs::write(macos.join("DemoBin"), "#!/bin/sh\n").unwrap();
        let plist = app.join("Contents/Info.plist");
        fs::write(
            &plist,
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
               <key>CFBundleExecutable</key><string>DemoBin</string>
               <key>CFBundleShortVersionString</key><string>4.2.1</string>
               </dict></plist>"#,
        )
        .unwrap();
        let status = Command::new(PLUTIL)
            .args(["-convert", "binary1", "--"])
            .arg(&plist)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(fs::read(&plist).unwrap().starts_with(b"bplist"));
        assert_eq!(app_version(&app).as_deref(), Some("4.2.1"));
        assert_eq!(app_executable(&app), Some(macos.join("DemoBin")));
    }
}
