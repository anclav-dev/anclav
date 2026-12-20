//! Pure-Rust user `PATH` string manipulation and installer-hook argument parsing
//! for `anclav.exe` (zero `unsafe`, tested on all platforms).

use std::ffi::OsString;

/// Installer/uninstaller hook recognized directly by `anclav.exe` before WSL2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstallHook {
    RegisterPath,
    UnregisterPath { remove_autostart: bool },
}

/// Parses exact installer hook flags (`--register-path`, `--unregister-path`,
/// `--unregister-path --keep-autostart`) without intercepting normal subcommands.
pub(crate) fn parse_install_hook(args: &[OsString]) -> Option<InstallHook> {
    let first = args.first().and_then(|a| a.to_str())?;
    match first {
        "--register-path" if args.len() == 1 => Some(InstallHook::RegisterPath),
        "--unregister-path" if args.len() == 1 => {
            Some(InstallHook::UnregisterPath { remove_autostart: true })
        }
        "--unregister-path"
            if args.len() == 2 && args[1].to_str() == Some("--keep-autostart") =>
        {
            Some(InstallHook::UnregisterPath { remove_autostart: false })
        }
        _ => None,
    }
}

fn clean_path_dir(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    let no_trail = stripped.trim_end_matches(['\\', '/']);
    if no_trail.is_empty() || no_trail.contains(';') || no_trail.contains('\0') {
        return None;
    }
    Some(no_trail)
}

fn normalize_cmp(entry: &str) -> &str {
    let unquoted = entry.trim().trim_matches('"').trim();
    let stripped = unquoted.strip_prefix(r"\\?\").unwrap_or(unquoted);
    stripped.trim_end_matches(['\\', '/'])
}

/// Pure-Rust helper computing an updated semicolon-delimited Windows user `PATH`
/// string. Returns `None` when `dir` is invalid or no change is needed.
pub(crate) fn update_path_string(current: &str, dir: &str, add: bool) -> Option<String> {
    let clean_dir = clean_path_dir(dir)?;
    let target = normalize_cmp(clean_dir);
    let mut parts: Vec<&str> = Vec::new();
    let mut seen = false;
    let mut changed = false;

    for raw in current.split(';') {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        if normalize_cmp(item).eq_ignore_ascii_case(target) {
            if add {
                if seen {
                    changed = true;
                    continue;
                }
                seen = true;
                parts.push(item);
            } else {
                changed = true;
            }
        } else {
            parts.push(item);
        }
    }

    if add && !seen {
        parts.push(clean_dir);
        changed = true;
    }
    changed.then(|| parts.join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_install_hook_matches_exact_flags_only() {
        let os = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(parse_install_hook(&os(&["--register-path"])), Some(InstallHook::RegisterPath));
        assert_eq!(
            parse_install_hook(&os(&["--unregister-path"])),
            Some(InstallHook::UnregisterPath { remove_autostart: true })
        );
        assert_eq!(
            parse_install_hook(&os(&["--unregister-path", "--keep-autostart"])),
            Some(InstallHook::UnregisterPath { remove_autostart: false })
        );
        assert_eq!(parse_install_hook(&os(&["--register-path", "extra"])), None);
        assert_eq!(parse_install_hook(&os(&["--unregister-path", "--unknown"])), None);
        assert_eq!(parse_install_hook(&os(&["start", "--register-path"])), None);
        assert_eq!(parse_install_hook(&[]), None);
    }

    #[test]
    fn update_path_string_adds_idempotently_and_deduplicates_case_insensitively() {
        let dir = r"C:\Users\dev\AppData\Local\Programs\anclav";
        assert_eq!(update_path_string("", dir, true).as_deref(), Some(dir));
        assert_eq!(
            update_path_string(r"\\?\C:\Users\dev\AppData\Local\Programs\anclav\", dir, true),
            None
        );
        assert_eq!(
            update_path_string(
                r"%USERPROFILE%\.cargo\bin;c:\users\dev\appdata\local\programs\ANCLAV\",
                dir,
                true
            ),
            None
        );
        assert_eq!(
            update_path_string(
                r"%USERPROFILE%\bin;C:\anclav;c:\ANCLAV\",
                r"\\?\C:\anclav\",
                true
            )
            .as_deref(),
            Some(r"%USERPROFILE%\bin;C:\anclav")
        );
    }

    #[test]
    fn update_path_string_removes_preserving_unexpanded_tokens_and_long_paths() {
        let long_prefix = (0..60)
            .map(|i| format!(r"C:\Tools\VeryLongDirectoryNameNumber{i:03}\bin"))
            .collect::<Vec<_>>()
            .join(";");
        assert!(long_prefix.len() > 2048);
        let with_anclav = format!(r"%USERPROFILE%\bin;{long_prefix};C:\anclav\");
        let removed = update_path_string(&with_anclav, r"c:\ANCLAV", false);
        assert_eq!(removed.as_deref(), Some(format!(r"%USERPROFILE%\bin;{long_prefix}").as_str()));

        assert_eq!(update_path_string(r"C:\anclav", r"C:\anclav\", false).as_deref(), Some(""));
        assert_eq!(update_path_string("", r"C:\anclav", false), None);
        assert_eq!(update_path_string(r"%USERPROFILE%\bin", r"C:\anclav", false), None);
        assert_eq!(update_path_string("", "", true), None);
        assert_eq!(update_path_string("", r"C:\bad;path", true), None);
        assert_eq!(update_path_string("", "C:\\bad\0path", true), None);
    }

    #[test]
    fn update_path_string_handles_quoted_entries() {
        let dir = r"C:\Users\dev\AppData\Local\Programs\anclav";
        assert_eq!(
            update_path_string(
                r#"%USERPROFILE%\bin;"C:\Users\dev\AppData\Local\Programs\anclav""#,
                dir,
                true
            ),
            None
        );
        assert_eq!(
            update_path_string(
                r#""\\?\c:\users\dev\appdata\local\programs\ANCLAV\""#,
                dir,
                true
            ),
            None
        );
        assert_eq!(
            update_path_string(
                r#"%USERPROFILE%\bin;"C:\Users\dev\AppData\Local\Programs\anclav";C:\Users\dev\AppData\Local\Programs\anclav\"#,
                dir,
                true
            )
            .as_deref(),
            Some(r#"%USERPROFILE%\bin;"C:\Users\dev\AppData\Local\Programs\anclav""#)
        );
        assert_eq!(
            update_path_string(
                r#""C:\Program Files\Git\cmd";"C:\Users\dev\AppData\Local\Programs\anclav\";%USERPROFILE%\bin"#,
                dir,
                false
            )
            .as_deref(),
            Some(r#""C:\Program Files\Git\cmd";%USERPROFILE%\bin"#)
        );
        assert_eq!(
            update_path_string(
                r#""C:\Users\dev\AppData\Local\Programs\anclav""#,
                dir,
                false
            )
            .as_deref(),
            Some("")
        );
    }
}
