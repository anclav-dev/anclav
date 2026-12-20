//! `anclav browser <id> [--url <page>] [--check] [--close]`: the profile's
//! browser in its running machine (ADR 0009). The app shows its screen; here it
//! is started, given a page (or its check page), or closed, and its state is
//! waited for. `anclav browser tabs <id>`: its open tabs. `anclav browser
//! cookies import|export|clear`: its data, with the browser closed (ADR 0013). `anclav browser fonts windows|macos`: the fonts
//! of a Windows or macOS persona, taken from the person's own.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anclav_app::{BrowserService, BrowserStatus, FontsService, MachineRuntime, RuntimeStatus};
use anclav_domain::{BrowserPage, BrowserUrl, ClearKind, CookieFormat, FontStatus, FontSystem, ProfileId};
use anyhow::{Context, Result, bail};

#[path = "browser_ctl.rs"]
mod ctl;

use crate::ctx::Ctx;

/// How long the browser may take to say it runs (its layer read cold) or stopped.
const SETTLE: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(100);

#[derive(clap::Args, Debug)]
#[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
pub struct BrowserArgs {
    #[command(subcommand)]
    cmd: Option<BrowserCmd>,
    #[arg(required = true)]
    id: Option<String>,
    /// A page to open in it.
    #[arg(long)]
    url: Option<String>,
    /// Open its check page: what pages see of it beside its persona.
    #[arg(long, conflicts_with = "url")]
    check: bool,
    /// Close it instead.
    #[arg(long, conflicts_with_all = ["url", "check"])]
    close: bool,
}

impl BrowserArgs {
    /// Returns the view socket path when invoked as the hidden
    /// `anclav browser clipboard-hold <socket>` background helper.
    pub(crate) fn clipboard_hold_socket(&self) -> Option<&Path> {
        match &self.cmd {
            Some(BrowserCmd::Ctl(ctl::CtlCmd::ClipboardHold { socket })) => Some(socket.as_path()),
            _ => None,
        }
    }
}

#[derive(clap::Subcommand, Debug)]
enum BrowserCmd {
    /// The browser's cookies and data (it must be closed).
    Cookies {
        #[command(subcommand)]
        cmd: CookiesCmd,
    },
    /// The fonts a Windows or macOS persona shows, from your own: `macos`
    /// takes this computer's (a Mac's), `windows` those of a folder you give
    /// (a copy of a Windows machine's C:\Windows\Fonts). Kept once for every
    /// profile; nothing is downloaded. With --status, only what was taken.
    Fonts {
        #[arg(value_parser = parse_system)]
        system: FontSystem,
        /// Folders to take them from (searched through).
        #[arg(long)]
        from: Vec<PathBuf>,
        #[arg(long, conflicts_with = "from")]
        status: bool,
    },
    /// The browser's open tabs as JSON: titles, addresses, the icons it
    /// shows, which is shown and which sleep (none while it is closed).
    Tabs { id: String },
    #[command(flatten)]
    Ctl(ctl::CtlCmd),
}

fn parse_system(s: &str) -> Result<FontSystem, String> {
    FontSystem::ALL
        .into_iter()
        .find(|f| f.name() == s)
        .ok_or_else(|| "windows or macos".into())
}

#[derive(clap::Subcommand, Debug)]
enum CookiesCmd {
    /// Add the cookies of a file (a browser extension's JSON, or cookies.txt).
    Import { id: String, file: PathBuf },
    /// Write the browser's cookies to a file only you can read (JSON, or
    /// cookies.txt with --netscape).
    Export {
        id: String,
        file: PathBuf,
        #[arg(long)]
        netscape: bool,
    },
    /// Clear the browser's data: cookies, cache, site-data, history, or all.
    Clear {
        id: String,
        #[arg(required = true, value_parser = parse_kind)]
        kinds: Vec<Vec<ClearKind>>,
    },
}

