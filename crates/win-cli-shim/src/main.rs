//! Thin Windows CLI shim (`anclav.exe` and materialized `anclav-native-host.exe`).
//!
//! Forwards args and raw stdio into `wsl.exe -d anclav-engine -u anclav -- /usr/bin/anclav`,
//! clearing `WSLENV`. When invoked as `anclav-native-host.exe`, prepends `native-host`
//! directly (zero `cmd.exe`). On Windows, runs an ephemeral `--serve-vault-key` helper
//! when desktop is not running and terminates both helper and `wsl.exe` on Panic Lock.

#[cfg(windows)]
mod dpapi;
#[cfg(any(windows, test))]
mod path_edit;

use std::ffi::OsString;
use std::path::Path;
use std::process::{ExitCode, ExitStatus, Stdio};
#[cfg(any(windows, test))]
use std::{fs, process::Child};

#[cfg(any(windows, test))]
use anclav_win_host::windows_to_wsl;
use anclav_win_host::{ENGINE_DISTRO, WslCommandSpec, cli_shim_spec_with_env};

#[cfg(windows)]
const VAULT_KEY_SOCK_ENV: &str = "ANCLAV_VAULT_KEY_SOCK";
#[cfg(any(windows, test))]
const WIN_PATH_ENV_MAP: &[(&str, &str)] = &[
    ("USERPROFILE", "ANCLAV_WIN_HOME_WSL"),
    ("APPDATA", "ANCLAV_WIN_APPDATA_WSL"),
    ("LOCALAPPDATA", "ANCLAV_WIN_LOCALAPPDATA_WSL"),
];
#[cfg(any(windows, test))]
const PANIC_LOCK_ERR: &str = "anclav is locked (Panic Lock active). Unlock it in the anclav desktop app before running CLI commands.";

/// Returns `true` when invoked via a materialized `anclav-native-host.exe` copy
/// so browser Native Messaging runs `anclav native-host` with zero `cmd.exe`.
fn is_native_host_invoked_as(exe: &Path) -> bool {
    exe.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("anclav-native-host"))
}

/// Pure metadata invocations never access the vault, so skip key helper and env setup.
fn is_metadata_only(args: &[OsString]) -> bool {
    let Some(first) = args.first().and_then(|a| a.to_str()) else { return true };
    matches!(first, "--help" | "-h" | "--version" | "-V" | "help")
        || args.iter().take_while(|a| a.as_os_str() != "--").any(|a| matches!(a.to_str(), Some("-h" | "--help")))
}

/// Parses `"R <unix_socket_path>\n"` emitted by `anclav-daemon --serve-vault-key`.
#[cfg(any(windows, test))]
fn parse_ready_line(line: &str) -> Option<String> {
    let path = line.trim_end_matches(['\r', '\n']).strip_prefix("R ")?;
    let valid = !path.is_empty() && path.starts_with('/') && !path.contains('\0') && !path.contains("..") && !path.chars().any(char::is_control);
    valid.then(|| path.to_owned())
}

/// Translates a Windows drive path env value to `/mnt/<drive>/...`.
#[cfg(any(windows, test))]
fn win_path_to_wsl(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| windows_to_wsl(trimmed).ok()).flatten()
}

/// Translates present Windows profile/AppData env vars into `ANCLAV_WIN_*_WSL` pairs.
#[cfg(any(windows, test))]
fn collect_win_path_env(mut lookup: impl FnMut(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    WIN_PATH_ENV_MAP.iter().filter_map(|&(w, u)| Some((u, win_path_to_wsl(&lookup(w)?)?))).collect()
}

/// Returns `true` when the Panic Lock sentinel (`vault.locked`) already exists.
#[cfg(any(windows, test))]
fn is_panic_locked(lock_path: Option<&Path>) -> bool {
    lock_path.is_some_and(|p| {
        #[cfg(windows)]
        {
            if anclav_win_host::validate_win_path_lexical(p).is_err()
                || anclav_win_host::check_path_and_ancestors_safe(p.parent().unwrap_or(p)).is_err()
            {
                return true;
            }
        }
        !matches!(fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    })
}

fn exit_code_from_status(status: ExitStatus) -> ExitCode {
    status.code().map_or(ExitCode::FAILURE, |c| ExitCode::from(u8::try_from(c).unwrap_or(1)))
}

#[cfg(any(windows, test))]
fn kill_and_reap(child: &mut Child) { let _ = child.kill(); let _ = child.wait(); }

/// Polls a forwarded child while watching for Panic Lock (`vault.locked`).
/// Returns `Ok(None)` when the sentinel appeared and the child was killed.
#[cfg(any(windows, test))]
fn wait_child_watching_lock(
    mut child: Child,
    lock_path: &Path,
    mut on_lock_detected: impl FnMut(),
) -> std::io::Result<Option<ExitStatus>> {
    let mut poll = std::time::Duration::from_millis(10);
    let max_poll = std::time::Duration::from_millis(200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Some(status)),
            Ok(None) if is_panic_locked(Some(lock_path)) => {
                on_lock_detected();
                kill_and_reap(&mut child);
                return Ok(None);
            }
            Ok(None) => {
                std::thread::sleep(poll);
                poll = (poll * 2).min(max_poll);
            }
            Err(err) => {
                kill_and_reap(&mut child);
                return Err(err);
            }
        }
    }
}

