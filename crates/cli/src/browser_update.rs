//! `anclav browser-update check|download`: checks GitHub Releases for newer
//! Camoufox Linux arm64 builds and installs a local override ISO (never through
//! a profile's exit).

use std::fs;
use std::io::Write as _;
use std::sync::atomic::AtomicBool;

use anclav_app::{
    AppError, BrowserUpdateError, BrowserUpdateReport, BrowserUpdateService, CamoufoxRelease,
    CamoufoxReleases, is_valid_camoufox_tag,
};
use anclav_release::{CamoufoxDownloader, CamoufoxReleaseCheck};
use anyhow::Result;
use clap::Subcommand;

use crate::ctx::Ctx;

/// Progress redraw cadence in per mille (every 0.5%).
const PROGRESS_STEP: u64 = 5;
const PER_MILLE: u64 = 1000;
const BYTES_PER_MB: u64 = 1_000_000;

#[derive(Subcommand, Debug, Clone, Copy)]
pub enum BrowserUpdateCmd {
    /// Check GitHub Releases for a newer Camoufox browser build.
    Check,
    /// Download and install the latest Linux arm64 Camoufox browser override ISO.
    Download,
}

#[derive(Debug, PartialEq, Eq)]
enum DownloadPlan {
    UpToDate(String),
    Download(CamoufoxRelease),
}

pub fn run(ctx: &Ctx, cmd: BrowserUpdateCmd) -> Result<()> {
    match cmd {
        BrowserUpdateCmd::Check => check(ctx),
        BrowserUpdateCmd::Download => download(ctx),
    }
}

fn check(ctx: &Ctx) -> Result<()> {
    let releases = CamoufoxReleaseCheck::new();
    let report = check_with(ctx, &releases)?;
    for line in format_check_report(&report) {
        println!("{line}");
    }
    Ok(())
}

pub(crate) fn check_with(ctx: &Ctx, releases: &impl CamoufoxReleases) -> Result<BrowserUpdateReport> {
    Ok(BrowserUpdateService {
        releases,
        images: &ctx.images,
    }
    .check()?)
}

fn plan_download(ctx: &Ctx, releases: &impl CamoufoxReleases) -> Result<DownloadPlan> {
    let report = check_with(ctx, releases)?;
    if !is_valid_camoufox_tag(&report.latest.tag_name) {
        return Err(AppError::BrowserUpdate(BrowserUpdateError::Malformed).into());
    }
    if !report.update_available {
        return Ok(DownloadPlan::UpToDate(report.current_tag));
    }
    if !report.latest.has_arm64_asset || report.latest.asset_url.is_none() {
        return Err(AppError::BrowserUpdate(BrowserUpdateError::NoArm64Asset).into());
    }
    Ok(DownloadPlan::Download(report.latest))
}

fn format_tag(tag: &str) -> String {
    if is_valid_camoufox_tag(tag) {
        return tag.to_owned();
    }
    let clean: String = tag
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    format!("{} (invalid tag)", clean.trim())
}

pub(crate) fn format_check_report(report: &BrowserUpdateReport) -> Vec<String> {
    let source = if report.override_installed {
        " (override)"
    } else if report.browser_installed_in_image {
        " (image)"
    } else {
        " (pinned)"
    };
    let pre = if report.latest.prerelease {
        " (prerelease)"
    } else {
        ""
    };
    let status = if report.update_available {
        "available"
    } else {
        "up to date"
    };
    let has_arm64 = report.latest.has_arm64_asset && report.latest.asset_url.is_some();
    let asset = if has_arm64 {
        match report.latest.asset_bytes {
            Some(bytes) => format!("yes ({} MB)", bytes / BYTES_PER_MB),
            None => "yes".to_owned(),
        }
    } else {
        "no".to_owned()
    };
    let mut lines = vec![
        format!("current      {}{source}", format_tag(&report.current_tag)),
        format!("latest       {}{pre}", format_tag(&report.latest.tag_name)),
        format!("update       {status}"),
        format!("arm64 asset  {asset}"),
    ];
    if !report.browser_installed_in_image {
        lines.push("note         current guest image has no browser layer".to_owned());
    }
    lines
}

fn progress_update(
    known_total: bool,
    saw_larger_total: &mut bool,
    shown: &mut Option<(bool, u64)>,
    done: u64,
    total: u64,
) -> Option<String> {
    if total > done {
        *saw_larger_total = true;
    }
    let has_total = (known_total || *saw_larger_total) && total > 0;
    if has_total {
        let bucket = done.saturating_mul(PER_MILLE) / total.max(1) / PROGRESS_STEP;
        if *shown != Some((true, bucket)) {
            *shown = Some((true, bucket));
            return Some(format!(
                "\rdownloading {} / {} MB   ",
                done / BYTES_PER_MB,
                total / BYTES_PER_MB
            ));
        }
    } else {
        let mb = done / BYTES_PER_MB;
        if *shown != Some((false, mb)) {
            *shown = Some((false, mb));
            return Some(format!("\rdownloading {mb} MB   "));
        }
    }
    None
}

