//! `anclav browser-addons <profile> list|install <xpi>|enable <id>|disable <id>|rm <id>`:
//! manages per-profile browser extensions (ADR 0013) via `BrowserService`.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use anclav_app::{AppError, BrowserService};
use anclav_domain::{ADDON_BYTES_MAX, AddonError, AddonId, BrowserAddon, ProfileId};
use anclav_store_fs::{FsImages, FsProfiles};
use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use rand::rng;

use crate::ctx::{Ctx, Runtime};
use crate::safe_file::open_regular_file_nofollow;

#[derive(Args, Debug)]
pub struct BrowserAddonsArgs {
    /// Profile id.
    pub profile: String,
    #[command(subcommand)]
    pub cmd: BrowserAddonsCmd,
}

#[derive(Subcommand, Debug)]
pub enum BrowserAddonsCmd {
    /// List browser extensions installed in this profile.
    List,
    /// Inspect and install a local `.xpi` extension (browser must be closed).
    Install {
        /// Path to a local `.xpi` package (<= 50 MiB).
        path: PathBuf,
    },
    /// Enable an installed extension (applies on the browser's next start).
    Enable {
        /// Extension id.
        id: String,
    },
    /// Disable an installed extension (applies on the browser's next start).
    Disable {
        /// Extension id.
        id: String,
    },
    /// Remove an installed extension (browser must be closed).
    Rm {
        /// Extension id.
        id: String,
    },
}

pub fn run(ctx: &Ctx, args: BrowserAddonsArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.profile.as_str())?;
    match args.cmd {
        BrowserAddonsCmd::List => list(ctx, &pid),
        BrowserAddonsCmd::Install { path } => install(ctx, &pid, &path),
        BrowserAddonsCmd::Enable { id } => set_enabled(ctx, &pid, &id, true),
        BrowserAddonsCmd::Disable { id } => set_enabled(ctx, &pid, &id, false),
        BrowserAddonsCmd::Rm { id } => remove(ctx, &pid, &id),
    }
}

fn list(ctx: &Ctx, pid: &ProfileId) -> Result<()> {
    let profile = ctx.profile_service().get(pid)?;
    let addons: &[BrowserAddon] = profile
        .browser
        .as_ref()
        .map_or(&[], anclav_domain::BrowserPersona::addons);
    if addons.is_empty() {
        println!("no browser extensions installed");
        return Ok(());
    }
    for addon in addons {
        println!("{}", format_addon_row(addon));
    }
    Ok(())
}

pub(crate) fn format_addon_row(addon: &BrowserAddon) -> String {
    let state = if addon.enabled { "enabled" } else { "disabled" };
    format!(
        "{:<32} {:<9} {:<12} {}",
        addon.id.as_str(),
        state,
        sanitize(&addon.version),
        sanitize(&addon.name),
    )
}

fn install(ctx: &Ctx, pid: &ProfileId, path: &Path) -> Result<()> {
    let profile = ctx.profile_service().get(pid)?;
    let bytes = read_xpi_bounded(path)?;
    // Inspect locally before unlocking secrets or talking to a remote server.
    let _ = BrowserService::<FsProfiles, Runtime, FsImages>::inspect_addon_bytes(&bytes)?;
    let (_, addon) = ctx.browser_for(&profile).install_addon(pid, &bytes, &mut rng())?;
    println!(
        "installed extension {} ({} {})",
        addon.id.as_str(),
        sanitize(&addon.name),
        sanitize(&addon.version),
    );
    Ok(())
}

fn set_enabled(ctx: &Ctx, pid: &ProfileId, addon_id: &str, enabled: bool) -> Result<()> {
    let aid = AddonId::try_from(addon_id).map_err(AppError::Addon)?;
    let profile = ctx.profile_service().get(pid)?;
    let svc = ctx.browser_for(&profile);
    svc.set_addon_enabled(pid, &aid, enabled, &mut rng())?;
    let state = if enabled { "enabled" } else { "disabled" };
    println!("{state} extension {}", aid.as_str());
    if svc.changed_since_start(pid).unwrap_or(false) {
        println!("note: close and reopen the browser to apply");
    }
    Ok(())
}

