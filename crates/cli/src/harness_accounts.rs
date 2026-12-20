//! `anclav harness account`: several accounts of a harness in one profile
//! (ADR 0037). Each is the tool's own folder in the machine; new sessions take
//! the one in use, running ones keep theirs. Accounts in one profile share its
//! exit, browser and machine, so the services can link them: separate
//! identities belong in separate profiles.

use anclav_domain::{AccountSet, Harness, ProfileId, SlotId, SlotName};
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
    let prep = |raw: &str| -> Result<ProfileId> {
        let pid = profile(raw)?;
        ctx.prepare_secrets_for_profile_id(&pid);
        Ok(pid)
    };
    let name = |s: String| SlotName::try_from(s).context("an account's name");
    match cmd {
        AccountCmd::List { id, harness: h } => {
            let h = harness(&h)?;
            let found = svc.list(&prep(&id)?)?.into_iter().find(|v| v.harness == h);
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
            let (h, first, next) = (harness(&h)?, name(first)?, name(next)?);
            let set = svc.add_account(&prep(&id)?, h, first, next)?;
            print_set(&set);
            println!("new sessions of {} use it: sign in to it in the machine", h.id());
        }
        AccountCmd::Switch {
            id,
            harness: h,
            account,
        } => {
            let h = harness(&h)?;
            let id = prep(&id)?;
            let slot = slot_of(&svc.list(&id)?, h, &account)?;
            print_set(&svc.switch_account(&id, h, slot)?);
        }
        AccountCmd::Rename {
            id,
            harness: h,
            account,
            name: next,
        } => {
            let h = harness(&h)?;
            let next = name(next)?;
            let id = prep(&id)?;
            let slot = slot_of(&svc.list(&id)?, h, &account)?;
            print_set(&svc.rename_account(&id, h, slot, next)?);
        }
        AccountCmd::SignOut { id, harness: h, all } => {
            let h = harness(&h)?;
            let id = prep(&id)?;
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

#[cfg(test)]
mod tests {
    use anclav_app::NewProfileOptions;
    use anclav_domain::{Location, ServerId};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn all_account_subcommands_prepare_secrets_for_remote_profiles_only() {
        let dir = tempfile::tempdir().unwrap();
        let setup = Ctx::for_tests(dir.path());
        let mut rng = StdRng::seed_from_u64(51);
        let local = setup.profile_service().create("AcctLocal", &mut rng).unwrap();
        let svc = setup.profile_service();
        let device = svc.draw(&mut rng);
        let resources = svc.new_resources();
        let remote = svc
            .create_in_folder_with_options(
                "AcctRemote",
                device,
                resources,
                Location::Server(ServerId::try_from("00000000000000ab").unwrap()),
                None,
                NewProfileOptions::default(),
            )
            .unwrap();

        let local_ctx = Ctx::for_tests(dir.path());
        let _ = run(
            &local_ctx,
            AccountCmd::List {
                id: local.id.as_str().into(),
                harness: "codex".into(),
            },
        );
        assert!(!local_ctx.secrets_prepared());

        let rid = remote.id.as_str();
        let cmds = [
            AccountCmd::List {
                id: rid.into(),
                harness: "codex".into(),
            },
            AccountCmd::Add {
                id: rid.into(),
                harness: "codex".into(),
                name: "Work".into(),
                first: "Account 1".into(),
            },
            AccountCmd::Switch {
                id: rid.into(),
                harness: "codex".into(),
                account: "1".into(),
            },
            AccountCmd::Rename {
                id: rid.into(),
                harness: "codex".into(),
                account: "1".into(),
                name: "Primary".into(),
            },
            AccountCmd::SignOut {
                id: rid.into(),
                harness: "codex".into(),
                all: false,
            },
        ];
        for cmd in cmds {
            let ctx = Ctx::for_tests(dir.path());
            let _ = run(&ctx, cmd);
            assert!(
                ctx.secrets_prepared(),
                "remote harness account subcommand must prepare secrets"
            );
        }
    }
}
