//! Injection-safe offline macOS Seatbelt (SBPL) profile generator ([ADR 0030]).
//!
//! Every generated profile starts from `(version 1)`, `(deny default)`, and
//! `(deny network*)`, grants read-only access only to Apple's system and the
//! developer toolchain roots, lets a build start only the developer tools, its own
//! outputs and the system programs build scripts call ([`SYSTEM_EXEC_SUBPATHS`]),
//! grants read-write access strictly to the ephemeral build scratch directories,
//! and appends defense-in-depth denies for the user's home directory, credentials,
//! Keychains, personal folders, `ANCLAV_HOME`, what the person installed
//! (`/usr/local`, `/opt`), `/System/Volumes`, the files naming the system build,
//! and what names the Mac outside files (`seatbelt_sysctl`, `seatbelt_identity`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::HostBuildError;
use crate::seatbelt_paths::{
    BASE_METADATA_LITERALS, SENSITIVE_HOME_SUBPATHS, SYSTEM_DENIED_LITERALS, SYSTEM_DENIED_REGEXES,
    SYSTEM_DENIED_SUBPATHS, SYSTEM_EXEC_SUBPATHS, SYSTEM_FOLDERS, SYSTEM_LIBRARY_SUBPATHS,
    SYSTEM_READONLY_LITERALS, SYSTEM_READONLY_SUBPATHS, USER_INSTALLED_DENIED_SUBPATHS,
};

/// Inputs required to synthesize an offline Seatbelt profile for a single build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatbeltConfig {
    /// Ephemeral copy-on-write snapshot of the project being built (read-write).
    pub snapshot_dir: PathBuf,
    /// Ephemeral scratch `HOME` directory for the build (read-write).
    pub scratch_home: PathBuf,
    /// Ephemeral scratch `TMPDIR` directory for the build (read-write).
    pub scratch_tmp: PathBuf,
    /// Real host user home directory (denied by default and defense-in-depth).
    pub real_home: PathBuf,
    /// Optional Anclav host data directory (explicitly denied at highest precedence).
    pub anclav_home: Option<PathBuf>,
    /// Optional extra read-only toolchain/cache roots (e.g., `~/.rustup`, `~/.cargo/registry`).
    pub extra_readonly_roots: Vec<PathBuf>,
}

/// Generates a deterministic, injection-safe Seatbelt SBPL profile.
pub fn generate_profile(cfg: &SeatbeltConfig) -> Result<String, HostBuildError> {
    let real_home = validate_sbpl_path(&cfg.real_home, false)?;
    let snapshot_dir = validate_sbpl_path(&cfg.snapshot_dir, false)?;
    let scratch_home = validate_sbpl_path(&cfg.scratch_home, false)?;
    let scratch_tmp = validate_sbpl_path(&cfg.scratch_tmp, false)?;
    let anclav_home = cfg
        .anclav_home
        .as_ref()
        .map(|p| validate_sbpl_path(p, false))
        .transpose()?;

    let sensitive_denies = sensitive_denies(&real_home, anclav_home.as_deref());

    for candidate in [&snapshot_dir, &scratch_home, &scratch_tmp] {
        ensure_not_sensitive(candidate, &real_home, &sensitive_denies)?;
    }

    let mut extra_ro = Vec::with_capacity(cfg.extra_readonly_roots.len());
    for root in &cfg.extra_readonly_roots {
        let validated = validate_sbpl_path(root, false)?;
        ensure_not_sensitive(&validated, &real_home, &sensitive_denies)?;
        extra_ro.push(validated);
    }

    let metadata_literals = collect_metadata_ancestors(
        [&snapshot_dir, &scratch_home, &scratch_tmp]
            .into_iter()
            .chain(extra_ro.iter()),
        &sensitive_denies,
    );

    let mut sb = String::with_capacity(2048);
    writeln!(sb, "(version 1)").ok();
    writeln!(sb, "(deny default)").ok();
    writeln!(sb, "(deny network*)").ok();
    writeln!(sb, "(allow process-fork)").ok();
    // `(deny default)` does not hold other processes' information (libproc:
    // `lsof`, `proc_pidpath`): every process, its open files and connections.
    writeln!(sb, "(deny process-info*)").ok();
    writeln!(sb, "(allow process-info* (target same-sandbox))").ok();
    writeln!(sb, "(allow signal (target same-sandbox))").ok();
    crate::seatbelt_sysctl::write_allowed(&mut sb);
    writeln!(
        sb,
        "(allow file-ioctl (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/dtracehelper\"))"
    )
    .ok();

    emit_filesystem_rules(
        &mut sb,
        &real_home,
        &snapshot_dir,
        &scratch_home,
        &scratch_tmp,
        &extra_ro,
        &metadata_literals,
        &sensitive_denies,
    );

    Ok(sb)
}

