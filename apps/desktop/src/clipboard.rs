//! The computer's clipboard text: for «Paste» in the app's own right-click
//! menu (`web/src/shared/ui/context-menu.tsx`), where the web view may refuse
//! the page a read of its own, and for a profile's browser, both ways
//! (`browser.rs`, ADR 0009).
//!
//! Allowing the read only right after the person chose «Paste» would take a watch
//! on the window's clicks in Objective-C calls, and `unsafe` stays in the VMM's
//! FFI module (docs/ENGINEERING.md). The window shows only the app's own bundled
//! page (the CSP allows no other script), so the command answers whenever it asks.

use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::sha256_hex;
use crate::AppHandle;
use zeroize::Zeroizing;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// Duration before an ephemeral secret copied from the Profile Vault is cleared.
pub const SECRET_CLIPBOARD_TTL: Duration = Duration::from_secs(30);
/// Maximum payload accepted by [`clipboard_write`] (4 MiB).
const CLIPBOARD_WRITE_MAX: usize = 4 * 1024 * 1024;

#[cfg(target_os = "macos")]
const PASTEBOARD_UTF8_TYPE: &str = "public.utf8-plain-text";
#[cfg(target_os = "macos")]
const PASTEBOARD_CONCEALED_TYPE: &str = "org.nspasteboard.ConcealedType";
#[cfg(target_os = "macos")]
const PASTEBOARD_TRANSIENT_TYPE: &str = "org.nspasteboard.TransientType";
#[cfg(target_os = "macos")]
const MAIN_THREAD_DISPATCH_TIMEOUT: Duration = Duration::from_secs(2);

struct ClipboardState {
    generation: u64,
    last_ephemeral: Option<(u64, String)>,
}

static CLIPBOARD_STATE: Mutex<ClipboardState> = Mutex::new(ClipboardState {
    generation: 0,
    last_ephemeral: None,
});

/// Runs `pbpaste` (another program), so off the window's thread.
#[tauri::command]
pub async fn clipboard_text(app: AppHandle) -> CommandResult<String> {
    off_main::run(app, |_, _| read()).await
}

/// Runs `pbcopy` (another program), so off the window's thread.
#[tauri::command]
pub async fn clipboard_write(app: AppHandle, text: String) -> CommandResult<()> {
    check_write_len(&text)?;
    off_main::run(app, move |_, _| write(&text)).await
}

fn check_write_len(text: &str) -> CommandResult<()> {
    if text.len() > CLIPBOARD_WRITE_MAX {
        return Err(CommandError::new(Code::Clipboard));
    }
    Ok(())
}

pub fn read() -> CommandResult<String> {
    read_zeroizing().map(|mut z| std::mem::take(&mut *z))
}

#[cfg(any(not(target_os = "macos"), test))]
#[derive(Debug, Clone, Copy)]
enum ClipboardOp {
    Read,
    Write,
}