fn parse_kind(s: &str) -> Result<Vec<ClearKind>, String> {
    Ok(match s {
        "cookies" => vec![ClearKind::Cookies],
        "cache" => vec![ClearKind::Cache],
        "site-data" => vec![ClearKind::SiteData],
        "history" => vec![ClearKind::History],
        "all" => ClearKind::ALL.to_vec(),
        _ => return Err("cookies, cache, site-data, history or all".into()),
    })
}

fn state(ctx: &Ctx, id: &ProfileId) -> Result<Option<BrowserStatus>> {
    Ok(match ctx.runtime.status(id).map_err(anyhow::Error::from_boxed)? {
        RuntimeStatus::Running { browser, .. } => browser,
        RuntimeStatus::Stopped { .. } => None,
    })
}

pub fn run(ctx: &Ctx, a: BrowserArgs) -> Result<()> {
    let svc = ctx.browser();
    match a.cmd {
        Some(BrowserCmd::Cookies { cmd }) => return cookies(ctx, &svc, cmd),
        Some(BrowserCmd::Fonts { system, from, status }) => return fonts(ctx, system, from, status),
        Some(BrowserCmd::Ctl(cmd)) => return ctl::run(ctx, cmd),
        Some(BrowserCmd::Tabs { id }) => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let tabs = svc.tabs(&pid)?;
            println!("{}", serde_json::to_string_pretty(&tabs)?);
            return Ok(());
        }
        None => {}
    }
    let id = ProfileId::try_from(a.id.unwrap_or_default().as_str())?;
    ctx.prepare_secrets_for_profile_id(&id);
    let want_running = !a.close;
    if a.close {
        svc.close(&id)?;
    } else {
        let page = if a.check {
            Some(BrowserPage::Check)
        } else {
            a.url.map(BrowserUrl::try_from).transpose()?.map(BrowserPage::Web)
        };
        svc.open(&id, page, &mut rand::rng())?;
    }
    let t = Instant::now();
    loop {
        match state(ctx, &id)? {
            Some(BrowserStatus::Running { .. }) if want_running => {
                println!("browser running");
                return Ok(());
            }
            Some(BrowserStatus::Stopped { .. }) if !want_running => {
                println!("browser closed");
                return Ok(());
            }
            Some(BrowserStatus::Failed { error, .. }) => bail!("the browser failed: {error}"),
            _ if t.elapsed() > SETTLE => bail!("the browser did not answer in {} s", SETTLE.as_secs()),
            _ => std::thread::sleep(POLL),
        }
    }
}

/// How many missing families are named; the rest are counted.
const MISSING_SHOWN: usize = 10;

fn fonts(ctx: &Ctx, system: FontSystem, from: Vec<PathBuf>, status: bool) -> Result<()> {
    let svc = FontsService::new(&ctx.disks);
    let shown = if status {
        svc.status(system)?
    } else {
        let from = match (system, from.is_empty()) {
            (_, false) => from,
            (FontSystem::MacOs, true) => anclav_store_fs::MAC_FONT_FOLDERS.map(PathBuf::from).to_vec(),
            (FontSystem::Windows, true) => bail!("give the folder of your Windows fonts with --from"),
        };
        svc.take(system, &from)?
            .with_context(|| format!("no font of {} there", system.name()))?
    };
    print_fonts(&shown);
    Ok(())
}

fn print_fonts(s: &FontStatus) {
    if s.taken {
        println!(
            "{}: {} families; {} of the {} every machine has",
            s.os.name(),
            s.families,
            s.base_found,
            s.base
        );
    } else {
        println!("{}: no fonts taken", s.os.name());
    }
    if !s.missing.is_empty() {
        let named: Vec<&str> = s.missing.iter().take(MISSING_SHOWN).map(String::as_str).collect();
        let more = s.missing.len().saturating_sub(MISSING_SHOWN);
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        println!("missing: {}{more}", named.join(", "));
    }
}

