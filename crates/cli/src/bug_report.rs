//! `anclav bug-report`: emits a strictly sanitized diagnostic bundle for
//! filing bug reports (stdout by default, or `--output <path>`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anclav_app::MachineRuntime;
use anclav_store_fs::diagnostics::{BugReportInput, DoctorInput, build_bug_report};
use anyhow::{Context, Result, bail};
use clap::Args;

use crate::ctx::Ctx;
use crate::doctor;

const REPORT_FILE_MODE: u32 = 0o600;

#[derive(Debug, Clone, Args)]
pub struct BugReportArgs {
    /// Write the sanitized diagnostic bundle to a file instead of stdout.
    #[arg(long, short = 'o')]
    pub output: Option<PathBuf>,
}

pub fn run(ctx: &Ctx, args: &BugReportArgs) -> Result<()> {
    let report = generate(ctx);
    if let Some(path) = &args.output {
        write_report_file(path, &report)?;
        println!("wrote sanitized diagnostic report to {}", path.display());
    } else {
        print!("{report}");
    }
    Ok(())
}

/// Writes `report` to `path` without following symlinks (`O_NOFOLLOW`),
/// verifying it is a regular file and tightening permissions to `0o600`.
fn write_report_file(path: &Path, report: &str) -> Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(REPORT_FILE_MODE)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|err| {
            if err.raw_os_error() == Some(libc::ELOOP) {
                anyhow::anyhow!("refusing to write bug report through symlink {}", path.display())
            } else {
                anyhow::Error::new(err).context(format!("open {}", path.display()))
            }
        })?;
    if !file
        .metadata()
        .with_context(|| format!("stat {}", path.display()))?
        .file_type()
        .is_file()
    {
        bail!("{} is not a regular file", path.display());
    }
    file.set_permissions(fs::Permissions::from_mode(REPORT_FILE_MODE))
        .with_context(|| format!("chmod {}", path.display()))?;
    file.write_all(report.as_bytes())
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub(crate) fn generate(ctx: &Ctx) -> String {
    let secret_probe = doctor::probe_secret_store(ctx, None, false);
    let build_profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    build_bug_report(&BugReportInput {
        app_version: env!("CARGO_PKG_VERSION"),
        build_profile,
        doctor: DoctorInput {
            layout: &ctx.layout,
            vmm_path: ctx.vmm_path(),
            user_home: None,
            expected_guest_protocol: Some(ctx.runtime.guest_protocol()),
            ssh_include_installed: doctor::ssh_include_installed(ctx),
            secret_store: secret_probe,
            offline: true,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_produces_sanitized_bundle_for_test_ctx() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Ctx::for_tests(dir.path());
        fs::write(
            ctx.layout.app_log(),
            "123 start: Bearer sk-ant-supersecret123456 /Users/jdoe/key ip=198.51.100.42\n",
        )
        .unwrap();
        let out = generate(&ctx);
        assert!(out.contains("=== anclav diagnostic report ==="), "{out}");
        assert!(out.contains("=== doctor checks ==="), "{out}");
        assert!(!out.contains("sk-ant-supersecret123456"), "{out}");
        assert!(!out.contains("jdoe"), "{out}");
        assert!(!out.contains("198.51.100.42"), "{out}");
    }

    #[test]
    fn write_report_file_refuses_symlinks_and_tightens_existing_file_mode() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("report.txt");
        fs::write(&target, "old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();

        write_report_file(&target, "clean report\n").unwrap();
        let mode = fs::symlink_metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, REPORT_FILE_MODE);
        assert_eq!(fs::read_to_string(&target).unwrap(), "clean report\n");

        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let err = write_report_file(&link, "nope").unwrap_err().to_string();
        assert!(err.contains("symlink"), "{err}");
    }
}