#[cfg(windows)]
mod key_helper {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, ChildStdout, Stdio};
    use std::time::{Duration, Instant};
    use std::sync::mpsc;

    use anclav_win_host::{ENGINE_DISTRO, SealedKeyStore, daemon_vault_key_spec};

    use crate::dpapi::{DpapiReadOnlyProtector, is_desktop_vault_ready};
    use crate::{kill_and_reap, parse_ready_line};

    const READY_TIMEOUT: Duration = Duration::from_secs(20);
    const MAX_READY_LINE_BYTES: u64 = 1024;

    pub(crate) struct VaultKeyHelperGuard {
        socket_path: String,
        stdin: Option<ChildStdin>,
        child: Option<Child>,
    }

    impl VaultKeyHelperGuard {
        pub(crate) fn socket_path(&self) -> &str { &self.socket_path }
        pub(crate) fn close_stdin(&mut self) { drop(self.stdin.take()); }
        pub(crate) fn shutdown_fast(&mut self) {
            self.shutdown(Duration::from_millis(200), Duration::from_millis(20));
        }

        fn shutdown(&mut self, grace: Duration, poll: Duration) {
            // Closing stdin delivers EOF to `--serve-vault-key`, zeroizing its RAM key.
            drop(self.stdin.take());
            let Some(mut child) = self.child.take() else { return };
            let deadline = Instant::now() + grace;
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Err(_) => { kill_and_reap(&mut child); return; }
                    Ok(None) if Instant::now() >= deadline => { kill_and_reap(&mut child); return; }
                    Ok(None) => std::thread::sleep(poll),
                }
            }
        }
    }

    impl Drop for VaultKeyHelperGuard {
        fn drop(&mut self) { self.shutdown(Duration::from_secs(1), Duration::from_millis(25)); }
    }

    fn app_data_dir() -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(r"AppData\Local")))?;
        let dir = base.join("anclav");
        anclav_win_host::validate_win_path_lexical(&dir).ok()?;
        Some(dir)
    }
    pub(crate) fn locked_sentinel_path() -> Result<PathBuf, &'static str> {
        app_data_dir()
            .map(|d| d.join("vault.locked"))
            .ok_or("anclav: unable to resolve valid LOCALAPPDATA/USERPROFILE path")
    }

    fn wait_ready_socket(stdout: ChildStdout, child: &mut Child) -> Option<String> {
        let (tx, rx) = mpsc::sync_channel::<std::io::Result<String>>(1);
        let reader = std::thread::spawn(move || {
            let mut line = String::new();
            let mut buf = BufReader::new(stdout.take(MAX_READY_LINE_BYTES));
            let _ = tx.send(buf.read_line(&mut line).map(|_| line));
        });
        let result = match rx.recv_timeout(READY_TIMEOUT) {
            Ok(Ok(line)) => parse_ready_line(&line).or_else(|| {
                eprintln!("anclav: WSL2 vault key helper returned unexpected handshake");
                None
            }),
            Ok(Err(e)) => { eprintln!("anclav: failed reading WSL2 vault key helper readiness: {e}"); None }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                eprintln!("anclav: WSL2 vault key helper timed out after {}s", READY_TIMEOUT.as_secs());
                kill_and_reap(child);
                return None; // Detach reader; a grandchild may keep stdout open.
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                eprintln!("anclav: WSL2 vault key helper exited before becoming ready");
                None
            }
        };
        drop(rx);
        let _ = reader.join();
        result
    }

    pub(crate) fn start(locked_path: &Path) -> Option<VaultKeyHelperGuard> {
        if crate::is_panic_locked(Some(locked_path)) || is_desktop_vault_ready() {
            return None;
        }
        let path = app_data_dir()?.join("vault.key");
        let key = SealedKeyStore::new(path, DpapiReadOnlyProtector)
            .load()
            .inspect_err(|e| eprintln!("anclav: failed to unseal DPAPI vault key: {e}"))
            .ok()??;
        let spec = daemon_vault_key_spec(ENGINE_DISTRO)
            .inspect_err(|e| eprintln!("anclav: invalid WSL distro configuration: {e}"))
            .ok()?;
        let mut cmd = spec.to_std_command_hidden();
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd
            .spawn()
            .inspect_err(|e| eprintln!("anclav: failed to start WSL2 vault key helper: {e}"))
            .ok()?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            kill_and_reap(&mut child);
            return None;
        };
        let write_res = stdin.write_all(key.as_bytes()).and_then(|()| stdin.flush());
        drop(key);
        if let Err(err) = write_res {
            eprintln!("anclav: failed to send vault key to WSL2 helper: {err}");
        } else if let Some(socket_path) = wait_ready_socket(stdout, &mut child)
            && !crate::is_panic_locked(Some(locked_path))
        {
            return Some(VaultKeyHelperGuard { socket_path, stdin: Some(stdin), child: Some(child) });
        }
        drop(stdin);
        kill_and_reap(&mut child);
        None
    }
}

