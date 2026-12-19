//! One-click background browser installer for `DirectHost` VPS profiles (ADR 0032).
//!
//! Installs the required X11/sandbox/GTK runtime packages (via root or
//! passwordless `sudo -n`) and the pinned Camoufox build (verified by SHA-256)
//! directly over the server's existing SSH `ControlMaster`, without exposing raw
//! shell scripts in the UI. Falls back to `NeedsSudo` with the exact pinned
//! command only when `apt-get` is needed and `sudo` requires an interactive
//! password. Never claims success unless the VPS daemon itself confirms the
//! browser dependencies are ready.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anclav_app::{AppError, BrowserCap, BrowserStatus, RemoteHost, RuntimeStatus, ServerStore, ServerVault};
use anclav_domain::{Location, ServerId};
use serde::Serialize;
use tauri::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
const READY_WAIT_LIMIT: Duration = Duration::from_secs(10);
const READY_POLL_STEP: Duration = Duration::from_millis(300);
const SUDO_REQUIRED_CODE: i32 = 42;
const MAX_ERROR_DETAIL: usize = 600;

/// Must match `image/builder/build-browser.sh` and `crates/remote-helper/src/direct_browser_setup.rs`.
const CAMOUFOX_TAG: &str = "v159.0-beta.43";
const CAMOUFOX_ARM64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.arm64.zip",
    "4b57cba5ae88388c2440200daf2257be240cf1eac2c2b3adff1e2ecda1900c16",
);
const CAMOUFOX_X86_64: (&str, &str) = (
    "camoufox-159.0-beta.43-lin.x86_64.zip",
    "9315ff337b730b697a17298b37575945036a2607b888759e900bc31f7f910cb2",
);
const APT_PACKAGES: &str = "tigervnc-standalone-server openbox bubblewrap sqlite3 unzip curl zstd";
const RUNTIME_LIB_PACKAGES: &str = "libatomic1 dbus-user-session libdbus-glib-1-2 libx11-xcb1 libxtst6 fontconfig libgl1 libegl1 libgl1-mesa-dri dbus";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum DirectBrowserInstallResult {
    Installed,
    NeedsSudo { command: String },
}

fn server_lock(server_id: &ServerId) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<ServerId, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(
        guard
            .entry(server_id.clone())
            .or_insert_with(|| Arc::new(Mutex::new(()))),
    )
}

