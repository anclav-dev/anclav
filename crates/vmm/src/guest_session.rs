//! Per-connection guest agent handshake and message dispatch loop.

use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use anclav_domain::{Fault, HarnessStageAnswer, TabsReceiver};
use anclav_guest_protocol::{
    BrowserState, GuestMessage, PROTOCOL_VERSION, WireError, recv_guest, recv_hello,
};
use anclav_vmm_protocol::Phase;

use crate::status::StatusBoard;

use super::{AgentLink, Answer, Configure, Use, WRITE_TIMEOUT};

pub(super) fn session(
    conn: &UnixStream,
    board: &Arc<StatusBoard>,
    link: &AgentLink,
    used: &Use,
    configure: &Configure,
) -> Result<(), WireError> {
    let mut reader = BufReader::new(conn.try_clone()?);
    let writer = conn.try_clone()?;
    let _ = writer.set_write_timeout(Some(WRITE_TIMEOUT));
    let (
        GuestMessage::Hello {
            protocol,
            applied_revision,
            sets_clock,
            moves_files,
            ..
        },
        caps,
    ) = recv_hello(&mut reader)?
    else {
        board.fail(Fault::AgentSilent, "guest agent did not say hello");
        return Ok(());
    };
    if protocol != PROTOCOL_VERSION {
        board.fail(
            Fault::AgentProtocol,
            &format!("guest agent speaks protocol {protocol}, host {PROTOCOL_VERSION}"),
        );
        return Ok(());
    }
    board.set(Phase::Booting, |s| s.applied_revision = applied_revision);
    // A new agent trusts nothing until it says so.
    used.trusted.store(false, Ordering::Release);
    link.connected(writer, configure)?;
    link.sets_clock.store(sets_clock, Ordering::Release);
    link.moves_files.store(moves_files, Ordering::Release);
    link.set_capabilities(caps);
    // Watched before this agent connected: it samples from now on.
    if let Some(ask) = link.processes.wanted() {
        link.tell(&ask);
    }
    // This connection's pictures of the browser's tabs.
    let mut tabs = TabsReceiver::default();
    loop {
        let Some(message) = recv_guest(&mut reader)? else {
            continue;
        };
        match message {
            GuestMessage::Applied { revision } => {
                board.set(Phase::Applied, |s| s.applied_revision = Some(revision));
            }
            // Sent on `Ready` so a right clock is not stepped back by start-up time.
            GuestMessage::Ready => {
                board.set(Phase::Ready, |_| {});
                used.idle.ready();
                link.set_clock();
            }
            // Legacy binary busy / duplicate Hello: decoded for wire compatibility only.
            GuestMessage::Activity { .. } | GuestMessage::Hello { .. } => {}
            GuestMessage::Trusted => used.trusted.store(true, Ordering::Release),
            // The guest's words: the log's only, never the person's.
            GuestMessage::Failed { error } => board.fail(Fault::AgentFailed, &error),
            GuestMessage::Browser { state } => {
                used.idle
                    .set_browser_running(matches!(state, BrowserState::Running { .. }));
                board.set_browser(state);
            }
            GuestMessage::Done { request, result } => {
                board.set_install(None);
                link.answered(request, Answer::Done(result));
            }
            GuestMessage::HarnessStage { request, result } => {
                if result.is_err() || matches!(result, Ok(HarnessStageAnswer::Installed { .. })) {
                    board.set_install(None);
                }
                link.answered(request, Answer::HarnessStage(result));
            }
            GuestMessage::Progress { progress, .. } => board.set_install(Some(progress)),
            GuestMessage::BrowserData { request, result } => link.answered(request, Answer::Data(result)),
            GuestMessage::BrowserAddon { request, result } => link.answered(request, Answer::Addon(result)),
            GuestMessage::Models { request, result } => link.answered(request, Answer::Models(result)),
            GuestMessage::Files { request, result } => link.answered(request, Answer::Files(result)),
            GuestMessage::Accounts { request, result } => link.answered(request, Answer::Accounts(result)),
            GuestMessage::Processes { sample } => link.processes.sample(sample),
            GuestMessage::Signalled { request, result } => link.answered(request, Answer::Signalled(result)),
            GuestMessage::Ports { ports } => used.ports.update_detected(ports),
            GuestMessage::Tabs { update } => board.set_tabs(tabs.take(update)),
        }
    }
}