fn remove(ctx: &Ctx, pid: &ProfileId, addon_id: &str) -> Result<()> {
    let aid = AddonId::try_from(addon_id).map_err(AppError::Addon)?;
    let profile = ctx.profile_service().get(pid)?;
    ctx.browser_for(&profile).remove_addon(pid, &aid)?;
    println!("removed extension {}", aid.as_str());
    Ok(())
}

pub(crate) fn read_xpi_bounded(path: &Path) -> Result<Vec<u8>> {
    let (file, len) = open_regular_file_nofollow(path, "install extension")?;
    if len > ADDON_BYTES_MAX as u64 {
        return Err(AppError::Addon(AddonError::TooLarge).into());
    }
    let mut bytes = Vec::new();
    file.take(ADDON_BYTES_MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {}", path.display()))?;
    if bytes.len() > ADDON_BYTES_MAX {
        return Err(AppError::Addon(AddonError::TooLarge).into());
    }
    Ok(bytes)
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use anclav_app::ProfileStore;
    use anclav_domain::BrowserPersona;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn list_enable_disable_work_and_bad_xpi_is_rejected_before_guest() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let mut r = StdRng::seed_from_u64(53);
        let p = ctx.profile_service().create("AddonBox", &mut r).unwrap();

        // Seed an installed addon in the profile's browser persona.
        let mut stored = ctx.profiles.load(&p.id).unwrap().unwrap();
        let mut persona = BrowserPersona::generate(&mut r);
        let aid = AddonId::try_from("test-ext").unwrap();
        persona
            .add_addon(BrowserAddon {
                id: aid.clone(),
                name: "Test\x1b[31m Extension".into(),
                version: "1.2.3".into(),
                sha256: "a".repeat(64),
                enabled: true,
            })
            .unwrap();
        stored.browser = Some(persona);
        ctx.profiles.save(&stored).unwrap();

        // Row formatting sanitizes control chars.
        let row = format_addon_row(&stored.browser.as_ref().unwrap().addons()[0]);
        assert!(
            row.contains("test-ext") && row.contains("enabled") && row.contains("1.2.3"),
            "{row}"
        );
        assert!(!row.chars().any(char::is_control), "{row}");

        // Disable & re-enable persist via BrowserService.
        set_enabled(&ctx, &p.id, "test-ext", false).unwrap();
        let after_off = ctx.profiles.load(&p.id).unwrap().unwrap();
        assert!(!after_off.browser.unwrap().addons()[0].enabled);

        set_enabled(&ctx, &p.id, "test-ext", true).unwrap();
        let after_on = ctx.profiles.load(&p.id).unwrap().unwrap();
        assert!(after_on.browser.unwrap().addons()[0].enabled);

        // Bad addon id is rejected cleanly.
        assert!(set_enabled(&ctx, &p.id, "../evil", true).is_err());

        // Non-zip local file fails local inspection without needing a running VM.
        let bad_xpi = dir.path().join("bad.xpi");
        std::fs::write(&bad_xpi, b"not a zip archive").unwrap();
        assert!(install(&ctx, &p.id, &bad_xpi).is_err());

        #[cfg(unix)]
        {
            let link = dir.path().join("link.xpi");
            std::os::unix::fs::symlink(&bad_xpi, &link).unwrap();
            let err = read_xpi_bounded(&link).unwrap_err().to_string();
            assert!(err.contains("symlink"), "{err}");

            let fifo = dir.path().join("pipe.xpi");
            let status = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
            assert!(status.success());
            let err_fifo = read_xpi_bounded(&fifo).unwrap_err().to_string();
            assert!(err_fifo.contains("non-regular"), "{err_fifo}");
        }
    }
}
