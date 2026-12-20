//! `anclav entry`: inspect and configure fail-closed entry hops (ADR 0029).
//! Never prints proxy passwords or WireGuard keys.

use std::path::PathBuf;

use anclav_app::{ProfileEntryChoice, effective_entry_route, save_default_entry, set_profile_entry};
use anclav_domain::{
    DEFAULT_TOR_PORT, EntryConfig, EntryOverride, EntryRoute, Exit, ProfileId, ProxyId, ProxyKind, ServerId,
    UrlPassword, WireGuard,
};
use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};

use crate::ctx::Ctx;
use crate::secret_input::{first_line, read_secret};

#[derive(Args, Debug)]
pub struct EntryTargetArgs {
    /// Entry hop target: `off` | `direct` | `tor[:port]` | `proxy:<saved-proxy-id>` |
    /// `http://[user@]host:port` | `socks5://[user@]host:port` | `wireguard:<wg-quick .conf>` | `ssh:<server-id>`.
    /// For per-profile `entry set`, `inherit` also restores inheriting the global default.
    pub target: String,
    /// File whose first line holds the entry proxy's password (when the URL names a user).
    #[arg(long)]
    pub password_file: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum EntryCmd {
    /// Show the global default entry hop (and a profile's override + effective route when given).
    Show { profile: Option<String> },
    /// Set the global default entry hop used by profiles that inherit it.
    SetDefault(EntryTargetArgs),
    /// Disable the global default entry hop and clear its stored secrets.
    ClearDefault,
    /// Set a per-profile entry override (`off`, `direct`, `inherit`, proxy, `tor`, `wireguard:`, `ssh:`).
    Set {
        profile: String,
        #[command(flatten)]
        target: EntryTargetArgs,
    },
    /// Clear a per-profile entry override back to inheriting the global default.
    Clear { profile: String },
}

pub fn run(ctx: &Ctx, cmd: EntryCmd) -> Result<()> {
    match cmd {
        EntryCmd::Show { profile } => show(ctx, profile.as_deref()),
        EntryCmd::SetDefault(args) => set_default(ctx, &args),
        EntryCmd::ClearDefault => clear_default(ctx),
        EntryCmd::Set { profile, target } => set_for_profile(ctx, &profile, &target),
        EntryCmd::Clear { profile } => clear_for_profile(ctx, &profile),
    }
}

fn load_default_entry(ctx: &Ctx) -> Result<EntryRoute> {
    ctx.settings
        .load()
        .map(|s| s.default_entry)
        .map_err(anyhow::Error::from_boxed)
}

fn update_default_entry(ctx: &Ctx, route: EntryRoute) -> Result<()> {
    ctx.settings
        .update(|s| s.default_entry = route)
        .map(|_| ())
        .map_err(anyhow::Error::from_boxed)
}

fn show(ctx: &Ctx, profile: Option<&str>) -> Result<()> {
    let default_entry = load_default_entry(ctx)?;
    println!("default   {}", format_route(&default_entry));
    if let Some(raw_id) = profile {
        let pid = ProfileId::try_from(raw_id)?;
        let prof = ctx.profile_service().get(&pid)?;
        let override_str = match &prof.entry {
            EntryOverride::Inherit => "inherit".to_owned(),
            EntryOverride::Off => "off (direct)".to_owned(),
            EntryOverride::Custom(route) => format!("custom ({})", format_route(route)),
        };
        let effective = effective_entry_route(&prof, &default_entry);
        println!("profile   {} ({})", prof.name, prof.id);
        println!("override  {override_str}");
        println!("effective {}", format_route(&effective));
    }
    Ok(())
}

fn set_default(ctx: &Ctx, args: &EntryTargetArgs) -> Result<()> {
    let cfg = parse_entry_config(ctx, &args.target, args.password_file.as_ref())?;
    ctx.prepare_secrets();
    let route = save_default_entry(&cfg, &ctx.vault)?;
    update_default_entry(ctx, route.clone())?;
    println!("default entry: {}", format_route(&route));
    Ok(())
}

fn clear_default(ctx: &Ctx) -> Result<()> {
    ctx.prepare_secrets();
    let route = save_default_entry(&EntryConfig::Off, &ctx.vault)?;
    update_default_entry(ctx, route)?;
    println!("default entry: off (direct)");
    Ok(())
}

fn set_for_profile(ctx: &Ctx, profile: &str, args: &EntryTargetArgs) -> Result<()> {
    let pid = ProfileId::try_from(profile)?;
    let choice = parse_profile_choice(ctx, &args.target, args.password_file.as_ref())?;
    ctx.prepare_secrets();
    let updated = set_profile_entry(&ctx.profiles, &ctx.vault, &ctx.proxies, &pid, choice)?;
    let default_entry = load_default_entry(ctx)?;
    let effective = effective_entry_route(&updated, &default_entry);
    println!(
        "profile {} entry: effective {}",
        updated.id,
        format_route(&effective)
    );
    Ok(())
}

fn clear_for_profile(ctx: &Ctx, profile: &str) -> Result<()> {
    let pid = ProfileId::try_from(profile)?;
    ctx.prepare_secrets();
    let updated = set_profile_entry(
        &ctx.profiles,
        &ctx.vault,
        &ctx.proxies,
        &pid,
        ProfileEntryChoice::Inherit,
    )?;
    let default_entry = load_default_entry(ctx)?;
    let effective = effective_entry_route(&updated, &default_entry);
    println!(
        "profile {} entry: inherit (effective {})",
        updated.id,
        format_route(&effective)
    );
    Ok(())
}

fn parse_profile_choice(
    ctx: &Ctx,
    target: &str,
    password_file: Option<&PathBuf>,
) -> Result<ProfileEntryChoice> {
    let trimmed = target.trim();
    if trimmed.eq_ignore_ascii_case("inherit") {
        return Ok(ProfileEntryChoice::Inherit);
    }
    if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("direct") {
        return Ok(ProfileEntryChoice::Off);
    }
    Ok(ProfileEntryChoice::Custom(parse_entry_config(
        ctx,
        trimmed,
        password_file,
    )?))
}

fn parse_entry_config(ctx: &Ctx, target: &str, password_file: Option<&PathBuf>) -> Result<EntryConfig> {
    let trimmed = target.trim();
    if trimmed.eq_ignore_ascii_case("off") || trimmed.eq_ignore_ascii_case("direct") {
        return Ok(EntryConfig::Off);
    }
    if trimmed.eq_ignore_ascii_case("tor") {
        return Ok(EntryConfig::Tor {
            port: DEFAULT_TOR_PORT,
        });
    }
    if let Some(port_str) = trimmed.strip_prefix("tor:") {
        let port: u16 = port_str.parse().context("invalid Tor SOCKS port")?;
        return Ok(EntryConfig::Tor { port });
    }
    if let Some(path) = trimmed.strip_prefix("wireguard:") {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {path}"))?;
        return Ok(EntryConfig::WireGuard(Box::new(WireGuard::from_conf(&text)?)));
    }
    // A proxy of the saved list, copied into the hop.
    if let Some(raw) = trimmed.strip_prefix("proxy:") {
        ctx.prepare_secrets();
        return match ctx.proxy_library().resolve(&ProxyId::try_from(raw)?)? {
            Exit::Http(p) => Ok(EntryConfig::Http(p)),
            Exit::Socks5(p) => Ok(EntryConfig::Socks5(p)),
            _ => bail!("not a proxy of the list"),
        };
    }
    if let Some(sid_raw) = trimmed
        .strip_prefix("ssh:")
        .or_else(|| trimmed.strip_prefix("ssh-server:"))
    {
        let sid = ServerId::try_from(sid_raw)?;
        let _ = ctx.servers_service().get(&sid)?;
        return Ok(EntryConfig::SshServer(sid));
    }
    if let Some((scheme, _)) = trimmed.split_once("://")
        && matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "socks5" | "socks5h"
        )
    {
        let exit = match Exit::url_password(trimmed) {
            UrlPassword::Included => bail!(
                "leave the password out of the URL: give user@host:port and pass --password-file or enter it at the prompt"
            ),
            UrlPassword::NotNeeded => Exit::from_url(trimmed, None)?,
            UrlPassword::Wanted => Exit::from_url(trimmed, Some(&read_password(password_file)?))?,
        };
        return match exit {
            Exit::Http(p) => Ok(EntryConfig::Http(p)),
            Exit::Socks5(p) => Ok(EntryConfig::Socks5(p)),
            _ => bail!("unsupported entry proxy URL"),
        };
    }
    bail!(
        "unsupported entry target: use off, direct, tor[:port], proxy:<saved-proxy-id>, http://..., socks5://..., wireguard:<file>, or ssh:<server-id>"
    )
}