fn build_install_script() -> String {
    let (arm_zip, arm_sha) = CAMOUFOX_ARM64;
    let (x86_zip, x86_sha) = CAMOUFOX_X86_64;
    format!(
        r#"set -eu
install_browser() {{
PATH="$PATH:/usr/sbin:/sbin"
BROWSER_DIR="$HOME/.local/share/anclav/browser"
NEED_APT=0
for bin in Xvnc openbox bwrap sqlite3 unzip curl; do
  if ! command -v "$bin" >/dev/null 2>&1; then
    NEED_APT=1
  fi
done
if [ "$NEED_APT" -eq 0 ] && [ -f "$BROWSER_DIR/libxul.so" ] && command -v ldd >/dev/null 2>&1; then
  if LD_LIBRARY_PATH="$BROWSER_DIR" ldd "$BROWSER_DIR/libxul.so" 2>/dev/null | grep -Fq '=> not found'; then
    NEED_APT=1
  fi
fi
if [ "$NEED_APT" -eq 0 ] && command -v ldconfig >/dev/null 2>&1; then
  LD_CACHE=$(ldconfig -p 2>/dev/null || true)
  for lib in libgtk-3.so.0 libatomic.so.1 libdbus-glib-1.so.2 libasound.so.2 libGL.so.1 libEGL.so.1 libXtst.so.6 libX11-xcb.so.1; do
    if ! printf '%s\n' "$LD_CACHE" | grep -Fq "$lib"; then
      NEED_APT=1
      break
    fi
  done
fi
SUDO=""
HAVE_ROOT=0
if [ "$(id -u)" -eq 0 ]; then
  HAVE_ROOT=1
elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
  SUDO="sudo -n"
  HAVE_ROOT=1
fi
if [ "$NEED_APT" -eq 1 ]; then
  if [ "$HAVE_ROOT" -ne 1 ]; then
    uname -m
    exit {SUDO_REQUIRED_CODE}
  fi
  $SUDO env DEBIAN_FRONTEND=noninteractive apt-get update -qq
  $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq {APT_PACKAGES} {RUNTIME_LIB_PACKAGES}
  $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libgtk-3-0t64 >/dev/null 2>&1 \
    || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libgtk-3-0 >/dev/null 2>&1 || true
  $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libasound2t64 >/dev/null 2>&1 \
    || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libasound2 >/dev/null 2>&1 || true
  $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libavcodec61 >/dev/null 2>&1 \
    || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libavcodec60 >/dev/null 2>&1 \
    || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libavcodec59 >/dev/null 2>&1 \
    || $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq libavcodec58 >/dev/null 2>&1 || true
fi
ARCH=$(uname -m)
if [ "$ARCH" = "aarch64" ] || [ "$ARCH" = "arm64" ]; then
  ZIP="{arm_zip}"; SHA="{arm_sha}"
else
  ZIP="{x86_zip}"; SHA="{x86_sha}"
fi
WANT_VER="{CAMOUFOX_TAG} $SHA"
HAVE_VER=$(cat "$BROWSER_DIR/.anclav-version" 2>/dev/null || true)
if [ ! -x "$BROWSER_DIR/camoufox" ] || [ ! -f "$BROWSER_DIR/libxul.so" ] || [ "$HAVE_VER" != "$WANT_VER" ]; then
  mkdir -p "$HOME/.local/share/anclav" && chmod 700 "$HOME/.local/share/anclav"
  D=$(mktemp -d "$HOME/.local/share/anclav/download.XXXXXX")
  trap 'rm -rf "$D"' EXIT
  curl -fsSL -o "$D/$ZIP" "https://github.com/daijro/camoufox/releases/download/{CAMOUFOX_TAG}/$ZIP"
  printf '%s  %s\n' "$SHA" "$D/$ZIP" | sha256sum -c --quiet
  mkdir -p "$D/extract"
  unzip -oq "$D/$ZIP" -d "$D/extract" -x 'fonts/M/*' 'fonts/MW/*' 'fonts/W/*'
  chmod +x "$D/extract/camoufox" "$D/extract/camoufox-bin" 2>/dev/null || true
  [ -x "$D/extract/camoufox" ] || {{ echo "camoufox binary missing in archive" >&2; exit 1; }}
  [ -f "$D/extract/libxul.so" ] || {{ echo "libxul.so missing in archive" >&2; exit 1; }}
  if command -v ldd >/dev/null 2>&1; then
    MISSING_LIBS=$(LD_LIBRARY_PATH="$D/extract" ldd "$D/extract/libxul.so" 2>/dev/null | awk '/=> not found/ {{print $1}}' | sort -u | paste -sd ', ' -)
    [ -z "$MISSING_LIBS" ] || {{ echo "Camoufox runtime libraries missing: $MISSING_LIBS" >&2; exit 1; }}
  fi
  printf '%s\n' "$WANT_VER" > "$D/extract/.anclav-version"
  OLD_DIR=""
  if [ -e "$BROWSER_DIR" ]; then
    OLD_DIR="$HOME/.local/share/anclav/browser.old.$$"
    rm -rf "$OLD_DIR" && mv "$BROWSER_DIR" "$OLD_DIR"
  fi
  if ! mv "$D/extract" "$BROWSER_DIR"; then
    [ -n "$OLD_DIR" ] && [ -e "$OLD_DIR" ] && mv "$OLD_DIR" "$BROWSER_DIR" || true
    exit 1
  fi
  [ -n "$OLD_DIR" ] && rm -rf "$OLD_DIR" || true
fi
command -v Xvnc >/dev/null 2>&1 || {{ echo "Xvnc not found in PATH after install" >&2; exit 1; }}
[ -x "$BROWSER_DIR/camoufox" ] && [ -f "$BROWSER_DIR/libxul.so" ] || {{ echo "camoufox install incomplete at $BROWSER_DIR" >&2; exit 1; }}
if command -v ldd >/dev/null 2>&1; then
  MISSING_LIBS=$(LD_LIBRARY_PATH="$BROWSER_DIR" ldd "$BROWSER_DIR/libxul.so" 2>/dev/null | awk '/=> not found/ {{print $1}}' | sort -u | paste -sd ', ' -)
  [ -z "$MISSING_LIBS" ] || {{ echo "Camoufox runtime libraries missing after install: $MISSING_LIBS" >&2; exit 1; }}
fi
if ! unshare --user --map-current-user --net -- true 2>/dev/null \
  && ! bwrap --dev-bind / / --unshare-net -- true 2>/dev/null; then
  if [ "$HAVE_ROOT" -eq 1 ] && command -v apparmor_parser >/dev/null 2>&1 && [ -f /etc/apparmor.d/bwrap ]; then
    $SUDO apparmor_parser -r /etc/apparmor.d/bwrap >/dev/null 2>&1 || true
  fi
  if ! unshare --user --map-current-user --net -- true 2>/dev/null \
    && ! bwrap --dev-bind / / --unshare-net -- true 2>/dev/null; then
    JAIL_ERR=$(bwrap --dev-bind / / --unshare-net -- true 2>&1 || true)
    echo "Browser network jail unavailable on this VPS (unshare/bwrap failed): $JAIL_ERR" >&2
    exit 1
  fi
fi
}}
install_browser </dev/null
"#
    )
}