#[allow(clippy::too_many_arguments, reason = "internal SBPL profile emitter")]
fn emit_filesystem_rules(
    sb: &mut String,
    real_home: &str,
    snapshot_dir: &str,
    scratch_home: &str,
    scratch_tmp: &str,
    extra_ro: &[String],
    metadata_literals: &BTreeSet<String>,
    sensitive_denies: &[String],
) {
    let base_exec = || {
        SYSTEM_EXEC_SUBPATHS
            .iter()
            .copied()
            .chain([snapshot_dir, scratch_tmp])
    };
    write_subpath_rule(sb, "allow process-exec", base_exec());
    write_subpath_rule(
        sb,
        "allow file-map-executable",
        base_exec().chain(SYSTEM_LIBRARY_SUBPATHS.iter().copied()),
    );

    write_subpath_rule(
        sb,
        "allow file-read*",
        SYSTEM_READONLY_SUBPATHS.iter().chain(SYSTEM_FOLDERS).copied(),
    );
    write_literal_rule(sb, "allow file-read*", SYSTEM_READONLY_LITERALS.iter().copied());

    // Deny the real host home and user-installed roots (`/opt`, `/usr/local`)
    // before carving out ancestor metadata literals and explicit read-only
    // tool roots (`extra_ro`). Truly sensitive subpaths remain denied last.
    writeln!(sb, "(deny file-read* file-write* (subpath \"{real_home}\"))").ok();
    write_subpath_rule(
        sb,
        "deny file-read* file-write* process-exec file-map-executable",
        USER_INSTALLED_DENIED_SUBPATHS.iter().copied(),
    );

    // Emit literal-only ancestor metadata AFTER the real_home and `/opt` denies
    // so enabled tool roots inside them can stat their parent directories,
    // while sensitive subpaths remain denied below.
    write_literal_rule(
        sb,
        "allow file-read-metadata",
        metadata_literals.iter().map(String::as_str),
    );

    if !extra_ro.is_empty() {
        write_subpath_rule(sb, "allow file-read*", extra_ro.iter().map(String::as_str));
        write_subpath_rule(sb, "allow process-exec", extra_ro.iter().map(String::as_str));
        write_subpath_rule(
            sb,
            "allow file-map-executable",
            extra_ro.iter().map(String::as_str),
        );
    }

    write_subpath_rule(
        sb,
        "allow file-read* file-write*",
        [snapshot_dir, scratch_home, scratch_tmp],
    );
    writeln!(
        sb,
        "(allow file-write* (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/dtracehelper\"))"
    )
    .ok();

    // Highest-precedence defense-in-depth denies at the end of the profile.
    write_subpath_rule(
        sb,
        "deny file-read* file-write* process-exec file-map-executable",
        sensitive_denies.iter().map(String::as_str),
    );
    write_literal_rule(
        sb,
        "deny file-read* file-write*",
        SYSTEM_DENIED_LITERALS.iter().copied(),
    );
    writeln!(sb, "(deny file-read* file-write*").ok();
    for regex in SYSTEM_DENIED_REGEXES {
        writeln!(sb, "  (regex #\"{regex}\")").ok();
    }
    writeln!(sb, ")").ok();
    crate::seatbelt_sysctl::write_denied(sb);
    crate::seatbelt_identity::write_denied(sb);
    writeln!(sb, "(deny network*)").ok();
}

/// The system's list of data-volume folders linked into the system volume.
const FIRMLINKS: &str = "/usr/share/firmlinks";

/// The firmlinked folders of `text` (`/usr/share/firmlinks`) under `/System` or
/// `/usr`: the readable parts of the system volume. Lines that are not a clean
/// path are left out.
pub(crate) fn firmlinked(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split('\t').next())
        .filter(|p| p.starts_with("/System/") || p.starts_with("/usr/"))
        .filter_map(|p| validate_sbpl_path(Path::new(p), false).ok())
        .collect()
}

/// Validates that `path` is a clean absolute UTF-8 path safe to embed in SBPL.
pub(crate) fn validate_sbpl_path(path: &Path, allow_root: bool) -> Result<String, HostBuildError> {
    if !path.is_absolute() {
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox path must be absolute",
        });
    }
    let Some(raw) = path.to_str() else {
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox path must be valid UTF-8",
        });
    };
    if raw.is_empty() {
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox path must not be empty",
        });
    }
    if raw.contains("//") {
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox path must not contain '//'",
        });
    }
    for byte in raw.bytes() {
        if byte == b'"' || byte == b'\\' || byte == 0 || byte < 0x20 || byte == 0x7f {
            return Err(HostBuildError::InvalidSandboxPath {
                path: path.to_path_buf(),
                reason: "sandbox path contains forbidden SBPL character",
            });
        }
    }
    // Check raw segments directly because `Path::components()` silently drops interior `.`.
    if raw.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox path must not contain '.' or '..'",
        });
    }
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        if allow_root {
            return Ok("/".to_owned());
        }
        return Err(HostBuildError::InvalidSandboxPath {
            path: path.to_path_buf(),
            reason: "sandbox root '/' is not allowed here",
        });
    }
    Ok(trimmed.to_owned())
}