fn read_password(file: Option<&PathBuf>) -> Result<String> {
    if let Some(path) = file {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        return Ok(first_line(&text));
    }
    read_secret("entry proxy password: ")
}

fn format_route(route: &EntryRoute) -> String {
    match route {
        EntryRoute::Off => "off (direct)".to_owned(),
        EntryRoute::Proxy { scheme, proxy } => {
            let kind = match scheme {
                ProxyKind::Http => "http",
                ProxyKind::Socks5 => "socks5",
            };
            let host = if proxy.host.contains(':') {
                format!("[{}]:{}", proxy.host, proxy.port)
            } else {
                format!("{}:{}", proxy.host, proxy.port)
            };
            match &proxy.user {
                Some(user) => format!("{kind} {user}@{host}"),
                None => format!("{kind} {host}"),
            }
        }
        EntryRoute::Tor { port } => format!("tor 127.0.0.1:{port}"),
        EntryRoute::WireGuard(wg) => format!(
            "wireguard {} ({}/{})",
            wg.endpoint, wg.address.addr, wg.address.prefix
        ),
        EntryRoute::SshServer { server_id } => format!("ssh-server {server_id}"),
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn entry_default_and_profile_override_roundtrip_without_leaking_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let pw_file = dir.path().join("entry-pw");
        std::fs::write(&pw_file, "entry-secret-99\n").unwrap();

        let profile = ctx
            .profile_service()
            .create("Hop", &mut StdRng::seed_from_u64(13))
            .unwrap();

        // Embedded password on CLI argument is refused without echoing it.
        let err = set_default(
            &ctx,
            &EntryTargetArgs {
                target: "socks5://bob:entry-secret-99@10.0.0.2:1080".into(),
                password_file: None,
            },
        )
        .unwrap_err()
        .to_string();
        assert!(!err.contains("entry-secret-99"), "{err}");

        set_default(
            &ctx,
            &EntryTargetArgs {
                target: "socks5://bob@10.0.0.2:1080".into(),
                password_file: Some(pw_file),
            },
        )
        .unwrap();
        let default_route = ctx.settings.load().unwrap().default_entry;
        let rendered = format_route(&default_route);
        assert_eq!(rendered, "socks5 bob@10.0.0.2:1080");
        assert!(!rendered.contains("entry-secret-99"));

        // Per-profile direct override beats global default.
        set_for_profile(
            &ctx,
            profile.id.as_str(),
            &EntryTargetArgs {
                target: "direct".into(),
                password_file: None,
            },
        )
        .unwrap();
        let p = ctx.profile_service().get(&profile.id).unwrap();
        assert_eq!(p.entry, EntryOverride::Off);

        clear_for_profile(&ctx, profile.id.as_str()).unwrap();
        let p = ctx.profile_service().get(&profile.id).unwrap();
        assert_eq!(p.entry, EntryOverride::Inherit);

        clear_default(&ctx).unwrap();
        assert_eq!(ctx.settings.load().unwrap().default_entry, EntryRoute::Off);
    }

    #[test]
    fn entry_rejects_passwords_without_echoing_and_accepts_scheme_variants() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        for bad in [
            "https://u:pw-leak-test@host:443",
            "socks5h://u:pw-leak-test@host:1080",
            "HTTP://u:pw-leak-test@host:8080",
            "u:pw-leak-test@host:1080",
        ] {
            let err = parse_entry_config(&ctx, bad, None).unwrap_err().to_string();
            assert!(!err.contains("pw-leak-test"), "{bad}: {err}");
        }
        assert!(matches!(
            parse_entry_config(&ctx, "socks5h://10.0.0.5:1080", None).unwrap(),
            EntryConfig::Socks5(_)
        ));
        assert!(matches!(
            parse_entry_config(&ctx, "HTTP://10.0.0.6:8080", None).unwrap(),
            EntryConfig::Http(_)
        ));
        let (saved, _) = ctx
            .proxy_library()
            .save_or_find(
                anclav_app::SaveProxyInput {
                    name: None,
                    kind: ProxyKind::Http,
                    host: "10.0.0.7".into(),
                    port: 3128,
                    user: None,
                    password: None,
                    names: anclav_domain::ProxyNames::Proxy,
                    last_check: None,
                },
                &mut rand::rng(),
            )
            .unwrap();
        let hop = parse_entry_config(&ctx, &format!("proxy:{}", saved.id), None).unwrap();
        assert!(matches!(hop, EntryConfig::Http(p) if p.host() == "10.0.0.7"));
        assert!(parse_entry_config(&ctx, "proxy:abcdef012345", None).is_err());
    }
}
