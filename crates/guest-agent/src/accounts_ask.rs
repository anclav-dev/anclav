//! The host's asks about the harnesses' accounts (ADR 0010), on a lane of
//! their own: each runs in a child of this binary as the profile's user
//! (`accounts`), killed at its deadline. The agent itself never opens the
//! tools' files, and the journal gets the ask's kind only.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{AccountAnswer, AccountAsk};
use anclav_guest_protocol::{GuestMessage, send};
use anyhow::{Context, Result, bail};
use vsock::VsockStream;

use crate::accounts::ACCOUNTS_ARG;
use crate::as_user::AsUser;
use crate::work::{Deadline, Lane, output_by};

/// A few small files read, or one removed. The host waits a little longer.
const LIMIT: Duration = Duration::from_secs(20);

pub struct Accounts {
    user: AsUser,
    lane: Lane,
    writer: Arc<Mutex<VsockStream>>,
}

impl Accounts {
    pub fn new(user: &str, writer: &Arc<Mutex<VsockStream>>) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            user: AsUser::new(user)?,
            lane: Lane::new("accounts-lane")?,
            writer: Arc::clone(writer),
        }))
    }

    /// Queues `ask`; its outcome goes to the host as `request`'s answer.
    pub fn ask(self: &Arc<Self>, request: u64, ask: AccountAsk) {
        let (what, failed) = match ask {
            AccountAsk::Read { .. } => ("accounts read", "the machine could not tell who is signed in"),
            AccountAsk::SignOut { .. } => ("accounts sign out", "the machine could not forget the sign-in"),
        };
        let me = Arc::clone(self);
        self.lane.push(what, LIMIT, move |deadline| {
            let done = me.as_user(&ask, deadline);
            let result = match &done {
                Ok(answer) => Ok(answer.clone()),
                Err(_) => Err(failed.to_owned()),
            };
            let mut w = me.writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send(&mut *w, &GuestMessage::Accounts { request, result });
            done.map(drop)
        });
    }

    fn as_user(&self, ask: &AccountAsk, deadline: &Deadline) -> Result<AccountAnswer> {
        let input = serde_json::to_vec(ask)?;
        let out = output_by(&mut self.user.this([ACCOUNTS_ARG]), Some(input), deadline)
            .context("run the accounts child")?;
        if !out.status.success() {
            bail!("the accounts child failed");
        }
        let said: Result<AccountAnswer, String> =
            serde_json::from_slice(&out.stdout).context("read the accounts child")?;
        // The child's words are fixed ones; the journal keeps only that it failed.
        said.map_err(|_| anyhow::anyhow!("the accounts child refused"))
    }
}
