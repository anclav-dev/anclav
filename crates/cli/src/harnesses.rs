//! `anclav harness` and `anclav provider`: coding agents' command lines in a
//! profile's machine and the API keys they get (ADR 0011).

use anclav_app::{Applied, HarnessView};
use anclav_domain::{AccountText, ApiKey, Credential, Harness, PermissionMode, ProfileId, Provider};
use anyhow::{Context, Result, bail};
use clap::Subcommand;

use crate::ctx::Ctx;
use crate::secret_input::read_secret;

#[derive(Debug, Subcommand)]
pub enum HarnessCmd {
    /// The harnesses anclav installs, and what the profile has.
    List { id: String },
    /// Install a harness in the running machine (checked against its vendor's digest).
    Install { id: String, harness: String },
    /// Update an installed harness to the version anclav pins.
    Update { id: String, harness: String },
    /// Remove a harness from the running machine.
    Remove { id: String, harness: String },
    /// Give a harness the providers' keys, or let it sign in to its own account.
    Use {
        id: String,
        harness: String,
        #[arg(value_parser = ["key", "sign-in"])]
        credential: String,
    },
    /// Set a harness's default permission mode inside the isolated VM.
    #[command(visible_alias = "set-permission")]
    Permission {
        id: String,
        harness: String,
        #[arg(value_parser = ["ask", "auto", "full", "full-access"])]
        mode: String,
    },
    /// The harnesses signed in to in the running machine, and whom to.
    Accounts { id: String },
    /// Sign a harness out in the running machine: its sign-in is forgotten there.
    SignOut { id: String, harness: String },
    /// Several accounts of a harness in the profile (ADR 0037).
    #[command(subcommand)]
    Account(crate::harness_accounts::AccountCmd),
}

#[derive(Debug, Subcommand)]
pub enum ProviderCmd {
    /// The providers and whether the profile has a key for each.
    List { id: String },
    /// Keep a provider's API key (typed without echo, or one line on stdin).
    Set { id: String, provider: String },
    /// Forget a provider's API key.
    Remove { id: String, provider: String },
    /// The person's own model endpoints (ADR 0016).
    Endpoint {
        #[command(subcommand)]
        cmd: crate::endpoints::EndpointCmd,
    },
    /// The person's own secret variables of the machine's sessions (ADR 0016).
    Var {
        #[command(subcommand)]
        cmd: crate::endpoints::VarCmd,
    },
}

pub(crate) fn profile(s: &str) -> Result<ProfileId> {
    Ok(ProfileId::try_from(s)?)
}

pub(crate) fn harness(s: &str) -> Result<Harness> {
    let ids: Vec<&str> = Harness::ALL.into_iter().map(Harness::id).collect();
    Harness::from_id(s).with_context(|| format!("unknown harness {s}; one of: {}", ids.join(", ")))
}

fn permission_mode(s: &str) -> Result<PermissionMode> {
    match s {
        "full" => Ok(PermissionMode::FullAccess),
        other => Ok(other.parse()?),
    }
}

fn row(v: &HarnessView) -> String {
    let state = match &v.installed {
        None => "not installed".to_owned(),
        Some(i) if v.outdated() => format!("{i} (update to {})", v.version),
        Some(i) => i.clone(),
    };
    let credential = match v.credential {
        Credential::Key => {
            let names: Vec<&str> = v.providers.iter().map(|p| p.id()).collect();
            format!("keys: {}", names.join(", "))
        }
        Credential::SignIn => "signs in".to_owned(),
    };
    let perm = v.permission_mode.id();
    let cached = if v.cached { " [cached]" } else { "" };
    format!(
        "{:<12} {:<20} {state:<24} {perm:<12} {credential}{cached}",
        v.harness.id(),
        v.harness.title()
    )
}

