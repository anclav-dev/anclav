//! What waits for the person in a project: the machine's changes to files tools on
//! this computer run unasked (shown with `project diff`, taken with `project
//! accept`), and the hooks this computer's git runs.

use anclav_app::FileReview;
use anclav_domain::{ProfileId, SyncReport};
use anclav_ssh::shell_quote;

/// `anclav project <action> <id> -- <name> <path> [hash]` to paste into a
/// shell: a name may start with '-' and a path may hold anything.
fn command(action: &str, id: &ProfileId, name: &str, path: &str, hash: Option<&str>) -> String {
    let mut line = format!(
        "anclav project {action} {id} -- {} {}",
        shell_quote(name),
        shell_quote(path)
    );
    if let Some(hash) = hash {
        line.push(' ');
        line.push_str(hash);
    }
    line
}

/// Under a project's line in `project list`.
pub fn list(id: &ProfileId, name: &str, report: &SyncReport) {
    for r in &report.to_review {
        println!(
            "    waits for review: {}  ({})",
            r.path,
            command("diff", id, name, &r.path, None)
        );
    }
    if !report.mac_hooks.is_empty() {
        println!(
            "    this computer's git runs hooks here ({}): they may run project files the machine changed",
            report.mac_hooks.join(", ")
        );
    }
}

/// The machine's version against the file on this computer, with the hash to
/// accept.
pub fn show(id: &ProfileId, name: &str, path: &str, seen: &FileReview) {
    match &seen.diff {
        Some(diff) => print!("{diff}"),
        None => println!(
            "the machine's {path} is {} bytes and not text (or too long to show here)",
            seen.size
        ),
    }
    println!(
        "\nto apply exactly this version: {}",
        command("accept", id, name, path, Some(&seen.hash))
    );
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
}
