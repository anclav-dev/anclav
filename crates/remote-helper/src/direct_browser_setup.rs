//! What the person runs on a Direct VPS that lacks the browser (ADR 0032): the
//! same Camoufox build the guest image carries, pinned by tag and SHA-256
//! (`image/builder/build-browser.sh`), downloaded into a private folder of the
//! person's own data and checked before it is unpacked. Never an unpinned
//! "latest", never through a shared path such as `/tmp`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::direct_browser_jail as jail;
use crate::direct_browser_x11::{command_exists, find_camoufox};

const DEPS_PROBE_MISSING_TTL: Duration = Duration::from_secs(1);
const DEPS_PROBE_READY_TTL: Duration = Duration::from_secs(15);

/// The Camoufox release the guest image is built from.
const CAMOUFOX_TAG: &str = "v159.0-beta.43";
/// Its Linux builds and their digests, as GitHub lists them.
const CAMOUFOX_ARM64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.arm64.zip",
    "4b57cba5ae88388c2440200daf2257be240cf1eac2c2b3adff1e2ecda1900c16",
);
const CAMOUFOX_X86_64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.x86_64.zip",
    "9315ff337b730b697a17298b37575945036a2607b888759e900bc31f7f910cb2",
);
const APT: &str = "SUDO=$([ \"$(id -u)\" -eq 0 ] || echo sudo) && $SUDO apt-get update && $SUDO apt-get install -y tigervnc-standalone-server openbox bubblewrap sqlite3 unzip curl libatomic1 dbus-user-session libdbus-glib-1-2 libx11-xcb1 libxtst6 fontconfig libgl1 libegl1 libgl1-mesa-dri dbus && ($SUDO apt-get install -y libgtk-3-0t64 || $SUDO apt-get install -y libgtk-3-0 || true) && ($SUDO apt-get install -y libasound2t64 || $SUDO apt-get install -y libasound2 || true)";

/// The pinned Camoufox build for this server's CPU: its file name and SHA-256.
fn camoufox_for(arch: &str) -> (&'static str, &'static str) {
    if arch == "aarch64" {
        CAMOUFOX_ARM64
    } else {
        CAMOUFOX_X86_64
    }
}

/// Downloads the pinned build into a fresh private folder, unpacks it only when
/// its digest matches, and removes the download either way.
fn install_camoufox(arch: &str) -> String {
    let (zip, sha256) = camoufox_for(arch);
    format!(
        "mkdir -p ~/.local/share/anclav && chmod 700 ~/.local/share/anclav && \
         d=$(mktemp -d ~/.local/share/anclav/download.XXXXXX) && \
         {{ curl -fsSL -o \"$d/{zip}\" https://github.com/daijro/camoufox/releases/download/{CAMOUFOX_TAG}/{zip} && \
         echo \"{sha256}  $d/{zip}\" | sha256sum -c --quiet && \
         unzip -oq \"$d/{zip}\" -d ~/.local/share/anclav/browser -x 'fonts/M/*' 'fonts/MW/*' 'fonts/W/*'; }}; rc=$?; rm -rf \"$d\"; exit $rc"
    )
}

pub(crate) fn missing_setup_hint(has_camoufox: bool, has_xvnc: bool) -> String {
    hint_for(std::env::consts::ARCH, has_camoufox, has_xvnc)
}

/// Extracts unique missing `.so` library names from `ldd` output (`name => not found`).
pub(crate) fn parse_ldd_missing(output: &str) -> Vec<String> {
    let mut missing = Vec::new();
    for line in output.lines() {
        let Some((left, right)) = line.split_once("=>") else {
            continue;
        };
        if right.trim() == "not found" {
            let lib = left.trim();
            if !lib.is_empty() && !missing.iter().any(|existing| existing == lib) {
                missing.push(lib.to_owned());
            }
        }
    }
    missing
}

/// Checks Camoufox's `libxul.so` against the VPS dynamic linker so partially
/// installed servers (e.g. missing `libasound.so.2` or `libgtk-3.so.0`) report
/// `not_installed: true` and trigger the 1-click installer instead of crashing.
fn missing_shared_libs(fox: &Path) -> Vec<String> {
    let Some(browser_dir) = fox.parent() else {
        return Vec::new();
    };
    let libxul = browser_dir.join("libxul.so");
    if !libxul.is_file() {
        return Vec::new();
    }
    let Ok(output) = Command::new("ldd")
        .env("LD_LIBRARY_PATH", browser_dir)
        .arg(&libxul)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_ldd_missing(&String::from_utf8_lossy(&output.stdout))
}