fn manual_install_command(arch: &str) -> String {
    let (zip, sha256) = if matches!(arch.trim(), "aarch64" | "arm64") {
        CAMOUFOX_ARM64
    } else {
        CAMOUFOX_X86_64
    };
    format!(
        "SUDO=$([ \"$(id -u)\" -eq 0 ] || echo sudo) && \
         $SUDO apt-get update && $SUDO apt-get install -y {APT_PACKAGES} {RUNTIME_LIB_PACKAGES} && \
         ($SUDO apt-get install -y libgtk-3-0t64 || $SUDO apt-get install -y libgtk-3-0 || true) && \
         ($SUDO apt-get install -y libasound2t64 || $SUDO apt-get install -y libasound2 || true) && \
         mkdir -p ~/.local/share/anclav && chmod 700 ~/.local/share/anclav && \
         d=$(mktemp -d ~/.local/share/anclav/download.XXXXXX) && \
         {{ curl -fsSL -o \"$d/{zip}\" https://github.com/daijro/camoufox/releases/download/{CAMOUFOX_TAG}/{zip} && \
         echo \"{sha256}  $d/{zip}\" | sha256sum -c --quiet && \
         mkdir -p \"$d/extract\" && \
         unzip -oq \"$d/{zip}\" -d \"$d/extract\" -x 'fonts/M/*' 'fonts/MW/*' 'fonts/W/*' && \
         (chmod +x \"$d/extract/camoufox\" \"$d/extract/camoufox-bin\" 2>/dev/null || true) && \
         [ -x \"$d/extract/camoufox\" ] && [ -f \"$d/extract/libxul.so\" ] && \
         printf '%s %s\\n' \"{CAMOUFOX_TAG}\" \"{sha256}\" > \"$d/extract/.anclav-version\" && \
         rm -rf ~/.local/share/anclav/browser && mv \"$d/extract\" ~/.local/share/anclav/browser; }}; \
         rc=$?; rm -rf \"$d\"; exit $rc"
    )
}

fn tail_detail(stderr: &str, stdout: &str) -> String {
    let raw = if stderr.trim().is_empty() { stdout } else { stderr };
    let trimmed = raw.trim();
    if trimmed.len() <= MAX_ERROR_DETAIL {
        return trimmed.to_owned();
    }
    let start = trimmed.floor_char_boundary(trimmed.len() - MAX_ERROR_DETAIL);
    trimmed[start..].to_owned()
}

fn is_browser_ready(status: &RuntimeStatus, cap: BrowserCap) -> bool {
    matches!(status, RuntimeStatus::Running { .. }) && cap != BrowserCap::NoLayer
}

fn browser_failure_reason(status: &RuntimeStatus) -> Option<String> {
    match status {
        RuntimeStatus::Running {
            browser: Some(BrowserStatus::Failed { error, .. }),
            ..
        } if !error.trim().is_empty() => Some(error.clone()),
        RuntimeStatus::Stopped { .. } => Some("VPS runtime is not running".to_owned()),
        RuntimeStatus::Running { .. } => None,
    }
}

