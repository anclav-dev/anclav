//! The host's asks about the harnesses' accounts (ADR 0010), on a lane of
//! their own: each runs in a child of this binary as the profile's user
//! (`accounts`), killed at its deadline. The agent itself never opens the
//! tools' files, and the journal gets the ask's kind only.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anclav_domain::{AccountAnswer, AccountAsk, BootAccounts, SettledSet};
use anclav_guest_protocol::{GuestMessage, send};
use anyhow::{Context, Result, bail};
use vsock::VsockStream;

use crate::accounts::ACCOUNTS_ARG;
use crate::as_user::AsUser;
use crate::mcp_wiring::{self, HarnessWiringState};
use crate::work::{Deadline, Lane, output_by};

/// A few small files read, or one removed. The host waits a little longer.
const LIMIT: Duration = Duration::from_secs(20);
/// A sweep removes whole folders of history: it has its own, longer time.
const SWEEP_LIMIT: Duration = Duration::from_secs(10 * 60);

pub struct Accounts {
    user: AsUser,
    user_name: String,
    lane: Lane,
    /// Sweeps run apart, so a long one never holds up a read.
    sweep_lane: Lane,
    writer: Arc<Mutex<VsockStream>>,
    wiring: Arc<Mutex<HarnessWiringState>>,
}

impl Accounts {
    pub fn new(
        user: &str,
        writer: &Arc<Mutex<VsockStream>>,
        wiring: &Arc<Mutex<HarnessWiringState>>,
    ) -> Result<Arc<Self>> {
        Ok(Arc::new(Self {
            user: AsUser::new(user)?,
            user_name: user.to_owned(),
            lane: Lane::new("accounts-lane")?,
            sweep_lane: Lane::new("accounts-sweep")?,
            writer: Arc::clone(writer),
            wiring: Arc::clone(wiring),
        }))
    }

    /// Queues `ask`; its outcome goes to the host as `request`'s answer.
    pub fn ask(self: &Arc<Self>, request: u64, ask: AccountAsk) {
        let (what, failed) = match ask {
            AccountAsk::Read { .. } => ("accounts read", "the machine could not tell who is signed in"),
            AccountAsk::SignOut { .. } => ("accounts sign out", "the machine could not forget the sign-in"),
            AccountAsk::Settle { .. } => ("accounts settle", "the machine could not settle the accounts"),
            AccountAsk::Sweep => ("accounts sweep", "the machine could not sweep the accounts"),
        };
        // A removal leaves its folder to sweep, off this ask's time.
        let then_sweep = match &ask {
            AccountAsk::Settle { sets, forget } => *forget || sets.iter().any(|s| !s.remove.is_empty()),
            _ => false,
        };
        let is_settle = matches!(ask, AccountAsk::Settle { .. });
        let me = Arc::clone(self);
        self.lane.push(what, LIMIT, move |deadline| {
            let done = me.as_user(&ask, deadline);
            if is_settle && matches!(done, Ok(AccountAnswer::Settled)) {
                let state = me.wiring.lock().unwrap_or_else(PoisonError::into_inner);
                if state.is_computer_tools_enabled()
                    && let Err(e) = mcp_wiring::sync_claude_for_user(&me.user_name, true)
                {
                    eprintln!("guest-agent: computer tools MCP wiring after settle: {e:#}");
                }
            }
            let result = match &done {
                Ok(answer) => Ok(answer.clone()),
                Err(_) => Err(failed.to_owned()),
            };
            let mut w = me.writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = send(&mut *w, &GuestMessage::Accounts { request, result });
            drop(w);
            if then_sweep && matches!(done, Ok(AccountAnswer::Settled)) {
                me.sweep();
            }
            done.map(drop)
        });
    }

    /// Queues the sweep of the account folders removals set aside; one cut
    /// short is taken up by the next (each start asks for one).
    pub fn sweep(self: &Arc<Self>) {
        let me = Arc::clone(self);
        self.sweep_lane
            .push("accounts sweep", SWEEP_LIMIT, move |deadline| {
                me.as_user(&AccountAsk::Sweep, deadline).map(drop)
            });
    }

    fn as_user(&self, ask: &AccountAsk, deadline: &Deadline) -> Result<AccountAnswer> {
        ask_as(&self.user, ask, deadline)
    }
}

/// Before the sessions start on a run boot: the folders and pointers of the
/// profile's accounts made (ADR 0037); nothing is removed unless `forget`
/// (a copy's first start, which removes the accounts it did not take). Where
/// that fails, the tools are pointed at their own place (the first account),
/// never left on an account the copy did not take. Failures are logged.
pub fn settle_at_boot(user: &str, boot: BootAccounts) {
    let Ok(me) = AsUser::new(user).inspect_err(|e| eprintln!("guest-agent: accounts settle: {e:#}")) else {
        return;
    };
    let ask = AccountAsk::Settle {
        sets: boot.sets.clone(),
        forget: boot.forget,
    };
    match ask_as(&me, &ask, &Deadline::after(LIMIT)) {
        Ok(AccountAnswer::Settled) => return,
        Ok(_) => eprintln!("guest-agent: accounts settle: refused"),
        Err(e) => eprintln!("guest-agent: accounts settle: {e:#}"),
    }
    if boot.forget {
        let first_only: Vec<SettledSet> = boot.sets.into_iter().filter(|s| s.slots.is_empty()).collect();
        let fallback = AccountAsk::Settle {
            sets: first_only,
            forget: false,
        };
        if let Err(e) = ask_as(&me, &fallback, &Deadline::after(LIMIT)) {
            eprintln!("guest-agent: accounts fallback: {e:#}");
        }
    }
}

/// Runs `ask` in the accounts child as `user`, killed at `deadline`.
fn ask_as(user: &AsUser, ask: &AccountAsk, deadline: &Deadline) -> Result<AccountAnswer> {
    let input = serde_json::to_vec(ask)?;
    let out =
        output_by(&mut user.this([ACCOUNTS_ARG]), Some(input), deadline).context("run the accounts child")?;
    if !out.status.success() {
        bail!("the accounts child failed");
    }
    let said: Result<AccountAnswer, String> =
        serde_json::from_slice(&out.stdout).context("read the accounts child")?;
    // The child's words are fixed ones; the journal keeps only that it failed.
    said.map_err(|_| anyhow::anyhow!("the accounts child refused"))
}