fn download(ctx: &Ctx) -> Result<()> {
    let releases = CamoufoxReleaseCheck::new();
    let release = match plan_download(ctx, &releases)? {
        DownloadPlan::UpToDate(current) => {
            println!("Camoufox is up to date ({})", format_tag(&current));
            return Ok(());
        }
        DownloadPlan::Download(release) => release,
    };
    eprintln!(
        "downloading Camoufox {} from GitHub Releases (not through a profile's exit)...",
        release.tag_name
    );
    let staged = anclav_store_fs::browser_override_staging_zip(&ctx.layout)?;
    let known_total = release.asset_bytes.is_some();
    let mut saw_larger_total = false;
    let mut shown = None;
    let cancel = AtomicBool::new(false);
    let downloaded = CamoufoxDownloader::new().download(
        &release,
        &staged,
        &mut |done, total| {
            if let Some(line) = progress_update(known_total, &mut saw_larger_total, &mut shown, done, total) {
                eprint!("{line}");
                let _ = std::io::stderr().flush();
            }
        },
        &cancel,
    );
    eprintln!();
    let downloaded = match downloaded {
        Ok(d) => d,
        Err(e) => {
            let _ = fs::remove_file(&staged);
            return Err(AppError::BrowserUpdate(e).into());
        }
    };
    if let Err(e) = anclav_store_fs::install_browser_override(
        &ctx.layout,
        &staged,
        &downloaded.tag,
        &downloaded.sha256,
        downloaded.bytes,
    ) {
        let _ = fs::remove_file(&staged);
        return Err(anyhow::Error::from_boxed(e));
    }
    println!(
        "installed Camoufox {} ({} MB)",
        downloaded.tag,
        downloaded.bytes / BYTES_PER_MB
    );
    println!("note: running machines keep their previous browser until restarted");
    Ok(())
}

#[cfg(test)]
mod tests {
    use anclav_app::{AdapterError, PINNED_CAMOUFOX_TAG};

    use super::*;

    struct FakeReleases(CamoufoxRelease);

    impl CamoufoxReleases for FakeReleases {
        fn latest(&self) -> std::result::Result<CamoufoxRelease, AdapterError> {
            Ok(self.0.clone())
        }
    }

    fn sample_release(tag: &str, arm64: bool) -> CamoufoxRelease {
        CamoufoxRelease {
            tag_name: tag.into(),
            name: None,
            published_at: None,
            html_url: None,
            release_notes: String::new(),
            prerelease: tag.contains('-'),
            has_arm64_asset: arm64,
            asset_name: arm64.then(|| "camoufox-lin.arm64.zip".into()),
            asset_url: arm64.then(|| {
                format!("https://github.com/daijro/camoufox/releases/download/{tag}/camoufox-lin.arm64.zip")
            }),
            asset_bytes: arm64.then_some(120 * BYTES_PER_MB),
            asset_sha256: None,
        }
    }

    #[test]
    fn check_reports_available_update_sanitizes_malformed_tags_and_respects_up_to_date() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());

        let newer = FakeReleases(sample_release("v999.0-beta.1", true));
        let report = check_with(&ctx, &newer).unwrap();
        assert_eq!(report.current_tag, PINNED_CAMOUFOX_TAG);
        assert!(report.update_available);
        let text = format_check_report(&report).join("\n");
        assert!(text.contains("v999.0-beta.1 (prerelease)"), "{text}");
        assert!(text.contains("update       available"), "{text}");
        assert!(text.contains("arm64 asset  yes (120 MB)"), "{text}");
        assert!(matches!(
            plan_download(&ctx, &newer).unwrap(),
            DownloadPlan::Download(_)
        ));

        // Up-to-date release skips download instead of overwriting local override.
        let same = FakeReleases(sample_release(PINNED_CAMOUFOX_TAG, true));
        assert_eq!(
            plan_download(&ctx, &same).unwrap(),
            DownloadPlan::UpToDate(PINNED_CAMOUFOX_TAG.into())
        );

        // Newer release without arm64 asset fails cleanly.
        let no_asset = FakeReleases(sample_release("v999.0-beta.2", false));
        assert!(plan_download(&ctx, &no_asset).is_err());

        // Malformed tag with ANSI/BiDi sequences is sanitized in check output and rejected for download.
        let evil = FakeReleases(sample_release("v999\x1b[31m\u{202e}../bad", true));
        let evil_report = check_with(&ctx, &evil).unwrap();
        let evil_text = format_check_report(&evil_report).join("\n");
        assert!(
            !evil_text
                .chars()
                .any(|c| c.is_control() && c != '\n' || c == '\u{202e}'),
            "{evil_text}"
        );
        assert!(evil_text.contains("(invalid tag)"), "{evil_text}");
        assert!(plan_download(&ctx, &evil).is_err());
    }

    #[test]
    fn progress_updates_when_total_is_unknown_and_equals_done() {
        let mut saw_larger = false;
        let mut shown = None;
        let p1 = progress_update(false, &mut saw_larger, &mut shown, BYTES_PER_MB, BYTES_PER_MB);
        let p2 = progress_update(
            false,
            &mut saw_larger,
            &mut shown,
            2 * BYTES_PER_MB,
            2 * BYTES_PER_MB,
        );
        let p3 = progress_update(
            false,
            &mut saw_larger,
            &mut shown,
            2 * BYTES_PER_MB + 100,
            2 * BYTES_PER_MB + 100,
        );
        assert_eq!(p1.as_deref(), Some("\rdownloading 1 MB   "));
        assert_eq!(p2.as_deref(), Some("\rdownloading 2 MB   "));
        assert_eq!(p3, None);
    }
}