/// Installs the browser dependencies and pinned Camoufox binary on a `DirectHost` VPS.
#[tauri::command]
pub async fn browser_install_vps(
    app: AppHandle,
    profile_id: String,
) -> CommandResult<DirectBrowserInstallResult> {
    off_main::run(app, move |app, shared| {
        let profile = shared.core.profile(&profile_id)?;
        if !profile.is_direct_host() {
            return Err(CommandError::new(Code::Internal));
        }
        let Location::Server(server_id) = &profile.location else {
            return Err(CommandError::new(Code::Internal));
        };
        shared.core.prepare_secrets();
        let server = shared
            .core
            .servers
            .list()
            .map_err(|e| AppError::at("list servers", e))?
            .into_iter()
            .find(|s| &s.id == server_id)
            .ok_or_else(|| CommandError::new(Code::ServerNotFound))?;
        let secrets = ServerVault::get(&*shared.core.vault, server_id)
            .map_err(|e| AppError::at("server secrets", e))?;
        let lock = server_lock(server_id);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);

        shared
            .core
            .remote
            .connect(&server, &secrets)
            .map_err(|e| AppError::at("connect VPS", e))?;
        let script = build_install_script();
        let ran = shared
            .core
            .remote
            .exec(&server, "sh -s", script.as_bytes(), INSTALL_TIMEOUT)
            .map_err(|e| AppError::at("install browser on VPS", e))?;

        if ran.code == Some(SUDO_REQUIRED_CODE) {
            let arch = String::from_utf8_lossy(&ran.stdout);
            return Ok(DirectBrowserInstallResult::NeedsSudo {
                command: manual_install_command(&arch),
            });
        }
        if ran.code != Some(0) {
            let stdout = String::from_utf8_lossy(&ran.stdout);
            let detail = tail_detail(&ran.stderr, &stdout);
            return Err(CommandError::new(Code::BrowserFailed).detail(detail));
        }

        // Poll live status over control.sock so the remote helper's short-TTL
        // DepsProbe observes the new binaries and refreshes the local status cache
        // before we publish the updated profile snapshot.
        let deadline = Instant::now() + READY_WAIT_LIMIT;
        let mut ready = false;
        let mut last_reason: Option<String> = None;
        while Instant::now() < deadline {
            match shared.core.runtime.status_for(&profile) {
                Ok(status) => {
                    let cap = shared
                        .core
                        .browser()
                        .capability_with(&profile, &status, None, None);
                    if is_browser_ready(&status, cap) {
                        ready = true;
                        break;
                    }
                    last_reason = browser_failure_reason(&status);
                }
                Err(e) => {
                    last_reason = Some(e.to_string());
                }
            }
            thread::sleep(READY_POLL_STEP);
        }
        shared
            .machines
            .publish(app, &shared.core, &crate::profile_rows::Scope::one(profile.id));
        if !ready {
            let detail = last_reason.unwrap_or_else(|| {
                "VPS daemon still reports browser components missing after install".to_owned()
            });
            return Err(CommandError::new(Code::BrowserFailed).detail(detail));
        }
        Ok(DirectBrowserInstallResult::Installed)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE_BUILD: &str = include_str!("../../../image/builder/build-browser.sh");

    #[test]
    fn install_script_matches_image_browser_pins() {
        let script = build_install_script();
        assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_TAG={CAMOUFOX_TAG}\n")));
        for (zip, sha256) in [CAMOUFOX_ARM64, CAMOUFOX_X86_64] {
            assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_ZIP={zip}\n")));
            assert!(IMAGE_BUILD.contains(&format!("CAMOUFOX_SHA256={sha256}\n")));
            assert!(script.contains(zip));
            assert!(script.contains(sha256));
        }
        assert!(script.contains("sha256sum -c --quiet"));
        assert!(script.contains("sudo -n true"));
        assert!(script.contains("Browser network jail unavailable"));
        assert!(script.contains("install_browser </dev/null"));
        assert!(script.contains(r#"PATH="$PATH:/usr/sbin:/sbin""#));
        assert!(script.contains(r#""$D/extract""#));
        assert!(script.contains(".anclav-version"));
        assert!(script.contains(r#"LD_LIBRARY_PATH="$D/extract" ldd "$D/extract/libxul.so""#));
        assert!(script.contains("zstd"));
        assert!(script.contains("libatomic1") && script.contains("dbus-user-session"));
        for lib in [
            "libgtk-3.so.0",
            "libatomic.so.1",
            "libdbus-glib-1.so.2",
            "libasound.so.2",
            "libGL.so.1",
            "libEGL.so.1",
            "libXtst.so.6",
            "libX11-xcb.so.1",
        ] {
            assert!(
                script.contains(lib),
                "install script missing ldconfig check for {lib}"
            );
        }
    }

    #[test]
    fn manual_fallback_selects_arch_and_pins_digest() {
        let arm = manual_install_command("aarch64\n");
        assert!(arm.contains(CAMOUFOX_ARM64.0) && arm.contains(CAMOUFOX_ARM64.1));
        assert!(arm.contains("libatomic1") && arm.contains("dbus-user-session"));
        assert!(arm.contains(".anclav-version") && arm.contains(r#"rc=$?; rm -rf "$d"; exit $rc"#));
        let x86 = manual_install_command("x86_64\n");
        assert!(x86.contains(CAMOUFOX_X86_64.0) && x86.contains(CAMOUFOX_X86_64.1));
    }

    #[test]
    fn browser_ready_requires_running_vps_and_browser_layer() {
        use anclav_app::{MachinePhase, MachineReach};

        let stopped = RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: None,
            idle: false,
        };
        assert!(!is_browser_ready(&stopped, BrowserCap::Ready));
        assert!(browser_failure_reason(&stopped).is_some());

        let running = RuntimeStatus::Running {
            phase: MachinePhase::Ready,
            applied_revision: Some(1),
            error: None,
            exit: None,
            identity: None,
            network: None,
            projects: Vec::new(),
            browser: None,
            install: None,
            outdated: false,
            memory_given_back: 0,
            reach: MachineReach::Connected,
            ports: Vec::new(),
            idle: None,
            tool_asks_seq: 0,
            tool_runs_seq: 0,
        };
        assert!(!is_browser_ready(&running, BrowserCap::NoLayer));
        assert!(is_browser_ready(&running, BrowserCap::Ready));
    }
}
