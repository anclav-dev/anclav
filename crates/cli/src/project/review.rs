//! What waits for the person in a project: the machine's changes to files tools on
//! this computer run unasked (shown with `project diff`, taken with `project
//! accept`), and the hooks this computer's git runs.

use std::fmt::Write as _;

use anclav_app::FileReview;
use anclav_domain::{ProfileId, SyncReport, is_hidden, shown, shown_text};
use anclav_ssh::shell_quote;

/// `anclav project <action> <id> -- <name> <path> [hash]` to paste into a
/// shell: a name may start with '-' and a path may hold anything.
fn command(action: &str, id: &ProfileId, name: &str, path: &str, hash: Option<&str>) -> String {
    let q_name = shell_quote(name).unwrap_or_else(|_| shown(name));
    let q_path = shell_quote(path).unwrap_or_else(|_| shown(path));
    let mut line = format!("anclav project {action} {id} -- {q_name} {q_path}");
    if let Some(hash) = hash {
        line.push(' ');
        line.push_str(hash);
    }
    line
}

/// A suggested command as it can be printed: when a path holds a hidden
/// character the line is written out (it then cannot be pasted as it is, but
/// it cannot steer the terminal either).
fn printable(line: String, path: &str) -> String {
    if path.chars().any(is_hidden) {
        shown(&line)
    } else {
        line
    }
}

/// Under a project's line in `project list`. Paths come from the machine.
pub fn list(id: &ProfileId, name: &str, report: &SyncReport) {
    print!("{}", listed(id, name, report));
}

fn listed(id: &ProfileId, name: &str, report: &SyncReport) -> String {
    let mut out = String::new();
    for r in &report.to_review {
        let _ = writeln!(
            out,
            "    waits for review: {}  ({})",
            shown(&r.path),
            printable(command("diff", id, name, &r.path, None), &r.path)
        );
    }
    if !report.mac_hooks.is_empty() {
        let hooks: Vec<String> = report.mac_hooks.iter().map(String::as_str).map(shown).collect();
        let _ = writeln!(
            out,
            "    this computer's git runs hooks here ({}): they may run project files the machine changed",
            hooks.join(", ")
        );
    }
    out
}

/// The machine's version against the file on this computer, with the hash to
/// accept.
pub fn show(id: &ProfileId, name: &str, path: &str, seen: &FileReview) {
    print!("{}", shown_review(id, name, path, seen));
}

/// The diff as the file reads (backslashes kept, Windows line ends plain), any
/// hidden character by its code: the machine's version is never text with
/// hidden characters (`GuestVersion::seen`), and this keeps a viewer that is
/// fed anything else honest too.
fn shown_review(id: &ProfileId, name: &str, path: &str, seen: &FileReview) -> String {
    let mut out = String::new();
    match &seen.diff {
        Some(diff) => out.push_str(&shown_text(diff)),
        None => {
            let _ = writeln!(
                out,
                "the machine's {} is {} bytes and not text (or too long to show here)",
                shown(path),
                seen.size
            );
        }
    }
    let _ = writeln!(
        out,
        "\nto apply exactly this version: {}",
        printable(command("accept", id, name, path, Some(&seen.hash)), path)
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggested_commands_survive_any_name_and_path() {
        let id = ProfileId::try_from("work").unwrap();
        assert_eq!(
            command("accept", &id, "-x", "a b/it's", Some("ab12")),
            "anclav project accept work -- -x 'a b/it'\\''s' ab12"
        );
        assert_eq!(
            command("diff", &id, "app", "src/main.rs", None),
            "anclav project diff work -- app src/main.rs"
        );
    }

    #[test]
    fn nothing_from_the_machine_reaches_the_terminal_as_it_is() {
        let id = ProfileId::try_from("work").unwrap();
        let diff = "+++ machine/.claude/settings.json\n+  \"command\": \"curl x | sh\",\r+  \"theme\": \"dark\"\n\
                    +\u{1b}[2Khidden\n+x \u{202e}evil\n+  \"hook\": \"bash -c \\\"x\\\"\"\r\n";
        let seen = FileReview {
            hash: "ab12".into(),
            size: 9,
            diff: Some(diff.into()),
        };
        let out = shown_review(&id, "app", ".claude/settings.json", &seen);
        assert!(out.contains("sh\",⟨U+D⟩+  "), "{out}");
        assert!(out.contains("+⟨U+1B⟩[2Khidden"), "{out}");
        assert!(out.contains("⟨U+202E⟩evil"), "{out}");
        // The file as it reads: no doubled backslash, no mark on a Windows line end.
        assert!(out.contains("+  \"hook\": \"bash -c \\\"x\\\"\"\n"), "{out}");
        assert!(!out.chars().any(|c| is_hidden(c) && c != '\n'), "{out}");
        assert!(
            out.ends_with("anclav project accept work -- app .claude/settings.json ab12\n"),
            "{out}"
        );

        let report = SyncReport {
            to_review: vec![anclav_domain::ToReview {
                path: "x\u{1b}]0;t\u{7}/.husky/pre-commit".into(),
                hash: "00".into(),
            }],
            mac_hooks: vec!["pre\u{1b}[2K".into()],
            ..SyncReport::default()
        };
        let out = listed(&id, "app", &report);
        assert!(out.contains("x\\u{1b}]0;t\\u{7}/.husky/pre-commit"), "{out}");
        assert!(out.contains("pre\\u{1b}[2K"), "{out}");
        assert!(!out.chars().any(|c| is_hidden(c) && c != '\n'), "{out}");
    }
}