/// Checks whether Camoufox, `Xvnc`, `openbox`, `sqlite3`, required runtime
/// libraries, and a working network-namespace jail exist. Returns `None` when ready.
pub(crate) fn check_missing_deps(home: &Path) -> Option<String> {
    let fox = find_camoufox(home);
    let has_fox = fox.is_some();
    let has_xvnc = command_exists("Xvnc");
    if !has_fox || !has_xvnc {
        return Some(missing_setup_hint(has_fox, has_xvnc));
    }
    let missing_bins: Vec<&str> = ["openbox", "sqlite3"]
        .into_iter()
        .filter(|bin| !command_exists(bin))
        .collect();
    if !missing_bins.is_empty() {
        return Some(format!(
            "Browser helper tools are missing on this VPS ({}). Run in Terminal:\n{APT}",
            missing_bins.join(", ")
        ));
    }
    if let Some(fox_path) = fox.as_deref() {
        let missing_libs = missing_shared_libs(fox_path);
        if !missing_libs.is_empty() {
            return Some(format!(
                "Browser runtime libraries are missing on this VPS ({}). Run in Terminal:\n{APT}",
                missing_libs.join(", ")
            ));
        }
    }
    if let Err(why) = jail::find() {
        return Some(why.to_owned());
    }
    None
}

/// Short-lived cache for proactive browser dependency checks on a Direct VPS.
#[derive(Default)]
pub(crate) struct DepsProbe {
    checked_at: Option<Instant>,
    missing: Option<String>,
}

impl DepsProbe {
    pub(crate) fn missing(&mut self, home: &Path) -> Option<String> {
        let ttl = if self.missing.is_some() {
            DEPS_PROBE_MISSING_TTL
        } else {
            DEPS_PROBE_READY_TTL
        };
        if let Some(at) = self.checked_at
            && at.elapsed() < ttl
        {
            return self.missing.clone();
        }
        let missing = check_missing_deps(home);
        self.record(missing.clone());
        missing
    }

    pub(crate) fn record(&mut self, missing: Option<String>) {
        self.checked_at = Some(Instant::now());
        self.missing = missing;
    }
}

