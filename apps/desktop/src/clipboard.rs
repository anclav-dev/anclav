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
use tauri::AppHandle;
use zeroize::Zeroizing;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;

/// Duration before an ephemeral secret copied from the Profile Vault is cleared.
pub const SECRET_CLIPBOARD_TTL: Duration = Duration::from_secs(30);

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

pub fn read() -> CommandResult<String> {
    read_zeroizing().map(|mut z| std::mem::take(&mut *z))
}

/// Reads clipboard text into a zeroizing buffer so temporary copies of secrets
/// read during expiry or panic-lock checks are wiped on drop.
fn read_zeroizing() -> CommandResult<Zeroizing<String>> {
    #[cfg(target_os = "macos")]
    let tries: &[(&str, &[&str])] = &[("/usr/bin/pbpaste", &[])];
    #[cfg(not(target_os = "macos"))]
    let tries: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-selection", "clipboard", "-o"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    for (cmd, args) in tries {
        let mut command = Command::new(cmd);
        command.args(*args);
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
    let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    write_raw_cmd(text)?;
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
    let expected_hash = sha256_hex(text.as_bytes());
    let generation = {
        let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
        write_ephemeral_raw(app, text)?;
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
            let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
            clear_if_matching(
                &mut state,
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
    let mut state = CLIPBOARD_STATE.lock().unwrap_or_else(PoisonError::into_inner);
    clear_last_ephemeral(&mut state, || read_zeroizing().ok(), || clear_clipboard_raw(app));
}

fn clear_last_ephemeral(
    state: &mut ClipboardState,
    read_current: impl FnOnce() -> Option<Zeroizing<String>>,
    clear_clipboard: impl FnOnce(),
) -> bool {
    let Some((expected_gen, expected_hash)) = state.last_ephemeral.take() else {
        return false;
    };
    clear_if_matching(state, expected_gen, &expected_hash, read_current, clear_clipboard)
}

fn clear_if_matching(
    state: &mut ClipboardState,
    expected_gen: u64,
    expected_hash: &str,
    read_current: impl FnOnce() -> Option<Zeroizing<String>>,
    clear_clipboard: impl FnOnce(),
) -> bool {
    if state.generation != expected_gen {
        return false;
    }
    let current = read_current();
    if should_clear(
        state.generation,
        expected_gen,
        current.as_deref().map(String::as_str),
        expected_hash,
    ) {
        clear_clipboard();
        state.generation = state.generation.wrapping_add(1);
        state.last_ephemeral = None;
        return true;
    }
    false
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
    let tries: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard", "-i"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for (cmd, args) in tries {
        let mut command = Command::new(cmd);
        command
            .args(*args)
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
mod tests {
    use super::*;

    #[test]
    fn ephemeral_clear_guard_requires_matching_generation_and_digest() {
        let secret = "cookie-secret-json";
        let digest = sha256_hex(secret.as_bytes());
        assert!(should_clear(5, 5, Some(secret), &digest));
        assert!(!should_clear(6, 5, Some(secret), &digest));
        assert!(!should_clear(5, 5, Some("user copied something else"), &digest));
        assert!(!should_clear(5, 5, None, &digest));
    }

    #[test]
    fn clear_last_ephemeral_respects_digest_and_generation() {
        let secret = "vault-secret-pw";
        let digest = sha256_hex(secret.as_bytes());
        let mut state = ClipboardState {
            generation: 3,
            last_ephemeral: Some((3, digest.clone())),
        };
        let mut cleared = false;
        assert!(clear_last_ephemeral(
            &mut state,
            || Some(Zeroizing::new(secret.to_owned())),
            || cleared = true,
        ));
        assert!(cleared);
        assert_eq!(state.generation, 4);
        assert!(state.last_ephemeral.is_none());

        // User replaced clipboard before panic lock -> must NOT wipe user's clipboard.
        let mut state2 = ClipboardState {
            generation: 7,
            last_ephemeral: Some((7, digest)),
        };
        let mut cleared2 = false;
        assert!(!clear_last_ephemeral(
            &mut state2,
            || Some(Zeroizing::new("other user text".to_owned())),
            || cleared2 = true,
        ));
        assert!(!cleared2);
        assert!(state2.last_ephemeral.is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ephemeral_pasteboard_item_marks_concealed_and_transient_types() {
        objc2::rc::autoreleasepool(|_| {
            let item = build_ephemeral_pasteboard_item("ephemeral-secret");
            let types: Vec<String> = item.types().iter().map(|s| s.to_string()).collect();
            assert!(types.iter().any(|t| t == PASTEBOARD_UTF8_TYPE), "{types:?}");
            assert!(types.iter().any(|t| t == PASTEBOARD_CONCEALED_TYPE), "{types:?}");
            assert!(types.iter().any(|t| t == PASTEBOARD_TRANSIENT_TYPE), "{types:?}");
        });
    }
}
