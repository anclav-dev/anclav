//! A shell in a machine: the profile's terminals (ssh in a pseudo-terminal, its
//! output streamed to the window that shows it, `terminal_screen`), the ssh
//! command to copy, and the same command opened in the system's Terminal. The
//! main window reaches any profile's shells; a terminal window only its own
//! first one.
//!
//! A profile has a first terminal — the one its own window shows, text typed
//! for it goes to and a sign-in runs in — and the main window may open more
//! beside it, each a tab of its own (`slot` 2, 3…).

use std::sync::{Arc, OnceLock};

use anclav_ssh::GUEST_TERM;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::Shared;
use crate::bridge::{self, Input, WhenFull};
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::terminal_screen::{Attach, Shown, Sink};
use crate::terminal_window;

/// The most output one message carries.
const READ_CHUNK: usize = 64 * 1024;

/// What the page's terminal receives, in order.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TerminalEvent {
    /// Output bytes, base64.
    Output { data: String },
    /// The profile's terminal window took the shell over.
    Away,
    /// ssh ended; its exit code when it has one.
    Exit { code: Option<u32> },
}

impl From<Shown> for TerminalEvent {
    fn from(shown: Shown) -> Self {
        match shown {
            Shown::Output(bytes) => Self::Output {
                data: bridge::encode(&bytes),
            },
            Shown::Away => Self::Away,
            Shown::Exit(code) => Self::Exit { code },
        }
    }
}

/// The shell a window asked for.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub terminal: u64,
    /// It is shown in the profile's terminal window, not here.
    pub away: bool,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn sink(events: Channel<TerminalEvent>) -> Sink {
    Box::new(move |shown| events.send(shown.into()).is_ok())
}

/// How the app names a profile's terminal among its shells: the profile's id
/// for the first, `<id>#<slot>` for each further one (a profile's id has no
/// `#`).
pub fn screen_of(id: &str, slot: Option<u32>) -> String {
    match slot {
        Some(n) if n > 1 => format!("{id}#{n}"),
        _ => id.to_owned(),
    }
}

/// The profile's shell in `slot` (its first when none), shown in the calling
/// window: the one that runs (with what it showed lately), or a new one. The
/// main window leaves a shell its terminal window shows there; a terminal
/// window shows only the first.
#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    slot: Option<u32>,
    cols: u16,
    rows: u16,
    events: Channel<TerminalEvent>,
) -> CommandResult<Opened> {
    let main = terminal_window::may_reach(window.label(), &id)?;
    let screen = screen_of(&id, slot);
    if !main && screen != id {
        return Err(CommandError::new(Code::Internal));
    }
    let label = window.label().to_owned();
    off_main::run(app, move |app, shared| {
        let _one = shared.screens.opening();
        // Used by a new shell only; a shell that runs drops it.
        let greeting = shared.screens.greetings.take(&screen);
        let opened = match shared.screens.attach(&screen, &label, main, sink(events.clone())) {
            Attach::Shown(terminal) => Opened {
                terminal,
                away: false,
            },
            Attach::Away(terminal) => Opened { terminal, away: true },
            Attach::Missing => {
                let shell = Shell {
                    id: &id,
                    screen: &screen,
                    window: &label,
                };
                let terminal = open(app, shared, &shell, size(cols, rows), sink(events), greeting)?;
                Opened {
                    terminal,
                    away: false,
                }
            }
        };
        if !main {
            terminal_window::moved(app, &id, true);
        }
        Ok(opened)
    })
    .await
}

/// A shell to start: its profile, its name among the app's shells
/// ([`screen_of`]) and the window that shows it.
struct Shell<'a> {
    id: &'a str,
    screen: &'a str,
    window: &'a str,
}

fn open(
    app: &AppHandle,
    shared: &Shared,
    shell: &Shell<'_>,
    size: PtySize,
    sink: Sink,
    greeting: Option<String>,
) -> CommandResult<u64> {
    let profile = shared.core.profile(shell.id)?;
    let args = shared.core.login(&profile)?.args(&[])?;
    let pair = native_pty_system().openpty(size).map_err(CommandError::failed)?;
    let mut cmd = CommandBuilder::new("ssh");
    cmd.args(&args);
    cmd.env("TERM", GUEST_TERM);
    let mut child = pair.slave.spawn_command(cmd).map_err(CommandError::failed)?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(CommandError::failed)?;
    let writer = pair.master.take_writer().map_err(CommandError::failed)?;
    let master = pair.master;
    let resize = Box::new(move |size| {
        let _ = master.resize(size);
    });
    let mut end_killer = child.clone_killer();
    // The shell's key, known once it is added.
    let ends: Arc<OnceLock<u64>> = Arc::default();
    let end = {
        let (app, ends) = (app.clone(), Arc::clone(&ends));
        Box::new(move || {
            let _ = end_killer.kill();
            // Output held for a window that draws no more must not keep the
            // shell from ending: it is read to the end.
            if let Some(key) = ends.get() {
                app.state::<Shared>().screens.ending(*key);
            }
        })
    };
    // The page's commands reach the shell by its profile; the screens keep it by its name.
    let owner = profile.id.to_string();
    let screen = shell.screen.to_owned();
    let key = match shared
        .terminals
        .add(&owner, writer, Some(resize), end, WhenFull::Wait)
    {
        Ok(key) => key,
        Err(e) => {
            let _ = child.kill();
            return Err(e);
        }
    };
    let _ = ends.set(key);
    shared.screens.add(&screen, key, shell.window, sink);
    // The page's greeting is the screen's first output, kept with the shell's
    // past; it goes nowhere near the machine.
    if let Some(greeting) = greeting {
        shared.screens.output(&screen, key, greeting.as_bytes());
    }
    // What the page typed before the shell existed goes first.
    if let Some(typed) = shared.screens.take_typed(&screen) {
        let _ = shared.terminals.send(key, Input::Bytes(typed.into_bytes()));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let shared = app.state::<Shared>();
        // A window that goes away leaves the shell running: another may show
        // it. It ends with the machine, the person, or the app.
        bridge::pump_merged(reader, READ_CHUNK, |data| {
            shared.screens.output(&screen, key, data);
            shared.screens.wait_drawn(&screen, key);
            true
        });
        let code = child.wait().ok().map(|s| s.exit_code());
        shared.screens.ended(&screen, key, code);
        shared.terminals.forget(key);
        let _ = app.emit_to(crate::window::MAIN, terminal_window::ENDED_EVENT, &screen);
    });
    Ok(key)
}

