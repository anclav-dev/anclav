//! `anclav harness account`: several accounts of a harness in one profile
//! (ADR 0037). Each is the tool's own folder in the machine; new sessions take
//! the one in use, running ones keep theirs. Accounts in one profile share its
//! exit, browser and machine, so the services can link them: separate
//! identities belong in separate profiles.

use anclav_domain::{AccountSet, Harness, SlotId, SlotName};
use anyhow::{Context, Result};
use clap::Subcommand;

use crate::ctx::Ctx;
use crate::harnesses::{harness, profile};

#[derive(Debug, Subcommand)]
pub enum AccountCmd {
    /// The harness's accounts in the profile; `*` marks the one in use.
    List { id: String, harness: String },
    /// Add an account and put it in use; then sign in to it in the machine.
    Add {
        id: String,
        harness: String,
        /// The new account's name (yours; the machine never sees it).
        name: String,
        /// The name of the account signed in now, the first time.
        #[arg(long, default_value = "Account 1")]
        first: String,
    },
    /// Put an account in use (by its name or number) for new sessions.
    Switch {
        id: String,
        harness: String,
        account: String,
    },
    /// Rename an account.
    Rename {
        id: String,
        harness: String,
        account: String,
        name: String,
    },
    /// Leave the account in use (the first is only signed out of; any other is
    /// removed with its history and settings), or all of them.
    SignOut {
        id: String,
        harness: String,
        #[arg(long)]
        all: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: AccountCmd) -> Result<()> {
    let svc = ctx.harnesses();
    let name = |s: String| SlotName::try_from(s).context("an account's name");
    match cmd {
        AccountCmd::List { id, harness: h } => {
            let h = harness(&h)?;
            let found = svc.list(&profile(&id)?)?.into_iter().find(|v| v.harness == h);
            match found.and_then(|v| v.accounts) {
                Some(set) => print_set(&set),
                None => println!("one account, in {}'s own place", h.title()),
            }
        }
        AccountCmd::Add {
            id,
            harness: h,
            name: next,
            first,
        } => {
            let set = svc.add_account(&profile(&id)?, harness(&h)?, name(first)?, name(next)?)?;
            print_set(&set);
            println!("new sessions of {h} use it: sign in to it in the machine");
        }
        AccountCmd::Switch {
            id,
            harness: h,
            account,
        } => {
            let id = profile(&id)?;
            let h = harness(&h)?;
            let slot = slot_of(&svc.list(&id)?, h, &account)?;
            print_set(&svc.switch_account(&id, h, slot)?);
        }
        AccountCmd::Rename {
            id,
            harness: h,
            account,
            name: next,
        } => {
            let id = profile(&id)?;
            let h = harness(&h)?;
            let slot = slot_of(&svc.list(&id)?, h, &account)?;
            print_set(&svc.rename_account(&id, h, slot, name(next)?)?);
        }
        AccountCmd::SignOut { id, harness: h, all } => {
            let (id, h) = (profile(&id)?, harness(&h)?);
            if all {
                svc.leave_all_accounts(&id, h)?;
            } else if let Some(set) = svc.leave_account(&id, h)? {
                print_set(&set);
            }
            println!("{} signed out", h.id());
        }
    }
    Ok(())
}

/// One line per account: its number, its name, `*` for the one in use.
fn print_set(set: &AccountSet) {
    for s in set.slots() {
        let mark = if s.id == set.active() { "*" } else { " " };
        println!("{mark} {:<3} {}", s.id.get(), s.name.as_str());
    }
}

/// The account `account` names, by its number or its name.
fn slot_of(views: &[anclav_app::HarnessView], h: Harness, account: &str) -> Result<SlotId> {
    let set = views
        .iter()
        .find(|v| v.harness == h)
        .and_then(|v| v.accounts.clone())
        .with_context(|| format!("{} has one account in this profile", h.title()))?;
    // A number first, so an account named «2» never hides account 2.
    let by_number = set.slots().iter().find(|s| s.id.to_string() == account);
    by_number
        .or_else(|| {
            set.slots()
                .iter()
                .find(|s| s.name.as_str().eq_ignore_ascii_case(account))
        })
        .map(|s| s.id)
        .with_context(|| format!("no account {account:?} of {}", h.title()))
}