type Service<'a> =
    BrowserService<'a, anclav_store_fs::FsProfiles, crate::ctx::Runtime, anclav_store_fs::FsImages>;

fn cookies(ctx: &Ctx, svc: &Service<'_>, cmd: CookiesCmd) -> Result<()> {
    match cmd {
        CookiesCmd::Import { id, file } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let text = std::fs::read_to_string(&file).with_context(|| format!("read {}", file.display()))?;
            let done = svc.import_cookies(&pid, &text)?;
            println!("imported {} cookies", done.cookies);
            if done.dropped > 0 {
                println!(
                    "WARNING: {} entries of the file are not cookies a browser keeps",
                    done.dropped
                );
            }
        }
        CookiesCmd::Export { id, file, netscape } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let format = if netscape {
                CookieFormat::Netscape
            } else {
                CookieFormat::Json
            };
            let out = svc.export_cookies(&pid, format)?;
            anclav_store_fs::write_private_text(&file, &out.text)
                .with_context(|| format!("write {}", file.display()))?;
            println!(
                "exported {} cookies to {} (only you can read it)",
                out.cookies,
                file.display()
            );
        }
        CookiesCmd::Clear { id, kinds } => {
            let pid = ProfileId::try_from(id.as_str())?;
            ctx.prepare_secrets_for_profile_id(&pid);
            let mut all: Vec<ClearKind> = kinds.into_iter().flatten().collect();
            all.dedup();
            svc.clear_data(&pid, &all)?;
            println!("cleared");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_is_a_command_of_its_own() {
        let cli =
            <crate::Cli as clap::Parser>::try_parse_from(["anclav", "browser", "tabs", "work"]).unwrap();
        assert!(matches!(
            cli.cmd,
            crate::Cmd::Browser(BrowserArgs { cmd: Some(BrowserCmd::Tabs { ref id }), .. }) if id == "work"
        ));
    }

    #[test]
    fn browser_url_parses_before_and_after_profile_id() {
        for argv in [
            ["anclav", "browser", "--url", "https://example.com", "work"],
            ["anclav", "browser", "work", "--url", "https://example.com"],
        ] {
            let cli = <crate::Cli as clap::Parser>::try_parse_from(argv).unwrap();
            assert!(
                matches!(
                    cli.cmd,
                    crate::Cmd::Browser(BrowserArgs {
                        cmd: None,
                        id: Some(ref id),
                        url: Some(ref url),
                        check: false,
                        close: false,
                    }) if id == "work" && url == "https://example.com"
                ),
                "unexpected parse for {argv:?}"
            );
        }
    }

    #[test]
    fn clipboard_hold_parses_and_stays_hidden_in_help() {
        for argv in [
            vec!["anclav", "browser", "clipboard-hold", "/tmp/run/view.sock"],
            vec!["anclav", "browser", "clipboard-hold", "--", "/tmp/run/view.sock"],
        ] {
            let cli = <crate::Cli as clap::Parser>::try_parse_from(&argv).unwrap();
            assert!(
                matches!(
                    cli.cmd,
                    crate::Cmd::Browser(ref args)
                        if args.clipboard_hold_socket() == Some(Path::new("/tmp/run/view.sock"))
                ),
                "unexpected parse for {argv:?}"
            );
        }
        let root = <crate::Cli as clap::CommandFactory>::command();
        let browser = root.find_subcommand("browser").unwrap();
        let hold = browser.find_subcommand("clipboard-hold").unwrap();
        assert!(hold.is_hide_set(), "clipboard-hold must be hidden from --help");
    }

    #[test]
    fn kinds_parse_and_all_is_every_kind() {
        assert_eq!(parse_kind("all"), Ok(ClearKind::ALL.to_vec()));
        assert_eq!(parse_kind("site-data"), Ok(vec![ClearKind::SiteData]));
        assert!(parse_kind("passwords").is_err());
    }
}
