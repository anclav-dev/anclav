//! `anclav provider endpoint` and `anclav provider var`: the person's own model
//! endpoints and secret variables of a profile (ADR 0016).

use anclav_app::Applied;
use anclav_domain::{
    ApiKey, Endpoint, EndpointKind, EndpointName, EndpointUrl, ModelId, ProfileId, SecretName, SecretValue,
};
use anyhow::{Result, bail};
use clap::Subcommand;

use crate::ctx::Ctx;
use crate::secret_input::read_secret;

#[derive(Debug, Subcommand)]
pub enum EndpointCmd {
    /// The profile's endpoints, their models and keys.
    List { id: String },
    /// Add an endpoint; its key is typed without echo, or one line on stdin.
    Add {
        id: String,
        name: String,
        /// openai-compatible, anthropic-compatible, openrouter, local (this
        /// computer, `http://127.0.0.1:<port>`) or lan (`http://<address>:<port>`).
        #[arg(long)]
        kind: String,
        /// Its base URL; the one of `OpenRouter` is filled in.
        #[arg(long)]
        url: Option<String>,
        /// A model id (repeat for more; the first is its default).
        #[arg(long = "model")]
        models: Vec<String>,
        /// It takes no key.
        #[arg(long)]
        no_key: bool,
    },
    /// Remove an endpoint and its key.
    Remove { id: String, name: String },
    /// Show its models; `--fetch`: what it offers (the machine asks it); `--set`:
    /// keep these.
    Models {
        id: String,
        name: String,
        #[arg(long)]
        fetch: bool,
        #[arg(long, num_args = 1..)]
        set: Vec<String>,
    },
    /// Keep its key (typed without echo, or one line on stdin), or forget it.
    Key {
        id: String,
        name: String,
        #[arg(long)]
        forget: bool,
    },
    /// What Claude Code uses: `anthropic`, or an Anthropic-compatible endpoint.
    Claude { id: String, uses: String },
}

#[derive(Debug, Subcommand)]
pub enum VarCmd {
    /// The profile's own secret variables (names only).
    List { id: String },
    /// Keep a variable (its value typed without echo, or one line on stdin).
    Set { id: String, name: String },
    /// Forget a variable.
    Remove { id: String, name: String },
}

fn profile(s: &str) -> Result<ProfileId> {
    Ok(ProfileId::try_from(s)?)
}

fn told(applied: Applied) -> &'static str {
    match applied {
        Applied::Now => "; the running machine has it",
        Applied::NextStart => "; the machine gets it at its next start",
    }
}

fn models(ids: Vec<String>) -> Result<Vec<ModelId>> {
    Ok(ids.into_iter().map(ModelId::try_from).collect::<Result<_, _>>()?)
}

fn key(prompt: &str) -> Result<ApiKey> {
    let key = read_secret(prompt)?;
    if key.is_empty() {
        bail!("no key given");
    }
    Ok(ApiKey::try_from(key)?)
}

fn list(ids: &[ModelId]) -> String {
    ids.iter().map(ModelId::as_str).collect::<Vec<_>>().join(" ")
}

pub fn run_endpoint(ctx: &mut Ctx, cmd: EndpointCmd) -> Result<()> {
    ctx.prepare_secrets();
    let svc = ctx.endpoints();
    let name = |s: String| -> Result<EndpointName> { Ok(EndpointName::try_from(s)?) };
    match cmd {
        EndpointCmd::List { id } => {
            let view = svc.list(&profile(&id)?)?;
            for v in view.endpoints {
                let e = &v.endpoint;
                let mut notes = vec![if v.has_key { "key kept" } else { "no key" }.to_owned()];
                if let Some(r) = e.local_route() {
                    notes.push(format!("opens {}", r.to));
                }
                if v.blocked.is_some() {
                    notes.push("its host is blocked".to_owned());
                }
                if view.claude_code.as_ref() == Some(&e.name) {
                    notes.push("Claude Code uses it".to_owned());
                }
                println!(
                    "{:<16} {:<22} {}  {}",
                    e.name,
                    e.kind.id(),
                    e.url.as_str(),
                    notes.join(", ")
                );
                if !e.models.is_empty() {
                    println!("  models: {}", list(&e.models));
                }
            }
        }
        EndpointCmd::Add {
            id,
            name: n,
            kind,
            url,
            models: ids,
            no_key,
        } => {
            let kind: EndpointKind = kind.parse()?;
            let Some(url) = url.or_else(|| kind.preset_url().map(str::to_owned)) else {
                bail!("give its URL with --url");
            };
            let endpoint = Endpoint::new(name(n.clone())?, kind, EndpointUrl::try_from(url)?, models(ids)?)?;
            let key = if no_key {
                None
            } else {
                Some(key(&format!("{n} API key: "))?)
            };
            let applied = svc.add(&profile(&id)?, endpoint, key)?;
            println!("{n} added{}", told(applied));
        }
        EndpointCmd::Remove { id, name: n } => {
            let applied = svc.remove(&profile(&id)?, &name(n.clone())?)?;
            println!("{n} removed{}", told(applied));
        }
        EndpointCmd::Models {
            id,
            name: n,
            fetch,
            set,
        } => {
            let (id, n) = (profile(&id)?, name(n)?);
            if fetch {
                println!("{}", list(&svc.fetch_kept(&id, &n)?));
            }
            if !set.is_empty() {
                svc.set_models(&id, &n, &models(set)?)?;
            }
            if !fetch {
                let view = svc.list(&id)?;
                let e = view.endpoints.iter().find(|v| v.endpoint.name == n);
                println!("{}", e.map(|v| list(&v.endpoint.models)).unwrap_or_default());
            }
        }
        EndpointCmd::Key { id, name: n, forget } => {
            let key = if forget {
                None
            } else {
                Some(key(&format!("{n} API key: "))?)
            };
            let applied = svc.set_key(&profile(&id)?, &name(n.clone())?, key)?;
            let what = if forget {
                "forgotten"
            } else {
                "kept in the secret store"
            };
            println!("{n} key {what}{}", told(applied));
        }
        EndpointCmd::Claude { id, uses } => {
            let via = if uses == "anthropic" {
                None
            } else {
                Some(name(uses.clone())?)
            };
            ctx.harnesses().set_claude_code_endpoint(&profile(&id)?, via)?;
            println!("Claude Code uses {uses}");
        }
    }
    Ok(())
}

pub fn run_var(ctx: &mut Ctx, cmd: VarCmd) -> Result<()> {
    ctx.prepare_secrets();
    let svc = ctx.providers();
    let name = |s: String| -> Result<SecretName> { Ok(SecretName::try_from(s)?) };
    match cmd {
        VarCmd::List { id } => {
            for n in svc.variables(&profile(&id)?)? {
                println!("{n}");
            }
        }
        VarCmd::Set { id, name: n } => {
            let value = read_secret(&format!("{n}: "))?;
            let applied =
                svc.set_variable(&profile(&id)?, name(n.clone())?, SecretValue::try_from(value)?)?;
            println!("{n} kept in the secret store{}", told(applied));
        }
        VarCmd::Remove { id, name: n } => {
            let applied = svc.remove_variable(&profile(&id)?, &name(n.clone())?)?;
            println!("{n} forgotten{}", told(applied));
        }
    }
    Ok(())
}
