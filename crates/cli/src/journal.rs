//! `anclav journal <profile>`: the agents' requests to the model APIs (ADR
//! 0025), one line each; `--entry N` one with its bodies as JSON; `--clear`;
//! `--set on|off|keep` the settings for the next start.

use anclav_domain::{JournalSettings, ProfileId, shown};
use anyhow::{Result, bail};
use clap::Args;

use crate::ctx::Ctx;

#[derive(Args)]
pub struct JournalArgs {
    id: String,
    /// One request with its request and answer, as JSON.
    #[arg(long)]
    entry: Option<u64>,
    /// Empty the journal.
    #[arg(long)]
    clear: bool,
    /// From the next start: `on` (read, memory only), `keep` (also on disk), `off`.
    #[arg(long)]
    set: Option<String>,
}

pub fn run(ctx: &Ctx, a: &JournalArgs) -> Result<()> {
    let id = ProfileId::try_from(a.id.as_str())?;
    ctx.prepare_secrets_for_profile_id(&id);
    let svc = ctx.journal();
    if let Some(s) = &a.set {
        let settings = match s.as_str() {
            "on" => JournalSettings {
                on: true,
                keep: false,
            },
            "keep" => JournalSettings { on: true, keep: true },
            "off" => JournalSettings {
                on: false,
                keep: false,
            },
            other => bail!("--set takes on, keep or off, not {other}"),
        };
        svc.set(&id, settings)?;
        println!("journal: {s} from the next start");
        return Ok(());
    }
    if a.clear {
        svc.clear(&id)?;
        println!("journal cleared");
        return Ok(());
    }
    if let Some(row) = a.entry {
        match svc.entry(&id, row)? {
            Some(e) => println!("{}", serde_json::to_string_pretty(&e)?),
            None => bail!("no request {row} in the journal"),
        }
        return Ok(());
    }
    let view = svc.page(&id, 0)?;
    if view.page.running && !view.page.reading && view.settings.on {
        println!("note: the machine does not trust the reader (an older guest image?)");
    }
    for r in view.page.rows {
        let u = r.usage;
        let n = |v: Option<u64>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        println!(
            "{} {} {} {} {} {} in={} out={} cache_read={} cache_write={} {}ms {:?} {}",
            r.id,
            shown(&r.tool),
            shown(&r.provider),
            shown(r.model.as_deref().unwrap_or("-")),
            shown(&r.method),
            shown(&r.path),
            n(u.input),
            n(u.output),
            n(u.cache_read),
            n(u.cache_write),
            r.duration_ms,
            r.outcome,
            r.status
                .map_or_else(|| shown(r.note.as_deref().unwrap_or_default()), |s| s.to_string()),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn text_from_the_machine_cannot_drive_the_terminal() {
        assert_eq!(shown("claude-opus-5"), "claude-opus-5");
        let evil = "m\u{1b}]52;c;aGk=\u{7}\u{1b}[2J\nx y\u{202e}";
        let out = shown(evil);
        assert!(!out.chars().any(|c| c.is_control() || c == '\u{202e}'), "{out}");
        assert!(out.starts_with("m\\u{1b}]52"), "{out}");
    }
}