/// Home-relative sensitive subpaths expanded under `real_home`.
pub(crate) fn home_sensitive_denies(real_home: &str) -> Vec<String> {
    SENSITIVE_HOME_SUBPATHS
        .iter()
        .map(|rel| format!("{real_home}/{rel}"))
        .collect()
}

/// Full list of sensitive paths denied at highest precedence for a macOS Seatbelt run.
pub(crate) fn sensitive_denies(real_home: &str, anclav_home: Option<&str>) -> Vec<String> {
    let mut denies = home_sensitive_denies(real_home);
    denies.extend(SYSTEM_DENIED_SUBPATHS.iter().map(|p| (*p).to_owned()));
    if let Some(anclav) = anclav_home {
        denies.push(anclav.to_owned());
    }
    // This Mac's own firmlinks too: a newer system may link another data-volume
    // folder into the readable `/usr` or `/System` (the fixed list is the floor).
    // User-installed software roots (`/opt`, `/usr/local`) stay in
    // `USER_INSTALLED_DENIED_SUBPATHS` so explicit tool roots under them can still
    // be carved out while their `var`/`etc` stay denied last.
    for path in firmlinked(&fs::read_to_string(FIRMLINKS).unwrap_or_default()) {
        if !USER_INSTALLED_DENIED_SUBPATHS.contains(&path.as_str()) && !denies.contains(&path) {
            denies.push(path);
        }
    }
    denies
}

pub(crate) fn ensure_not_sensitive(
    candidate: &str,
    real_home: &str,
    sensitive_denies: &[String],
) -> Result<(), HostBuildError> {
    // Reject `real_home` itself as well as any ancestor of `real_home` (such as `/Users`).
    if is_same_or_subpath_ci(real_home, candidate) {
        return Err(HostBuildError::InvalidSandboxPath {
            path: PathBuf::from(candidate),
            reason: "sandbox path must not equal or contain real host home",
        });
    }
    // Bidirectional APFS case-insensitive check: reject both paths inside a sensitive
    // directory AND ancestors that would expose a sensitive directory (e.g. `~/.cargo`
    // containing `.cargo/credentials`, or `~/Library` containing `Library/Keychains`).
    for denied in sensitive_denies {
        if overlaps_ci(candidate, denied) {
            return Err(HostBuildError::InvalidSandboxPath {
                path: PathBuf::from(candidate),
                reason: "sandbox path overlaps a prohibited host directory",
            });
        }
    }
    Ok(())
}

pub(crate) fn is_same_or_subpath_ci(candidate: &str, base: &str) -> bool {
    let cand_lc = candidate.to_ascii_lowercase();
    let base_lc = base.to_ascii_lowercase();
    cand_lc == base_lc
        || cand_lc
            .strip_prefix(&base_lc)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn overlaps_ci(a: &str, b: &str) -> bool {
    is_same_or_subpath_ci(a, b) || is_same_or_subpath_ci(b, a)
}

fn collect_metadata_ancestors<'a, I>(paths: I, sensitive_denies: &[String]) -> BTreeSet<String>
where
    I: IntoIterator<Item = &'a String>,
{
    let mut out: BTreeSet<String> = BASE_METADATA_LITERALS
        .iter()
        .filter(|s| !sensitive_denies.iter().any(|d| is_same_or_subpath_ci(s, d)))
        .map(|s| (*s).to_owned())
        .collect();

    for p in paths {
        let mut cur = Path::new(p).parent();
        while let Some(dir) = cur {
            if let Some(s) = dir.to_str() {
                let normalized = if s == "/" { "/" } else { s.trim_end_matches('/') };
                if !normalized.is_empty()
                    && !sensitive_denies
                        .iter()
                        .any(|d| is_same_or_subpath_ci(normalized, d))
                {
                    out.insert(normalized.to_owned());
                }
            }
            cur = dir.parent();
        }
    }
    out
}

fn write_subpath_rule<'a, I>(sb: &mut String, header: &str, paths: I)
where
    I: IntoIterator<Item = &'a str>,
{
    writeln!(sb, "({header}").ok();
    for p in paths {
        writeln!(sb, "  (subpath \"{p}\")").ok();
    }
    writeln!(sb, ")").ok();
}

fn write_literal_rule<'a, I>(sb: &mut String, header: &str, paths: I)
where
    I: IntoIterator<Item = &'a str>,
{
    writeln!(sb, "({header}").ok();
    for p in paths {
        writeln!(sb, "  (literal \"{p}\")").ok();
    }
    writeln!(sb, ")").ok();
}

#[cfg(test)]
#[path = "seatbelt_tests.rs"]
mod tests;