#[cfg(any(not(target_os = "macos"), test))]
type ClipboardCmd = (&'static str, &'static [&'static str]);

#[cfg(any(not(target_os = "macos"), test))]
fn linux_backend_commands(wayland_set: bool, display_set: bool, op: ClipboardOp) -> Vec<ClipboardCmd> {
    let (wayland, x11): (&[ClipboardCmd], &[ClipboardCmd]) = match op {
        ClipboardOp::Read => (
            &[("wl-paste", &["--no-newline"])],
            &[
                ("xclip", &["-selection", "clipboard", "-o"]),
                ("xsel", &["--clipboard", "--output"]),
            ],
        ),
        ClipboardOp::Write => (
            &[("wl-copy", &[])],
            &[
                ("xclip", &["-selection", "clipboard", "-i"]),
                ("xsel", &["--clipboard", "--input"]),
            ],
        ),
    };
    let mut out = Vec::with_capacity(3);
    if wayland_set {
        out.extend_from_slice(wayland);
    }
    if display_set {
        out.extend_from_slice(x11);
    }
    if out.is_empty() {
        out.extend_from_slice(wayland);
        out.extend_from_slice(x11);
    }
    out
}

#[cfg(not(target_os = "macos"))]
fn linux_commands(op: ClipboardOp) -> Vec<(&'static str, &'static [&'static str])> {
    let wayland_set = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let display_set = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
    linux_backend_commands(wayland_set, display_set, op)
}

/// Reads clipboard text into a zeroizing buffer so temporary copies of secrets
/// read during expiry or panic-lock checks are wiped on drop.
fn read_zeroizing() -> CommandResult<Zeroizing<String>> {
    #[cfg(target_os = "macos")]
    let tries: &[(&str, &[&str])] = &[("/usr/bin/pbpaste", &[])];
    #[cfg(not(target_os = "macos"))]
    let tries = linux_commands(ClipboardOp::Read);
    for (cmd, args) in tries.iter().copied() {
        let mut command = Command::new(cmd);
        command.args(args);
        #[cfg(target_os = "macos")]
        command.env("LC_CTYPE", "UTF-8");
        if let Ok(out) = command.output()
            && out.status.success()
        {
            let text = match String::from_utf8(out.stdout) {
                Ok(s) => Zeroizing::new(s),
                Err(err) => {
                    let bytes = Zeroizing::new(err.into_bytes());
                    Zeroizing::new(String::from_utf8_lossy(&bytes).into_owned())
                }
            };
            return Ok(text);
        }
    }
    Err(CommandError::new(Code::Clipboard))
}

/// Puts `text` on the computer's clipboard (another program: off the window's
/// thread). Supersedes any pending ephemeral secret auto-clear timer.
pub fn write(text: &str) -> CommandResult<()> {
    #[cfg(feature = "headless-daemon")]
    if let Some(res) = crate::headless_daemon::host_actions::try_clipboard_write(text, None) {
        return res;
    }
    write_raw_cmd(text)?;
    let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    state.generation = state.generation.wrapping_add(1);
    state.last_ephemeral = None;
    Ok(())
}

/// Writes sensitive `text` to the clipboard (marking it concealed and transient
/// on macOS via the main thread so clipboard history managers ignore it) and
/// clears it after `ttl` if neither another write from this app nor external
/// user clipboard changes replaced its contents. Retains only a SHA-256 digest
/// in memory.
pub fn write_ephemeral(app: &AppHandle, text: impl AsRef<str>, ttl: Duration) -> CommandResult<()> {
    let text = text.as_ref();
    #[cfg(feature = "headless-daemon")]
    if let Some(res) = crate::headless_daemon::host_actions::try_clipboard_write(text, Some(ttl)) {
        let _ = app;
        return res;
    }
    let expected_hash = sha256_hex(text.as_bytes());
    write_ephemeral_raw(app, text)?;
    let generation = {
        let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        state.last_ephemeral = Some((generation, expected_hash.clone()));
        generation
    };
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name("clipboard-clear".into())
        .spawn(move || {
            std::thread::sleep(ttl);
            clear_if_matching(
                &CLIPBOARD_STATE,
                generation,
                &expected_hash,
                || read_zeroizing().ok(),
                || clear_clipboard_raw(&app_handle),
            );
        });
    Ok(())
}

/// Immediately clears the clipboard if it still holds the last ephemeral secret
/// written by this app (used by `panic_lock_all`).
pub fn clear_ephemeral_now(app: &AppHandle) {
    #[cfg(feature = "headless-daemon")]
    if crate::headless_daemon::host_actions::try_clipboard_clear_ephemeral() {
        let _ = app;
        return;
    }
    clear_last_ephemeral(
        &CLIPBOARD_STATE,
        || read_zeroizing().ok(),
        || clear_clipboard_raw(app),
    );
}

fn clear_last_ephemeral(
    state_lock: &Mutex<ClipboardState>,
    read_current: impl FnOnce() -> Option<Zeroizing<String>>,
    clear_clipboard: impl FnOnce(),
) -> bool {
    let snapshot = {
        let mut state = state_lock.lock().unwrap_or_else(PoisonError::into_inner);
        state.last_ephemeral.take()
    };
    let Some((expected_gen, expected_hash)) = snapshot else {
        return false;
    };
    clear_if_matching(
        state_lock,
        expected_gen,
        &expected_hash,
        read_current,
        clear_clipboard,
    )
}

fn clear_if_matching(
    state_lock: &Mutex<ClipboardState>,
    expected_gen: u64,
    expected_hash: &str,
    read_current: impl FnOnce() -> Option<Zeroizing<String>>,
    clear_clipboard: impl FnOnce(),
) -> bool {
    {
        let state = state_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if state.generation != expected_gen {
            return false;
        }
    }
    let current = read_current();
    let claimed = {
        let mut state = state_lock.lock().unwrap_or_else(PoisonError::into_inner);
        if should_clear(
            state.generation,
            expected_gen,
            current.as_deref().map(String::as_str),
            expected_hash,
        ) {
            state.generation = state.generation.wrapping_add(1);
            state.last_ephemeral = None;
            true
        } else {
            false
        }
    };
    if claimed {
        clear_clipboard();
    }
    claimed
}

fn should_clear(
    current_gen: u64,
    expected_gen: u64,
    current_text: Option<&str>,
    expected_hash: &str,
) -> bool {
    current_gen == expected_gen && current_text.is_some_and(|cur| sha256_hex(cur.as_bytes()) == expected_hash)
}

/// Dispatches an `AppKit` closure onto the macOS main thread synchronously with a
/// bounded timeout, never touching `CLIPBOARD_STATE` inside `f`.
#[cfg(target_os = "macos")]
pub(crate) fn run_on_main_sync<R: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(objc2::MainThreadMarker) -> R + Send + 'static,
) -> Option<R> {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        return Some(f(mtm));
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            let _ = tx.send(f(mtm));
        }
    })
    .ok()?;
    rx.recv_timeout(MAIN_THREAD_DISPATCH_TIMEOUT).ok()
}

