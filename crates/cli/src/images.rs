//! The guest image: imported from a build, or downloaded as published
//! (ADR 0027), straight from this computer; the old ones tidied after.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use anclav_app::{ImageStep, ImageUpdate, MachineRuntime};
use anclav_release::{BuiltIn, ReleaseSource};
use anyhow::{Result, anyhow};
use clap::Args;

use crate::ctx::Ctx;

/// How often the download's line is redrawn: every this many per mille.
const PROGRESS_STEP: u64 = 5;
const PER_MILLE: u64 = 1000;

#[derive(Args)]
pub struct UpdateArgs {
    /// Only say whether a newer image is published.
    #[arg(long)]
    check: bool,
}

#[derive(Args)]
pub struct SourceArgs {
    /// The address releases are fetched from (none: show the one in use).
    url: Option<String>,
    /// Go back to the address built into anclav.
    #[arg(long, conflicts_with = "url")]
    clear: bool,
}

pub fn import(ctx: &Ctx, dir: &Path) -> Result<()> {
    let id = ctx.images.import(dir).map_err(anyhow::Error::from_boxed)?;
    println!("current image: {id}");
    tidy(ctx)
}

pub fn update(ctx: &Ctx, args: &UpdateArgs) -> Result<()> {
    let source = source(ctx)?;
    let update = ImageUpdate {
        releases: source.as_ref(),
        images: &ctx.images,
        guest_protocol: ctx.runtime.guest_protocol(),
    };
    let Some(offer) = update.check()? else {
        println!("the guest image is up to date");
        return Ok(());
    };
    println!("published: {} ({} MB)", offer.image, offer.bytes / 1_000_000);
    if args.check {
        return Ok(());
    }
    eprintln!("downloading from this computer, not through a profile's exit");
    let mut shown = None;
    let installed = update.install(
        &offer,
        &mut |p| {
            let mille = p.done.saturating_mul(PER_MILLE) / p.total.max(1) / PROGRESS_STEP;
            if shown != Some((p.step, mille)) {
                shown = Some((p.step, mille));
                let word = match p.step {
                    ImageStep::Download => "downloading",
                    ImageStep::Check => "checking",
                    ImageStep::Import => "importing",
                };
                eprint!("\r{word} {} / {} MB   ", p.done / 1_000_000, p.total / 1_000_000);
                let _ = std::io::stderr().flush();
            }
        },
        &AtomicBool::new(false),
    )?;
    eprintln!();
    if let Some(why) = &installed.leftover {
        eprintln!("the downloaded files could not be removed ({why}): they are in the way, delete them");
    }
    println!("current image: {}", installed.id);
    tidy(ctx)
}

pub fn set_source(ctx: &Ctx, args: &SourceArgs) -> Result<()> {
    if args.clear || args.url.is_some() {
        ctx.settings
            .update(|s| s.image_source.url.clone_from(&args.url))
            .map_err(anyhow::Error::from_boxed)?;
    }
    let set = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .image_source
        .url;
    let built_in = BuiltIn::this_build();
    match set.as_deref().or(built_in.url()) {
        Some(url) => println!("{url}{}", if set.is_some() { "" } else { " (built in)" }),
        None => println!("none: no guest image is published yet; build it with image/builder"),
    }
    Ok(())
}

/// The published releases at the person's address or the built-in one.
fn source(ctx: &Ctx) -> Result<Option<ReleaseSource>> {
    let s = ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .image_source;
    ReleaseSource::new(
        s.url.as_deref(),
        s.proxy.as_deref(),
        &BuiltIn::this_build(),
        &ctx.layout.image_downloads(),
    )
    .map_err(|e| anyhow!(e))
}

/// Old images go after an import while the person keeps that on.
fn tidy(ctx: &Ctx) -> Result<()> {
    if ctx
        .settings
        .load()
        .map_err(anyhow::Error::from_boxed)?
        .remove_old_images
    {
        let removed = ctx.image_service().remove_unused()?;
        if removed.images > 0 {
            println!(
                "removed {} old image(s), {} MiB",
                removed.images,
                removed.bytes >> 20
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod tests;