fn hint_for(arch: &str, has_camoufox: bool, has_xvnc: bool) -> String {
    let fox = install_camoufox(arch);
    match (has_camoufox, has_xvnc) {
        (false, false) => {
            format!("Camoufox and Xvnc are not installed on this VPS. Run in Terminal:\n{APT} && {fox}")
        }
        (false, true) => format!("Camoufox is not installed on this VPS. Run in Terminal:\n{fox}"),
        (true, false) => format!("Xvnc is not installed on this VPS. Run in Terminal:\n{APT}"),
        (true, true) => "Browser is unavailable on this VPS.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guest image's own pins, which this hint must match.
    const IMAGE_BUILD: &str = include_str!("../../../image/builder/build-browser.sh");

    #[test]
    fn the_hint_installs_the_images_pinned_build_only_after_its_digest_matches() {
        assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_TAG={CAMOUFOX_TAG}\n")));
        for (arch, (zip, sha256)) in [("aarch64", CAMOUFOX_ARM64), ("x86_64", CAMOUFOX_X86_64)] {
            assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_ZIP={zip}\n")), "{zip}");
            assert!(
                IMAGE_BUILD.contains(&format!("CAMOUFOX_SHA256={sha256}\n")),
                "{zip}"
            );
            let hint = hint_for(arch, false, true);
            assert!(!hint.contains("latest") && !hint.contains("/tmp"), "{hint}");
            let url = format!("releases/download/{CAMOUFOX_TAG}/{zip}");
            let (fetch, check, unpack) = (
                hint.find(&url).unwrap(),
                hint.find(&format!("{sha256}  ")).unwrap(),
                hint.find("unzip").unwrap(),
            );
            assert!(fetch < check && check < unpack, "checked before unpacked: {hint}");
            assert!(hint[check..unpack].contains("sha256sum -c --quiet && "), "{hint}");
            assert!(hint.contains("-x 'fonts/M/*' 'fonts/MW/*' 'fonts/W/*'"), "{hint}");
        }
        let full = hint_for("x86_64", false, false);
        for pkg in [
            "libatomic1",
            "dbus-user-session",
            "libdbus-glib-1-2",
            "libx11-xcb1",
            "libxtst6",
            "fontconfig",
            "libgl1",
            "libegl1",
            "libgl1-mesa-dri",
            "dbus",
            "libgtk-3-0t64",
            "libasound2t64",
        ] {
            assert!(full.contains(pkg), "APT hint missing {pkg}: {full}");
        }
    }

    #[test]
    fn parse_ldd_missing_extracts_unique_not_found_libs() {
        let sample = "\
\tlinux-vdso.so.1 (0x00007fff12340000)
\tlibasound.so.2 => not found
\tlibgtk-3.so.0 => /lib/x86_64-linux-gnu/libgtk-3.so.0 (0x00007f00)
\tlibdbus-glib-1.so.2 => not found
\tlibasound.so.2 => not found
";
        assert_eq!(
            parse_ldd_missing(sample),
            vec!["libasound.so.2".to_owned(), "libdbus-glib-1.so.2".to_owned()]
        );
        assert!(parse_ldd_missing("\tlibc.so.6 => /lib/libc.so.6 (0x1)\n").is_empty());
    }

    #[test]
    fn browser_log_recreates_0600_and_reads_utf8_safe_tail() {
        use std::fs;
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;

        use crate::direct_browser_x11::{
            BROWSER_LOG_FILE, open_browser_log, read_browser_log_tail, with_browser_log,
        };

        let dir = tempfile::tempdir().unwrap();
        let mut first = open_browser_log(dir.path()).unwrap();
        writeln!(first, "old stale error").unwrap();
        drop(first);
        let mode = fs::metadata(dir.path().join(BROWSER_LOG_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        let mut second = open_browser_log(dir.path()).unwrap();
        // 450 × 3-byte char + "a " + tail forces the 1024-byte slice to cut mid-codepoint.
        let prefix = "€".repeat(450);
        writeln!(second, "{prefix}a missing libatomic.so.1").unwrap();
        drop(second);

        let tail = read_browser_log_tail(dir.path()).unwrap();
        assert!(!tail.contains("old stale error"));
        assert!(!tail.contains('\u{FFFD}'));
        assert!(tail.ends_with("missing libatomic.so.1"));
        assert!(tail.len() <= 1024);
        let msg = with_browser_log(dir.path(), "boom".into());
        assert!(msg.starts_with("boom: "));
        assert!(msg.contains("missing libatomic.so.1"));
    }

    #[test]
    fn xvnc_ready_requires_x11_socket_and_listening_view_socket() {
        use std::fs;
        use std::os::unix::net::UnixListener;

        use crate::direct_browser_x11::xvnc_ready;

        let dir = tempfile::tempdir().unwrap();
        let x11 = dir.path().join("X1");
        let view = dir.path().join("view.sock");
        assert!(!xvnc_ready(&x11, &view));

        fs::write(&x11, b"").unwrap();
        fs::write(&view, b"").unwrap();
        assert!(
            !xvnc_ready(&x11, &view),
            "non-listening file must not count as ready"
        );

        fs::remove_file(&view).unwrap();
        fs::remove_file(&x11).unwrap();
        let listener = UnixListener::bind(&view).unwrap();
        assert!(
            !xvnc_ready(&x11, &view),
            "missing X11 socket must not count as ready"
        );

        fs::write(&x11, b"").unwrap();
        assert!(xvnc_ready(&x11, &view));

        drop(listener);
        // Parallel tests using `pre_exec` fork briefly before `FD_CLOEXEC` closes the
        // inherited listener fd on `execve`, so wait briefly for `connect` to fail.
        let deadline = Instant::now() + Duration::from_millis(500);
        while xvnc_ready(&x11, &view) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !xvnc_ready(&x11, &view),
            "dropped listener must not count as ready"
        );
    }
}