/// The profile a terminal command of `window` may act on: any for the main
/// window, its own for a terminal window.
fn scope(window: &WebviewWindow) -> CommandResult<Option<String>> {
    match terminal_window::profile_of(window.label()) {
        Some(id) => Ok(Some(id.to_owned())),
        None if window.label() == crate::window::MAIN => Ok(None),
        None => Err(CommandError::new(Code::Internal)),
    }
}

/// Keys from the page. The page sends the next ones once these are queued.
#[tauri::command]
pub async fn terminal_write(
    app: AppHandle,
    window: WebviewWindow,
    terminal: u64,
    data: String,
) -> CommandResult<()> {
    let scope = scope(&window)?;
    off_main::run(app, move |_, shared| {
        let keys = Input::Bytes(data.into_bytes());
        match scope {
            Some(id) => shared.terminals.send_as(&id, terminal, keys),
            None => shared.terminals.send(terminal, keys),
        }
    })
    .await
}

/// The window drew `bytes` of the shell's output: more may be read
/// (`terminal_screen`'s pacing).
#[tauri::command]
pub async fn terminal_drawn(
    app: AppHandle,
    window: WebviewWindow,
    terminal: u64,
    bytes: usize,
) -> CommandResult<()> {
    let label = window.label().to_owned();
    off_main::run(app, move |_, shared| {
        shared.screens.drawn(&label, terminal, bytes);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn terminal_resize(
    app: AppHandle,
    window: WebviewWindow,
    terminal: u64,
    cols: u16,
    rows: u16,
) -> CommandResult<()> {
    let scope = scope(&window)?;
    off_main::run(app, move |_, shared| {
        let new = Input::Size(size(cols, rows));
        // A shell that ended has no size to keep.
        let _ = match scope {
            Some(id) => shared.terminals.send_as(&id, terminal, new),
            None => shared.terminals.send(terminal, new),
        };
        Ok(())
    })
    .await
}

/// Ends the shell (the person closed it).
#[tauri::command]
pub async fn terminal_close(app: AppHandle, window: WebviewWindow, terminal: u64) -> CommandResult<()> {
    let scope = scope(&window)?;
    off_main::run(app, move |_, shared| {
        match scope {
            Some(id) => shared.terminals.close_as(&id, terminal),
            None => shared.terminals.close(terminal),
        }
        Ok(())
    })
    .await
}

/// Keeps the greeting the page made for the profile's next new shell in `slot`
/// (drawn on its screen before the shell's own output; never sent to the
/// machine).
#[tauri::command]
pub async fn terminal_greeting(
    app: AppHandle,
    id: String,
    slot: Option<u32>,
    text: String,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        shared.screens.greetings.keep(&screen_of(&id, slot), &text);
        Ok(())
    })
    .await
}

/// Types `text` into the profile's shell, wherever it is shown, or keeps it for
/// the next one to start.
#[tauri::command]
pub async fn terminal_type(app: AppHandle, id: String, text: String) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let running = shared.screens.key(&id);
        let sent = running.is_some_and(|key| {
            shared
                .terminals
                .send(key, Input::Bytes(text.clone().into_bytes()))
                .is_ok()
        });
        if !sent {
            shared.screens.keep_typed(&id, &text);
        }
        Ok(())
    })
    .await
}

/// A window's page loaded anew: the shells it showed are gone from its memory.
/// The main window's end (with those shown nowhere) rather than run on unseen;
/// a terminal window takes its own back as it loads.
pub fn page_loaded(window: &WebviewWindow) {
    if window.label() != crate::window::MAIN {
        return;
    }
    let shared = window.state::<Shared>();
    for key in shared.screens.unseen_or_shown_in(crate::window::MAIN) {
        shared.terminals.close(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_carry_their_kind_for_the_page() {
        let out = serde_json::to_value(TerminalEvent::from(Shown::Output(b"hi".to_vec()))).unwrap();
        assert_eq!(out, serde_json::json!({"kind": "output", "data": "aGk="}));
        let end = serde_json::to_value(TerminalEvent::Exit { code: Some(0) }).unwrap();
        assert_eq!(end, serde_json::json!({"kind": "exit", "code": 0}));
        assert_eq!(
            serde_json::to_value(TerminalEvent::Away).unwrap(),
            serde_json::json!({"kind": "away"})
        );
        assert_eq!(size(0, 0).cols, 1, "a hidden terminal has no zero size");
    }

    #[test]
    fn a_profiles_first_terminal_is_named_by_the_profile_and_the_others_by_their_slot() {
        assert_eq!(screen_of("work", None), "work");
        assert_eq!(screen_of("work", Some(1)), "work");
        assert_eq!(screen_of("work", Some(0)), "work");
        assert_eq!(screen_of("work", Some(3)), "work#3");
    }
}
