//! Direct RFB Vault Paste into the profile's guest browser over `<run_dir>/view.sock`.
//!
//! Security invariant: secrets NEVER touch the host OS clipboard and are NEVER
//! returned to `WebView` JavaScript. They travel directly from encrypted host
//! memory (`Zeroizing<String>`) over RFB `ClientCutText` -> `Control+v` ->
//! immediate `ClientCutText("")` clear of the guest X11 clipboard.

use std::path::Path;
use std::thread;
use std::time::Duration;

use anclav_app::MachineRuntime;
use anclav_vmm_client::rfb::RfbSession;
use crate::{AppHandle, WebviewWindow};
use zeroize::Zeroizing;

use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profile_vault::{ensure_vault_scope, entry_id as parse_entry_id, now_unix};

const CLIPBOARD_SETTLE: Duration = Duration::from_millis(30);
const PASTE_SETTLE: Duration = Duration::from_millis(80);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasteField {
    Username,
    Secret,
    Totp,
}

pub(crate) fn parse_paste_field(raw: &str) -> CommandResult<PasteField> {
    match raw {
        "username" => Ok(PasteField::Username),
        "secret" => Ok(PasteField::Secret),
        "totp" => Ok(PasteField::Totp),
        _ => Err(CommandError::new(Code::VaultValue).with("why", "invalidField")),
    }
}

/// Transfers `value` directly into the focused input inside the guest browser
/// via RFB `ClientCutText` -> `Control+v` -> immediate `ClientCutText("")`.
/// Always attempts to clear the guest X11 clipboard even if the keystroke fails.
pub(crate) fn paste_secret_over_rfb(socket: &Path, value: &str) -> CommandResult<()> {
    if value.is_empty() {
        return Ok(());
    }
    let mut session = RfbSession::connect(socket).map_err(CommandError::failed)?;
    let set_res = session.clipboard_set(value);
    let paste_res = if set_res.is_ok() {
        thread::sleep(CLIPBOARD_SETTLE);
        let res = session.press_key("Control+v");
        if res.is_ok() {
            thread::sleep(PASTE_SETTLE);
        }
        res
    } else {
        Ok(())
    };
    let clear_res = session.clipboard_set("");
    set_res.map_err(CommandError::failed)?;
    paste_res.map_err(CommandError::failed)?;
    clear_res.map_err(CommandError::failed)?;
    Ok(())
}