#[cfg(windows)]
fn handle_install_hook(args: &[OsString]) -> Option<ExitCode> {
    let hook = path_edit::parse_install_hook(args)?;
    let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
    else {
        eprintln!("anclav: could not resolve executable directory");
        return Some(ExitCode::FAILURE);
    };
    let clean = exe_dir.strip_prefix(r"\\?\").unwrap_or(&exe_dir);
    let res = match hook {
        path_edit::InstallHook::RegisterPath => dpapi::register_user_path(clean),
        path_edit::InstallHook::UnregisterPath { remove_autostart } => {
            dpapi::unregister_user_path(clean, remove_autostart)
        }
    };
    Some(res.map_or_else(
        |err| { eprintln!("anclav: PATH hook failed: {err}"); ExitCode::FAILURE },
        |()| ExitCode::SUCCESS,
    ))
}

fn run_spec(
    spec: &WslCommandSpec,
    #[cfg(windows)] watch_lock_path: Option<&Path>,
    #[cfg(windows)] vault_guard: &mut Option<key_helper::VaultKeyHelperGuard>,
) -> ExitCode {
    #[cfg(windows)]
    if is_panic_locked(watch_lock_path) {
        if let Some(guard) = vault_guard.as_mut() { guard.shutdown_fast(); }
        eprintln!("{PANIC_LOCK_ERR}");
        return ExitCode::FAILURE;
    }
    let mut cmd = spec.to_std_command();
    cmd.stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            eprintln!(
                "anclav: failed to invoke WSL2 engine ({ENGINE_DISTRO}): {err}\n\
                 Make sure WSL2 is enabled and the anclav desktop app has initialized `{ENGINE_DISTRO}`."
            );
            return ExitCode::FAILURE;
        }
    };
    #[cfg(windows)]
    let wait_res = match watch_lock_path {
        Some(lock_path) => wait_child_watching_lock(child, lock_path, || {
            if let Some(guard) = vault_guard.as_mut() { guard.close_stdin(); }
        }),
        None => child.wait().map(Some),
    };
    #[cfg(not(windows))]
    let wait_res = child.wait().map(Some);
    match wait_res {
        Ok(Some(status)) => exit_code_from_status(status),
        Ok(None) => {
            #[cfg(windows)]
            if let Some(guard) = vault_guard.as_mut() { guard.shutdown_fast(); }
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("anclav: failed waiting for WSL2 engine ({ENGINE_DISTRO}): {err}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let mut args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let native_host_mode = std::env::current_exe()
        .ok()
        .is_some_and(|p| is_native_host_invoked_as(&p));
    if native_host_mode {
        args.insert(0, OsString::from("native-host"));
    } else {
        #[cfg(windows)]
        if let Some(code) = handle_install_hook(&args) { return code; }
    }
    let metadata_only = !native_host_mode && is_metadata_only(&args);
    #[cfg(windows)]
    {
        let watch_lock_path = if metadata_only {
            None
        } else {
            match key_helper::locked_sentinel_path() {
                Ok(p) => Some(p),
                Err(msg) => { eprintln!("{msg}"); return ExitCode::FAILURE; }
            }
        };
        if is_panic_locked(watch_lock_path.as_deref()) {
            eprintln!("{PANIC_LOCK_ERR}");
            return ExitCode::FAILURE;
        }
        let _ctrl_c_guard = dpapi::IgnoreCtrlCGuard::install();
        let mut vault_guard = watch_lock_path.as_deref().and_then(key_helper::start);
        let win_env = if metadata_only { Vec::new() } else { collect_win_path_env(|k| std::env::var(k).ok()) };
        let mut extra_env: Vec<(&str, &str)> = Vec::with_capacity(win_env.len() + 1);
        if let Some(guard) = &vault_guard { extra_env.push((VAULT_KEY_SOCK_ENV, guard.socket_path())); }
        extra_env.extend(win_env.iter().map(|(k, v)| (*k, v.as_str())));
        let Ok(spec) = cli_shim_spec_with_env(ENGINE_DISTRO, &args, &extra_env) else { return ExitCode::FAILURE; };
        run_spec(&spec, watch_lock_path.as_deref(), &mut vault_guard)
    }
    #[cfg(not(windows))]
    {
        let _ = metadata_only;
        let Ok(spec) = cli_shim_spec_with_env(ENGINE_DISTRO, &args, &[]) else {
            return ExitCode::FAILURE;
        };
        run_spec(&spec)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
#[path = "main_tests.rs"]
mod tests;
