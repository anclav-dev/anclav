//! `anclav proxy-lib`: manage the shared proxy library and bind saved proxies to profiles.

#[path = "proxy_lib_ops.rs"]
mod ops;

use std::collections::HashMap;
use std::path::PathBuf;

use anclav_app::SaveProxyInput;
use anclav_domain::{ProfileId, ProxyId, ProxyKind, ProxyLine, ProxyNames, PublicExit, SavedProxy};
use anyhow::{Context, Result, bail};
use clap::{Subcommand, ValueEnum};
use rand::rng;

use crate::ctx::Ctx;
use crate::secret_input::{first_line, read_secret};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ProxyKindArg {
    Http,
    Socks5,
}

impl From<ProxyKindArg> for ProxyKind {
    fn from(value: ProxyKindArg) -> Self {
        match value {
            ProxyKindArg::Http => Self::Http,
            ProxyKindArg::Socks5 => Self::Socks5,
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ProxyLibCmd {
    /// List saved proxies (never prints passwords).
    List,
    /// Parse and add a proxy to the shared library (`-` reads the line from stdin without echo).
    Add {
        /// Proxy line (`socks5://host:port`, `http://user@host:port`, or `-` to read a line with password from stdin).
        line: String,
        /// Optional friendly label for this saved proxy.
        #[arg(long)]
        name: Option<String>,
        /// Proxy protocol when the line omits a scheme (`http` or `socks5`).
        #[arg(long, value_enum)]
        kind: Option<ProxyKindArg>,
        /// File whose first line holds the proxy's password (when the line names a user without a password).
        #[arg(long)]
        password_file: Option<PathBuf>,
        /// Who resolves DNS names for this proxy: `proxy` (default) or `host`.
        #[arg(long, value_parser = parse_names)]
        names: Option<ProxyNames>,
    },
    /// Delete a proxy from the shared library (`--force` detaches it into referencing profiles first).
    Rm {
        id: String,
        /// Detach into referencing profiles as inline exits before deleting from the library.
        #[arg(long)]
        force: bool,
    },
    /// Bind a saved proxy to a profile.
    Bind { profile: String, proxy_id: String },
    /// Check one saved proxy (or all saved proxies when omitted) for reachability, country, and latency.
    Check {
        /// Optional saved proxy id (checks every saved proxy when omitted).
        id: Option<String>,
    },
    /// Bulk-import proxy lines from a file (<= 1 MiB) or `-` (stdin); never echoes passwords.
    Import {
        /// Path to a text file with one proxy per line, or `-` to read from stdin.
        source: String,
        /// Default protocol for lines without a scheme (`socks5` or `http`).
        #[arg(long, value_enum, default_value_t = ProxyKindArg::Socks5)]
        kind: ProxyKindArg,
    },
}

fn parse_names(s: &str) -> Result<ProxyNames, String> {
    match s {
        "proxy" => Ok(ProxyNames::Proxy),
        "host" => Ok(ProxyNames::Host),
        _ => Err("proxy or host".into()),
    }
}

pub fn run(ctx: &Ctx, cmd: ProxyLibCmd) -> Result<()> {
    match cmd {
        ProxyLibCmd::List => list(ctx),
        ProxyLibCmd::Add {
            line,
            name,
            kind,
            password_file,
            names,
        } => {
            let (saved, created) = add_proxy(ctx, &line, name, kind, password_file.as_ref(), names)?;
            let verb = if created { "added" } else { "updated" };
            let label = saved.name.as_deref().unwrap_or("-");
            println!(
                "{verb} proxy {} ({label}) {} {}",
                saved.id,
                kind_str(saved.kind),
                saved.endpoint(),
            );
            Ok(())
        }
        ProxyLibCmd::Rm { id, force } => {
            let pid = ProxyId::try_from(id.as_str())?;
            ctx.prepare_secrets();
            ctx.proxy_library().delete(&pid, force)?;
            println!("removed proxy {pid}");
            Ok(())
        }
        ProxyLibCmd::Bind { profile, proxy_id } => {
            let prof_id = ProfileId::try_from(profile.as_str())?;
            let pid = ProxyId::try_from(proxy_id.as_str())?;
            ctx.prepare_secrets();
            ctx.profile_service()
                .set_saved_exit(&prof_id, &pid, &ctx.proxies)?;
            println!("bound profile {prof_id} to saved proxy {pid}");
            Ok(())
        }
        ProxyLibCmd::Check { id } => ops::check(ctx, id.as_deref()),
        ProxyLibCmd::Import { source, kind } => ops::import(ctx, &source, kind),
    }
}

fn list(ctx: &Ctx) -> Result<()> {
    let proxies = ctx.proxy_library().list()?;
    if proxies.is_empty() {
        println!("no saved proxies");
        return Ok(());
    }
    let counts = profile_counts(ctx)?;
    for p in &proxies {
        let count = counts.get(&p.id).copied().unwrap_or(0);
        println!("{}", format_row(p, count));
    }
    Ok(())
}

fn profile_counts(ctx: &Ctx) -> Result<HashMap<ProxyId, usize>> {
    let mut counts: HashMap<ProxyId, usize> = HashMap::new();
    for profile in ctx.profile_service().list()? {
        if let PublicExit::Saved { id } = profile.exit {
            *counts.entry(id).or_default() += 1;
        }
    }
    Ok(counts)
}

fn format_row(p: &SavedProxy, count: usize) -> String {
    let name = p.name.as_deref().unwrap_or("-");
    let auth = if p.proxy.user.is_some() { " [auth]" } else { "" };
    let check = match &p.last_check {
        Some(c) if c.ok => match &c.country {
            Some(cc) => format!("{cc} {}ms", c.rtt_ms),
            None => format!("ok {}ms", c.rtt_ms),
        },
        Some(_) => "failed".to_owned(),
        None => "-".to_owned(),
    };
    let noun = if count == 1 { "profile" } else { "profiles" };
    format!(
        "{:<18} {:<18} {:<6} {}{}  {:<12} {count} {noun}",
        p.id.as_str(),
        name,
        kind_str(p.kind),
        p.endpoint(),
        auth,
        check,
    )
}

fn add_proxy(
    ctx: &Ctx,
    line: &str,
    name: Option<String>,
    kind: Option<ProxyKindArg>,
    password_file: Option<&PathBuf>,
    names: Option<ProxyNames>,
) -> Result<(SavedProxy, bool)> {
    let from_stdin = line == "-";
    let raw = if from_stdin {
        read_secret("proxy line: ")?
    } else {
        line.to_owned()
    };
    let parsed = ProxyLine::parse(&raw)?;
    if parsed.password.is_some() && !from_stdin {
        bail!("this line carries a password: pass `-` and paste it at the prompt");
    }
    let resolved_kind = parsed
        .kind
        .or_else(|| kind.map(ProxyKind::from))
        .context("proxy line has no scheme: prefix with http:// or socks5:// (or pass --kind)")?;
    let password = match (parsed.user.as_ref(), parsed.password) {
        (None, _) => None,
        (Some(_), Some(_)) if password_file.is_some() => bail!("the password was given twice"),
        (Some(_), Some(pw)) => Some(pw),
        (Some(_), None) => Some(read_password(password_file)?),
    };
    let names = names.unwrap_or(ProxyNames::Proxy);
    if names == ProxyNames::Host {
        println!("WARNING: {}", crate::exit_arg::HOST_NAMES_WARNING);
    }
    ctx.prepare_secrets();
    let input = SaveProxyInput {
        name,
        kind: resolved_kind,
        host: parsed.host,
        port: parsed.port,
        user: parsed.user,
        password,
        names,
        last_check: None,
    };
    Ok(ctx.proxy_library().save_or_find(input, &mut rng())?)
}

fn read_password(file: Option<&PathBuf>) -> Result<String> {
    if let Some(path) = file {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        return Ok(first_line(&text));
    }
    read_secret("proxy password: ")
}

pub(crate) const fn kind_str(kind: ProxyKind) -> &'static str {
    match kind {
        ProxyKind::Http => "http",
        ProxyKind::Socks5 => "socks5",
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn proxy_lib_add_list_bind_rm_end_to_end_never_leaks_passwords() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let pw_file = dir.path().join("pw.txt");
        std::fs::write(&pw_file, "super-secret-pw\n").unwrap();

        // Embedded password on CLI argument is refused without echoing it.
        let err = add_proxy(
            &ctx,
            "socks5://alice:super-secret-pw@10.0.0.1:1080",
            None,
            None,
            None,
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(!err.contains("super-secret-pw"), "{err}");

        // Add via --password-file succeeds and never exposes password in formatted row.
        let (saved, created) = add_proxy(
            &ctx,
            "socks5://alice@10.0.0.1:1080",
            Some("EU Exit".into()),
            None,
            Some(&pw_file),
            None,
        )
        .unwrap();
        assert!(created);
        let row = format_row(&saved, 0);
        assert!(row.contains("EU Exit") && row.contains("10.0.0.1:1080"), "{row}");
        assert!(!row.contains("super-secret-pw"), "{row}");

        // Bind to profile, verify rm without --force refuses, and rm --force detaches & deletes.
        let profile = ctx
            .profile_service()
            .create("Work", &mut StdRng::seed_from_u64(7))
            .unwrap();
        run(
            &ctx,
            ProxyLibCmd::Bind {
                profile: profile.id.as_str().into(),
                proxy_id: saved.id.as_str().into(),
            },
        )
        .unwrap();
        let bound = ctx.profile_service().get(&profile.id).unwrap();
        assert_eq!(bound.exit, PublicExit::Saved { id: saved.id.clone() });
        assert!(profile_counts(&ctx).unwrap().get(&saved.id) == Some(&1));

        assert!(
            run(
                &ctx,
                ProxyLibCmd::Rm {
                    id: saved.id.as_str().into(),
                    force: false,
                },
            )
            .is_err()
        );
        run(
            &ctx,
            ProxyLibCmd::Rm {
                id: saved.id.as_str().into(),
                force: true,
            },
        )
        .unwrap();
        assert!(ctx.proxy_library().list().unwrap().is_empty());
        let detached = ctx.profile_service().get(&profile.id).unwrap();
        assert!(matches!(detached.exit, PublicExit::Socks5(_)));
    }
}