/// Pastes a Vault field (`"username"`, `"secret"`, or `"totp"`) directly into
/// the profile's guest browser over RFB without touching the host clipboard or
/// exposing the secret to `WebView` JS.
#[tauri::command]
pub async fn paste_vault_field_to_browser(
    app: AppHandle,
    window: WebviewWindow,
    profile_id: String,
    entry_id: String,
    field: String,
) -> CommandResult<()> {
    ensure_vault_scope(window.label(), &profile_id)?;
    let kind = parse_paste_field(&field)?;
    off_main::run(app, move |_, shared| {
        shared.core.prepare_secrets();
        let profile = shared.core.profile(&profile_id)?;
        let pid = profile.id;
        let eid = parse_entry_id(&entry_id)?;
        let value: Zeroizing<String> = match kind {
            PasteField::Username => {
                let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
                Zeroizing::new(entry.username)
            }
            PasteField::Secret => {
                let entry = shared.core.profile_vault().reveal(&pid, &eid)?;
                entry.secret.into_zeroizing()
            }
            PasteField::Totp => {
                let code = shared.core.profile_vault().totp_code(&pid, &eid, now_unix())?;
                Zeroizing::new(code.code)
            }
        };
        let socket = shared.core.runtime.view_socket(&pid);
        paste_secret_over_rfb(&socket, &value)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    use super::*;

    const CONTROL_L: u32 = 0xffe3;

    #[derive(Debug, PartialEq, Eq)]
    enum RfbEvent {
        CutText(String),
        Key { down: bool, sym: u32 },
    }

    #[test]
    fn paste_field_validation_accepts_only_username_secret_totp() {
        assert_eq!(parse_paste_field("username").unwrap(), PasteField::Username);
        assert_eq!(parse_paste_field("secret").unwrap(), PasteField::Secret);
        assert_eq!(parse_paste_field("totp").unwrap(), PasteField::Totp);
        for bad in ["", "notes", "password", "SECRET", "totp ", "other"] {
            let err = parse_paste_field(bad).unwrap_err();
            assert_eq!(err.code, Code::VaultValue, "field={bad:?}");
            assert_eq!(err.params.get("why").map(String::as_str), Some("invalidField"));
        }
    }

    #[test]
    fn vault_scope_prevents_cross_profile_browser_paste() {
        assert!(ensure_vault_scope("main", "alpha").is_ok());
        assert!(ensure_vault_scope("browser-alpha", "alpha").is_ok());
        assert_eq!(
            ensure_vault_scope("browser-alpha", "beta").unwrap_err().code,
            Code::Internal
        );
        assert_eq!(
            ensure_vault_scope("terminal-alpha", "alpha").unwrap_err().code,
            Code::Internal
        );
    }

    #[test]
    fn direct_rfb_paste_sends_cut_text_ctrl_v_then_clears_guest_clipboard() {
        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("view.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            // RFB 3.8 handshake (SecurityType None = 1).
            s.write_all(b"RFB 003.008\n").unwrap();
            let mut client_ver = [0u8; 12];
            s.read_exact(&mut client_ver).unwrap();
            s.write_all(&[1, 1]).unwrap();
            let mut chosen = [0u8; 1];
            s.read_exact(&mut chosen).unwrap();
            assert_eq!(chosen, [1]);
            s.write_all(&[0, 0, 0, 0]).unwrap();
            let mut shared = [0u8; 1];
            s.read_exact(&mut shared).unwrap();
            assert_eq!(shared, [1]);
            // ServerInit: 800x600, 16-byte pixel format, name_len=0.
            let mut init = [0u8; 24];
            init[0..2].copy_from_slice(&800u16.to_be_bytes());
            init[2..4].copy_from_slice(&600u16.to_be_bytes());
            s.write_all(&init).unwrap();

            let mut events = Vec::new();
            let mut msg_type = [0u8; 1];
            while s.read_exact(&mut msg_type).is_ok() {
                match msg_type[0] {
                    0 => {
                        let mut body = [0u8; 19];
                        s.read_exact(&mut body).unwrap();
                    }
                    2 => {
                        let mut hdr = [0u8; 3];
                        s.read_exact(&mut hdr).unwrap();
                        let count = usize::from(u16::from_be_bytes([hdr[1], hdr[2]]));
                        let mut encs = vec![0u8; count * 4];
                        s.read_exact(&mut encs).unwrap();
                    }
                    4 => {
                        let mut body = [0u8; 7];
                        s.read_exact(&mut body).unwrap();
                        let down = body[0] != 0;
                        let sym = u32::from_be_bytes([body[3], body[4], body[5], body[6]]);
                        events.push(RfbEvent::Key { down, sym });
                    }
                    6 => {
                        let mut hdr = [0u8; 7];
                        s.read_exact(&mut hdr).unwrap();
                        let len =
                            usize::try_from(u32::from_be_bytes([hdr[3], hdr[4], hdr[5], hdr[6]])).unwrap();
                        let mut data = vec![0u8; len];
                        s.read_exact(&mut data).unwrap();
                        events.push(RfbEvent::CutText(String::from_utf8(data).unwrap()));
                    }
                    other => {
                        assert_eq!(other, 0, "unexpected RFB message type {other}");
                    }
                }
            }
            events
        });

        paste_secret_over_rfb(&sock_path, "s3cr3t-pass").unwrap();
        let events = server.join().unwrap();
        assert_eq!(
            events,
            vec![
                RfbEvent::CutText("s3cr3t-pass".to_owned()),
                RfbEvent::Key {
                    down: true,
                    sym: CONTROL_L,
                },
                RfbEvent::Key {
                    down: true,
                    sym: u32::from(b'v'),
                },
                RfbEvent::Key {
                    down: false,
                    sym: u32::from(b'v'),
                },
                RfbEvent::Key {
                    down: false,
                    sym: CONTROL_L,
                },
                RfbEvent::CutText(String::new()),
            ]
        );
    }
}
