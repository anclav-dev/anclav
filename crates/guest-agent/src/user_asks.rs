//! The host's asks that run as the profile's user: the machine's files
//! (ADR 0017) and the harnesses' accounts (ADR 0010), each on its own lanes.
//! Without the user's account neither can run, and each ask is refused.

use std::sync::{Arc, Mutex, PoisonError};

use anclav_domain::FileRefusal;
use anclav_guest_protocol::{GuestMessage, HostMessage, send};
use anyhow::Result;
use vsock::VsockStream;

use crate::accounts_ask::Accounts;
use crate::activity::Activity;
use crate::files::Files;
use crate::mcp_wiring::HarnessWiringState;

pub struct UserAsks {
    files: Option<Arc<Files>>,
    accounts: Option<Arc<Accounts>>,
    writer: Arc<Mutex<VsockStream>>,
}

impl UserAsks {
    pub fn new(
        user: &str,
        writer: &Arc<Mutex<VsockStream>>,
        activity: &Arc<Activity>,
        wiring: &Arc<Mutex<HarnessWiringState>>,
    ) -> Self {
        Self {
            files: Files::new(user, writer, activity)
                .inspect_err(|e| eprintln!("guest-agent: no files: {e:#}"))
                .ok(),
            accounts: Accounts::new(user, writer, wiring)
                .inspect_err(|e| eprintln!("guest-agent: no accounts: {e:#}"))
                .ok(),
            writer: Arc::clone(writer),
        }
    }

    /// Sweeps the account folders earlier removals set aside (ADR 0037).
    pub fn sweep_accounts(&self) {
        if let Some(a) = &self.accounts {
            a.sweep();
        }
    }

    /// Hands `message` to its lane, or refuses it at once. Any other message
    /// is not one of these and is left alone.
    pub fn ask(&self, message: HostMessage) -> Result<()> {
        let refused = match message {
            HostMessage::Files { request, ask } => match &self.files {
                Some(f) => {
                    f.ask(request, ask);
                    return Ok(());
                }
                None => GuestMessage::Files {
                    request,
                    result: Err(FileRefusal::Failed),
                },
            },
            HostMessage::Accounts { request, ask } => match &self.accounts {
                Some(a) => {
                    a.ask(request, ask);
                    return Ok(());
                }
                None => GuestMessage::Accounts {
                    request,
                    result: Err("the machine could not tell who is signed in".to_owned()),
                },
            },
            _ => return Ok(()),
        };
        let mut w = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        send(&mut *w, &refused)?;
        Ok(())
    }
}