pub fn run_harness(ctx: &Ctx, cmd: HarnessCmd) -> Result<()> {
    let svc = ctx.harnesses();
    let prep = |raw: &str| -> Result<ProfileId> {
        let pid = profile(raw)?;
        ctx.prepare_secrets_for_profile_id(&pid);
        Ok(pid)
    };
    match cmd {
        HarnessCmd::List { id } => {
            for v in svc.list(&prep(&id)?)? {
                println!("{}", row(&v));
            }
        }
        HarnessCmd::Install { id, harness: h } => {
            let done = svc.install(&prep(&id)?, harness(&h)?)?;
            let origin = if done.from_cache { ", from local cache" } else { "" };
            println!(
                "{h} {} installed ({} MB{origin})",
                done.version,
                done.bytes / 1_000_000
            );
        }
        HarnessCmd::Update { id, harness: h } => match svc.update(&prep(&id)?, harness(&h)?)? {
            Some(done) => {
                let origin = if done.from_cache { ", from local cache" } else { "" };
                println!(
                    "{h} updated to {} ({} MB{origin})",
                    done.version,
                    done.bytes / 1_000_000
                );
            }
            None => println!("{h} is up to date"),
        },
        HarnessCmd::Remove { id, harness: h } => {
            svc.remove(&prep(&id)?, harness(&h)?)?;
            println!("{h} removed");
        }
        HarnessCmd::Use {
            id,
            harness: h,
            credential,
        } => {
            let credential = if credential == "key" {
                Credential::Key
            } else {
                Credential::SignIn
            };
            svc.set_credential(&prep(&id)?, harness(&h)?, credential)?;
            match credential {
                Credential::Key => println!("{h} gets the providers' keys"),
                Credential::SignIn => println!("{h} runs without keys; sign in to it in the machine"),
            }
        }
        HarnessCmd::Permission { id, harness: h, mode } => {
            let mode = permission_mode(&mode)?;
            svc.set_permission_mode(&prep(&id)?, harness(&h)?, mode)?;
            println!("{h} permission mode set to {mode}");
        }
        HarnessCmd::Accounts { id } => {
            let read = svc.accounts(&prep(&id)?)?;
            for a in read.accounts {
                let told: Vec<&str> = [&a.who, &a.plan]
                    .into_iter()
                    .flatten()
                    .map(AccountText::as_str)
                    .collect();
                let told = if told.is_empty() {
                    "signed in".to_owned()
                } else {
                    told.join(" · ")
                };
                println!("{:<12} {told}", a.harness.id());
            }
            for h in read.unreadable {
                println!("{:<12} could not check", h.id());
            }
        }
        HarnessCmd::SignOut { id, harness: h } => {
            svc.sign_out(&prep(&id)?, harness(&h)?)?;
            println!("{h} signed out");
        }
        HarnessCmd::Account(cmd) => crate::harness_accounts::run(ctx, cmd)?,
    }
    Ok(())
}

pub fn run_provider(ctx: &mut Ctx, cmd: ProviderCmd) -> Result<()> {
    let cmd = match cmd {
        ProviderCmd::Endpoint { cmd } => return crate::endpoints::run_endpoint(ctx, cmd),
        ProviderCmd::Var { cmd } => return crate::endpoints::run_var(ctx, cmd),
        other => other,
    };
    ctx.prepare_secrets();
    let svc = ctx.providers();
    let provider = |s: &str| -> Result<Provider> { Ok(s.parse()?) };
    let told = |applied: Applied| match applied {
        Applied::Now => "; new sessions in the running machine have it",
        Applied::NextStart => "; the machine gets it at its next start",
    };
    match cmd {
        ProviderCmd::List { id } => {
            for (p, set) in svc.list(&profile(&id)?)? {
                let state = if set { "key kept" } else { "no key" };
                println!("{:<12} {:<18} {state}", p.id(), p.title());
            }
        }
        ProviderCmd::Set { id, provider: p } => {
            let which = provider(&p)?;
            let key = read_secret(&format!("{} API key: ", which.title()))?;
            if key.is_empty() {
                bail!("no key given");
            }
            let applied = svc.set(&profile(&id)?, which, ApiKey::try_from(key)?)?;
            println!("{p} key kept in the secret store{}", told(applied));
        }
        ProviderCmd::Endpoint { .. } | ProviderCmd::Var { .. } => {}
        ProviderCmd::Remove { id, provider: p } => {
            let applied = svc.remove(&profile(&id)?, provider(&p)?)?;
            println!("{p} key forgotten{}", told(applied));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::{Cli, Cmd};

    #[test]
    fn harness_permission_command_parses_and_row_shows_mode() {
        assert!(matches!(
            Cli::try_parse_from(["anclav", "harness", "permission", "work", "codex", "full"])
                .unwrap()
                .cmd,
            Cmd::Harness(HarnessCmd::Permission { id, harness, mode })
                if id == "work" && harness == "codex" && mode == "full"
        ));
        assert!(matches!(
            Cli::try_parse_from(["anclav", "harness", "set-permission", "work", "kimi", "auto"])
                .unwrap()
                .cmd,
            Cmd::Harness(HarnessCmd::Permission { id, harness, mode })
                if id == "work" && harness == "kimi" && mode == "auto"
        ));
        assert_eq!(permission_mode("full").unwrap(), PermissionMode::FullAccess);
        assert_eq!(
            permission_mode("full-access").unwrap(),
            PermissionMode::FullAccess
        );
        assert_eq!(permission_mode("auto").unwrap(), PermissionMode::Auto);
        assert_eq!(permission_mode("ask").unwrap(), PermissionMode::Ask);
        assert!(Cli::try_parse_from(["anclav", "harness", "permission", "work", "codex", "yolo"]).is_err());

        let view = HarnessView {
            harness: Harness::Codex,
            version: "0.174.0",
            installed: Some("0.174.0".into()),
            providers: &[],
            credential: Credential::SignIn,
            permission_mode: PermissionMode::Auto,
            cached: false,
            accounts_apart: true,
            accounts: None,
        };
        let rendered = row(&view);
        assert!(rendered.contains("auto"), "{rendered}");
    }
}