#[cfg(target_os = "macos")]
fn build_ephemeral_pasteboard_item(text: &str) -> objc2::rc::Retained<objc2_app_kit::NSPasteboardItem> {
    use objc2_app_kit::NSPasteboardItem;
    use objc2_foundation::{NSData, NSString};

    let item = NSPasteboardItem::new();
    let utf8_type = NSString::from_str(PASTEBOARD_UTF8_TYPE);
    let concealed_type = NSString::from_str(PASTEBOARD_CONCEALED_TYPE);
    let transient_type = NSString::from_str(PASTEBOARD_TRANSIENT_TYPE);
    let ns_text = NSString::from_str(text);
    let empty = NSData::new();
    let _ = item.setString_forType(&ns_text, &utf8_type);
    let _ = item.setData_forType(&empty, &concealed_type);
    let _ = item.setData_forType(&empty, &transient_type);
    item
}

#[cfg(target_os = "macos")]
fn write_ephemeral_macos(app: &AppHandle, text: &str) -> bool {
    use objc2::rc::autoreleasepool;
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
    use objc2_foundation::NSArray;

    let owned = Zeroizing::new(text.to_owned());
    run_on_main_sync(app, move |_mtm| {
        autoreleasepool(|_| {
            let pb = NSPasteboard::generalPasteboard();
            let _ = pb.clearContents();
            let item = build_ephemeral_pasteboard_item(owned.as_str());
            let obj: objc2::rc::Retained<ProtocolObject<dyn NSPasteboardWriting>> =
                ProtocolObject::from_retained(item);
            let objects = NSArray::from_retained_slice(&[obj]);
            pb.writeObjects(&objects)
        })
    })
    .unwrap_or(false)
}

fn write_ephemeral_raw(app: &AppHandle, text: &str) -> CommandResult<()> {
    #[cfg(target_os = "macos")]
    if write_ephemeral_macos(app, text) {
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    write_raw_cmd(text)
}

fn clear_clipboard_raw(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let cleared = run_on_main_sync(app, |_mtm| {
            objc2::rc::autoreleasepool(|_| {
                let _ = objc2_app_kit::NSPasteboard::generalPasteboard().clearContents();
            });
        });
        if cleared.is_some() {
            return;
        }
        let _ = write_raw_cmd("");
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        let _ = write_raw_cmd("");
    }
}

fn write_raw_cmd(text: &str) -> CommandResult<()> {
    use std::io::Write;

    #[cfg(target_os = "macos")]
    let tries: &[(&str, &[&str])] = &[("/usr/bin/pbcopy", &[])];
    #[cfg(not(target_os = "macos"))]
    let tries = linux_commands(ClipboardOp::Write);
    for (cmd, args) in tries.iter().copied() {
        let mut command = Command::new(cmd);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "macos")]
        command.env("LC_CTYPE", "UTF-8");
        let Ok(mut child) = command.spawn() else {
            continue;
        };
        let written = child
            .stdin
            .take()
            .is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
        if child.wait().is_ok_and(|s| s.success()) && written {
            return Ok(());
        }
    }
    Err(CommandError::new(Code::Clipboard))
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
