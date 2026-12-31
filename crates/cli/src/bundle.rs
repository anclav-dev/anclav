//! `anclav export`, `anclav import`, and `anclav inspect-bundle`: encrypted `.anclav`
//! single-file profile bundles.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};

use anclav_domain::{
    BundleDiskMode, BundleExportOptions, BundleImportOptions, BundleManifest, EventKind, MachineEvent,
    ProfileId,
};
use anyhow::{Context, Result, bail};
use clap::Args;
use zeroize::Zeroizing;

use crate::ctx::Ctx;
use crate::events::format_utc_timestamp;
use crate::safe_file::open_regular_file_nofollow;
use crate::secret_input;
use crate::show::show;

const MAX_PASSPHRASE_FILE_BYTES: u64 = 4096;

#[expect(clippy::struct_excessive_bools, reason = "clap CLI flags")]
#[derive(Args, Debug)]
pub struct ExportArgs {
    /// Profile id to export.
    pub profile: String,
    /// Destination `.anclav` bundle file path.
    pub out: PathBuf,
    /// Include the stopped machine’s disk. Sparse images use v2 unless --legacy-format is set.
    #[arg(long, conflicts_with = "with_data")]
    pub with_disk: bool,
    /// Include cross-OS portable user data ($HOME: browser, files, configs) without the OS disk.
    #[arg(long, conflicts_with = "with_disk")]
    pub with_data: bool,
    /// Write v1 for older readers. They may still reject disks over 64 GiB.
    #[arg(long, requires = "with_disk")]
    pub legacy_format: bool,
    /// Exclude saved credentials (proxy passwords, WireGuard keys, API keys, secret variables, and Profile Vault logins & 2FA codes).
    #[arg(long)]
    pub no_secrets: bool,
    /// Read the encryption passphrase from the first line of this file instead of prompting.
    #[arg(long)]
    pub passphrase_file: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct ImportArgs {
    /// Source `.anclav` bundle file path.
    pub path: PathBuf,
    /// Optional display name for the newly imported profile.
    #[arg(long)]
    pub name: Option<String>,
    /// Allow a trusted bundle to decompress a disk larger than 64 GiB (up to 256 GiB).
    #[arg(long)]
    pub allow_large_disk: bool,
    /// Read the decryption passphrase from the first line of this file instead of prompting.
    #[arg(long)]
    pub passphrase_file: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct InspectBundleArgs {
    /// Source `.anclav` bundle file path.
    pub path: PathBuf,
    /// Read the decryption passphrase from the first line of this file instead of prompting.
    #[arg(long)]
    pub passphrase_file: Option<PathBuf>,
}

pub fn export(ctx: &Ctx, args: &ExportArgs) -> Result<()> {
    let pid = ProfileId::try_from(args.profile.as_str())?;
    if args.no_secrets {
        ctx.prepare_secrets_for_profile_id(&pid);
    } else {
        ctx.prepare_secrets();
    }
    let passphrase = read_passphrase(args.passphrase_file.as_deref(), true)?;
    let disk_mode = if args.with_disk {
        BundleDiskMode::FullDisk
    } else if args.with_data {
        BundleDiskMode::UserData
    } else {
        BundleDiskMode::None
    };
    let options = BundleExportOptions {
        include_secrets: !args.no_secrets,
        disk_mode,
        legacy_format: args.legacy_format,
    };
    let guest_data = ctx.ssh_user_data();
    let report = ctx.bundles().export_with_guest_data(
        &pid,
        &args.out,
        passphrase.as_str(),
        options,
        env!("CARGO_PKG_VERSION"),
        Some(&guest_data),
    )?;
    let event = MachineEvent::new(EventKind::ProfileExported)
        .fact("secrets", yes_no(report.manifest.includes_secrets))
        .fact("disk", yes_no(report.manifest.includes_disk))
        .fact("user_data", yes_no(report.manifest.includes_user_data));
    let _ = ctx.events.record(&pid, event);
    println!(
        "exported {} to {} ({} bytes)",
        pid,
        args.out.display(),
        report.output_bytes
    );
    Ok(())
}

pub fn inspect(ctx: &Ctx, args: &InspectBundleArgs) -> Result<()> {
    let passphrase = read_passphrase(args.passphrase_file.as_deref(), false)?;
    let manifest = ctx.bundles().inspect(&args.path, passphrase.as_str())?;
    print_manifest(&manifest);
    Ok(())
}

pub fn import(ctx: &Ctx, args: &ImportArgs) -> Result<()> {
    ctx.prepare_secrets();
    let passphrase = read_passphrase(args.passphrase_file.as_deref(), false)?;
    let options = BundleImportOptions {
        name_override: args.name.clone(),
        approved_disk_bytes: args
            .allow_large_disk
            .then_some(anclav_domain::BUNDLE_MAX_DISK_BYTES),
    };
    let (profile, manifest) = ctx.bundles().import(&args.path, passphrase.as_str(), &options)?;
    let event = MachineEvent::new(EventKind::ProfileImported)
        .fact("secrets", yes_no(manifest.includes_secrets))
        .fact("disk", yes_no(manifest.includes_disk))
        .fact("user_data", yes_no(manifest.includes_user_data));
    let _ = ctx.events.record(&profile.id, event);
    show(&profile);
    Ok(())
}

fn print_manifest(m: &BundleManifest) {
    println!("profile:   {}", sanitize_terminal(&m.profile_name));
    println!("exported:  {}", format_utc_timestamp(m.exported_at_unix));
    println!(
        "version:   format {} (app {})",
        m.format_version,
        sanitize_terminal(&m.app_version)
    );
    println!(
        "resources: {} cores, {} MiB RAM, {} MiB disk",
        m.resources.cores, m.resources.memory_mib, m.resources.disk_mib
    );
    let kind = sanitize_terminal(&m.exit_kind);
    match &m.exit_endpoint {
        Some(ep) => println!("exit:      {kind} ({})", sanitize_terminal(ep)),
        None => println!("exit:      {kind}"),
    }
    let modules = if m.modules.is_empty() {
        "none".to_owned()
    } else {
        m.modules
            .iter()
            .map(|item| sanitize_terminal(item))
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("modules:   {modules}");
    println!(
        "secrets:   {}",
        if m.includes_secrets {
            format!("included ({} items)", m.secret_count)
        } else {
            "not included".to_owned()
        }
    );
    println!(
        "disk:      {}",
        if m.includes_disk {
            let arch = m
                .disk_arch
                .as_deref()
                .map(|a| format!(", {}", sanitize_terminal(a)))
                .unwrap_or_default();
            format!(
                "included ({} bytes allocated, {} bytes logical{arch})",
                m.disk_allocated_bytes, m.disk_logical_bytes
            )
        } else {
            "not included".to_owned()
        }
    );
    if m.includes_user_data {
        println!("user data: included ({} bytes, cross-OS)", m.user_data_bytes);
    }
}

fn sanitize_terminal(text: &str) -> String {
    anclav_domain::redact(text)
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
            {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn read_passphrase(file: Option<&Path>, confirm: bool) -> Result<Zeroizing<String>> {
    if let Some(path) = file {
        let (f, len) = open_regular_file_nofollow(path, "read passphrase")?;
        if len > MAX_PASSPHRASE_FILE_BYTES {
            bail!("passphrase file {} is too large", path.display());
        }
        let mut raw = Zeroizing::new(String::new());
        f.take(MAX_PASSPHRASE_FILE_BYTES + 1)
            .read_to_string(&mut raw)
            .with_context(|| format!("read {}", path.display()))?;
        if raw.len() as u64 > MAX_PASSPHRASE_FILE_BYTES {
            bail!("passphrase file {} is too large", path.display());
        }
        return Ok(Zeroizing::new(secret_input::first_line(&raw)));
    }
    let first = Zeroizing::new(secret_input::read_secret("Passphrase: ")?);
    if confirm && std::io::stdin().is_terminal() {
        let second = Zeroizing::new(secret_input::read_secret("Confirm passphrase: ")?);
        if first != second {
            bail!("passphrases do not match");
        }
    }
    Ok(first)
}

const fn yes_no(flag: bool) -> &'static str {
    if flag { "yes" } else { "no" }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn legacy_export_requires_a_disk() {
        use clap::Parser;
        let args = ["anclav", "export", "work", "work.anclav", "--legacy-format"];
        assert!(crate::Cli::try_parse_from(args).is_err());
        let cli = crate::Cli::try_parse_from(args.into_iter().chain(["--with-disk"])).unwrap();
        assert!(matches!(cli.cmd, crate::Cmd::Export(args) if args.legacy_format));
    }

    #[test]
    fn large_disk_import_requires_an_explicit_flag() {
        use clap::Parser;
        let cli =
            crate::Cli::try_parse_from(["anclav", "import", "test.anclav", "--allow-large-disk"]).unwrap();
        assert!(matches!(cli.cmd, crate::Cmd::Import(args) if args.allow_large_disk));
    }

    #[test]
    fn cli_exports_the_same_sparse_disk_in_both_formats() {
        use std::os::unix::fs::FileExt;
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let profile = ctx
            .profile_service()
            .create("Sparse", &mut StdRng::seed_from_u64(7))
            .unwrap();
        let source = ctx.layout.profile(&profile.id).join("disk.raw");
        let file = std::fs::File::create(&source).unwrap();
        file.write_all_at(b"head", 0).unwrap();
        file.set_len(4 << 20).unwrap();
        drop(file);
        let pw = dir.path().join("pw");
        std::fs::write(&pw, "compatibility-test").unwrap();
        for (legacy_format, version) in [(false, 2), (true, 1)] {
            let out = dir.path().join(format!("v{version}.anclav"));
            export(
                &ctx,
                &ExportArgs {
                    profile: profile.id.to_string(),
                    out: out.clone(),
                    with_disk: true,
                    with_data: false,
                    legacy_format,
                    no_secrets: true,
                    passphrase_file: Some(pw.clone()),
                },
            )
            .unwrap();
            let header = std::fs::read(&out).unwrap();
            assert_eq!(u16::from_le_bytes([header[8], header[9]]), version);
            let (copy, manifest) = ctx
                .bundles()
                .import(&out, "compatibility-test", &BundleImportOptions::default())
                .unwrap();
            assert_eq!(manifest.format_version, version);
            let restored = std::fs::read(ctx.layout.profile(&copy.id).join("disk.raw")).unwrap();
            assert!(restored == std::fs::read(&source).unwrap());
        }
    }

    #[test]
    fn cli_export_inspect_and_import_round_trip_with_passphrase_file() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        let p = ctx
            .profile_service()
            .create("Bundle CLI", &mut StdRng::seed_from_u64(7))
            .unwrap();
        let pw_file = dir.path().join("pw.txt");
        std::fs::write(&pw_file, "cli-test-passphrase\n").unwrap();
        let out_file = dir.path().join("bundle.anclav");

        export(
            &ctx,
            &ExportArgs {
                profile: p.id.to_string(),
                out: out_file.clone(),
                with_disk: false,
                with_data: false,
                legacy_format: false,
                no_secrets: false,
                passphrase_file: Some(pw_file.clone()),
            },
        )
        .unwrap();

        let manifest = ctx.bundles().inspect(&out_file, "cli-test-passphrase").unwrap();
        assert_eq!(manifest.profile_name, "Bundle CLI");

        import(
            &ctx,
            &ImportArgs {
                path: out_file,
                name: Some("Imported CLI".into()),
                allow_large_disk: false,
                passphrase_file: Some(pw_file),
            },
        )
        .unwrap();

        let all = ctx.profile_service().list().unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|x| x.name == "Imported CLI"));
    }

    #[test]
    fn sanitize_terminal_strips_escape_control_and_bidi_chars_and_oversized_passphrase_rejected() {
        let dirty = "Evil\x1b[31m\n\u{202e}Name";
        let clean = sanitize_terminal(dirty);
        assert!(!clean.chars().any(char::is_control), "{clean:?}");
        assert!(!clean.contains('\u{202e}'), "{clean:?}");

        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.txt");
        let len = usize::try_from(MAX_PASSPHRASE_FILE_BYTES).unwrap() + 10;
        std::fs::write(&big, "a".repeat(len)).unwrap();
        assert!(read_passphrase(Some(&big), false).is_err());
    }
}
