//! `anclav harness-cache`: inspect, prefetch, and clear the host-side
//! SHA-256-verified harness binary cache (`<ANCLAV_HOME>/cache/harnesses/`).

use anclav_app::PrefetchOutcome;
use anclav_domain::Harness;
use anyhow::{Context, Result, bail};
use clap::Subcommand;

use crate::ctx::Ctx;

const BYTES_PER_MB: f64 = 1_000_000.0;

#[derive(Debug, Subcommand)]
pub enum HarnessCacheCmd {
    /// Show cached harness binaries, versions, SHA-256 prefixes, and total size.
    Status,
    /// Download and SHA-256 verify a harness into the host cache (for offline installs).
    Prefetch {
        /// Harness id to prefetch (omit with `--all` to cache every catalog harness).
        harness: Option<String>,
        /// Prefetch every harness in the catalog.
        #[arg(long)]
        all: bool,
    },
    /// Remove every cached harness binary from the host cache.
    Clear,
}

pub fn run(ctx: &Ctx, cmd: HarnessCacheCmd) -> Result<()> {
    let svc = ctx.harness_cache_service();
    match cmd {
        HarnessCacheCmd::Status => {
            let summary = svc.status()?;
            if summary.count == 0 {
                println!("harness cache is empty (0 B)");
                return Ok(());
            }
            for e in &summary.entries {
                let short_sha = &e.sha256[..e.sha256.len().min(12)];
                println!(
                    "{:<12} {:<12} {:<20} {:>8}  sha256:{short_sha}",
                    e.harness.id(),
                    e.arch.as_str(),
                    e.version.as_str(),
                    format_size(e.size),
                );
            }
            println!(
                "{} cached ({} total)",
                summary.count,
                format_size(summary.total_bytes)
            );
        }
        HarnessCacheCmd::Prefetch { harness, all } => {
            let targets = match (harness, all) {
                (None, true) => Harness::ALL.to_vec(),
                (Some(id), false) => vec![parse_harness(&id)?],
                (Some(_), true) => bail!("pass either a harness id or --all, not both"),
                (None, false) => bail!("pass a harness id or --all"),
            };
            for h in targets {
                match svc.prefetch(h)? {
                    PrefetchOutcome::AlreadyCached(e) => {
                        println!(
                            "{} {} already cached ({})",
                            e.harness.id(),
                            e.version.as_str(),
                            format_size(e.size)
                        );
                    }
                    PrefetchOutcome::Downloaded(e) => {
                        println!(
                            "{} {} cached ({})",
                            e.harness.id(),
                            e.version.as_str(),
                            format_size(e.size)
                        );
                    }
                }
            }
        }
        HarnessCacheCmd::Clear => {
            let cleared = svc.clear()?;
            if cleared.count == 0 {
                println!("harness cache is already empty");
            } else {
                println!(
                    "cleared {} cached harness(es), freed {}",
                    cleared.count,
                    format_size(cleared.bytes)
                );
            }
        }
    }
    Ok(())
}

fn parse_harness(s: &str) -> Result<Harness> {
    let ids: Vec<&str> = Harness::ALL.into_iter().map(Harness::id).collect();
    Harness::from_id(s).with_context(|| format!("unknown harness {s}; one of: {}", ids.join(", ")))
}

#[allow(clippy::cast_precision_loss, reason = "human-readable file size display")]
fn format_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / BYTES_PER_MB)
    } else if bytes >= 1_000 {
        format!("{:.1} KB", bytes as f64 / 1_000.0)
    } else {
        format!("{bytes} B")
    }
}
