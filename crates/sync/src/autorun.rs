//! Files that tools on the Mac run, or load as commands, without the person asking
//! each time. The guest's changes to them wait until the person accepts them
//! (`anclav project accept`), as for the files git fetches or filters with; editor
//! folders whose settings start programs on opening flow from the Mac only.
//!
//! The rule for adding one: a tool the person uses on the project runs something the
//! file names, on an event the person does not see as running it (a commit, opening
//! the folder, an agent's tool call). What the person runs on purpose is not here
//! (package.json scripts, a Makefile, tests): ADR 0006 says why. Left out on purpose:
//! - `.envrc` (direnv) and `.nvim.lua` / `.exrc` (Neovim): each change must be
//!   allowed again, by content hash.
//! - `simple-git-hooks` in package.json: it writes `.git/hooks` (the Mac's only) when
//!   the person runs its install.
//! - `.idea`: never synced at all (`ignore::DEFAULT_IGNORED`); listed below too.
//!
//! Patterns are folded names (`names::fold`) matched at any depth: `*` within a name,
//! `**` any number of folders, a trailing `/**` everything under a folder (not the
//! folder itself, so a folder can be made and its files accepted one by one).

use std::sync::LazyLock;

use crate::gitpolicy::GitKind;

/// What a pattern's files are held as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    HostOnly,
    Review,
    /// Not synced either way: the file runs code and may hold a login too.
    Never,
}

const RULES: &[(&str, Hold)] = &[
    // Git: `.gitmodules` makes clones and updates fetch from its URLs; `.lfsconfig`
    // points git-lfs at a server; `.gitattributes` names filters and diff drivers.
    (".gitmodules", Hold::Review),
    (".lfsconfig", Hold::Review),
    (".gitattributes", Hold::Review),
    // Hook managers: husky 9 points core.hooksPath at `.husky/_`, whose `h` runs
    // `.husky/<hook>` (typicode.github.io/husky).
    (".husky/**", Hold::Review),
    // pre-commit: the installed hook reads this on every commit and runs what it
    // names (pre-commit.com).
    (".pre-commit-config.yaml", Hold::Review),
    // lefthook: lefthook.yml, .lefthook.yml, -local, .yaml/.json/.toml, its scripts
    // folders (lefthook.dev/configuration).
    ("lefthook*", Hold::Review),
    (".lefthook*", Hold::Review),
    (".lefthook*/**", Hold::Review),
    // overcommit: its config and its plugin folder (github.com/sds/overcommit).
    (".overcommit.yml", Hold::Review),
    (".git-hooks/**", Hold::Review),
    // Claude Code: settings name hooks, a status line and key helpers to run, and
    // which project MCP servers start; `.mcp.json` names the servers' commands
    // (code.claude.com/docs/en/settings, /hooks, /mcp).
    (".claude/settings*.json", Hold::Review),
    (".claude/hooks/**", Hold::Review),
    (".mcp.json", Hold::Review),
    // Cursor: MCP servers, hooks on agent events, background-agent install commands
    // (cursor.com/docs).
    (".cursor/**", Hold::Review),
    // Gemini CLI: settings.json starts MCP servers and tool-discovery commands;
    // extensions and commands run shell (github.com/google-gemini/gemini-cli).
    (".gemini/**", Hold::Review),
    // Codex CLI: config.toml starts MCP servers and a notify command.
    (".codex/**", Hold::Review),
    // VS Code: tasks that run on opening a folder, interpreter and terminal paths
    // (code.visualstudio.com/docs/editor/tasks); a workspace file carries the same.
    (".vscode/**", Hold::HostOnly),
    ("*.code-workspace", Hold::Review),
    // Dev Containers: `initializeCommand` runs on the Mac before the container
    // (containers.dev/implementors/json_reference).
    (".devcontainer/**", Hold::Review),
    (".devcontainer.json", Hold::Review),
    // JetBrains IDEs: project settings and shared run configurations with their
    // before-launch steps.
    (".idea/**", Hold::HostOnly),
    (".run/*.run.xml", Hold::Review),
    // Zed and Helix start the language servers their project settings name.
    (".zed/**", Hold::Review),
    (".helix/**", Hold::Review),
    // mise: a trusted config's env and hooks run on entering the folder, and trust
    // is by path (mise.jdx.dev/configuration).
    ("mise*.toml", Hold::Review),
    (".mise*.toml", Hold::Review),
    (".mise/**", Hold::Review),
    (".config/mise/**", Hold::Review),
    // OpenCode: project config and plugins run commands and MCP servers.
    (".opencode/**", Hold::Review),
    ("opencode.json", Hold::Review),
    ("opencode.jsonc", Hold::Review),
    // GitHub Copilot and GitHub hooks: agent instructions and hooks run commands.
    (".copilot/**", Hold::Review),
    (".github/hooks/**", Hold::Review),
    // Claude Code plugins: plugin manifests and scripts run hooks and MCP servers.
    (".claude-plugin/**", Hold::Review),
    (".claude/plugins/**", Hold::Review),
    // Windsurf: hooks and MCP server definitions run commands on agent events.
    (".windsurf/**", Hold::Review),
    // Cargo: project config can set `build.rustc-wrapper`, `target.*.runner` and linker.
    (".cargo/config.toml", Hold::Review),
    (".cargo/config", Hold::Review),
    // rustup: a toolchain file's `path` makes every cargo and rustc started in the
    // folder (rust-analyzer's on opening it too) run that toolchain's binaries
    // (rust-lang.github.io/rustup/overrides.html).
    ("rust-toolchain", Hold::Review),
    ("rust-toolchain.toml", Hold::Review),
    // Mercurial runs the hooks and extensions a repository's `.hg/hgrc` names on any
    // `hg` command; jj its repository config's aliases and fix tools. Both can hold
    // a login (paths with a password, `[auth]`), so neither crosses.
    (".hg/hgrc", Hold::Never),
    (".jj/repo/config.toml", Hold::Never),
    // Yarn: `yarnPath` in `.yarnrc.yml` is the JavaScript every `yarn` runs, and its
    // plugins load with it (yarnpkg.com/configuration/yarnrc).
    (".yarnrc.yml", Hold::Review),
    (".yarn/releases/**", Hold::Review),
    (".yarn/plugins/**", Hold::Review),
    // npm: a project `.npmrc` sets `script-shell` and `node-options` for every script
    // (docs.npmjs.com/cli/configuring-npm/npmrc).
    (".npmrc", Hold::Review),
    // Fleet runs its run configurations' commands; Sublime Text a project's build
    // systems.
    (".fleet/**", Hold::Review),
    ("*.sublime-project", Hold::Review),
];

/// The patterns split into names, once.
static SPLIT: LazyLock<Vec<(Vec<&str>, Hold)>> = LazyLock::new(|| {
    RULES
        .iter()
        .map(|(p, hold)| (p.split('/').collect(), *hold))
        .collect()
});

/// How a path (its folded names) is held because a tool on the Mac runs it, if it is.
pub fn kind(folded: &[String], is_dir: bool) -> Option<GitKind> {
    SPLIT.iter().find_map(|(pattern, hold)| {
        let at_any_depth = (0..folded.len()).any(|i| matches(pattern, &folded[i..]));
        // A folder is not its files: it is made, its files wait.
        let applies = at_any_depth && !(is_dir && *hold == Hold::Review);
        applies.then_some(match hold {
            Hold::HostOnly => GitKind::HostOnly,
            Hold::Review => GitKind::Review,
            Hold::Never => GitKind::Never,
        })
    })
}

/// Whether a symlink at `folded` equals or is a directory ancestor of any
/// protected (`HostOnly` or `Review`) pattern.
pub fn is_protected_symlink(folded: &[String]) -> bool {
    SPLIT
        .iter()
        .any(|(pattern, _)| (0..folded.len()).any(|i| matches_or_prefix(pattern, &folded[i..])))
}

/// Whether `pattern` matches `names` or has `names` as a directory prefix
/// (meaning a symlink at `names` could redirect paths matching `pattern`).
fn matches_or_prefix(pattern: &[&str], names: &[String]) -> bool {
    match (pattern.split_first(), names.split_first()) {
        (_, None) | (Some((&"**", _)), Some(_)) => true,
        (Some((p, rest)), Some((n, names))) => name_matches(p, n) && matches_or_prefix(rest, names),
        (None, Some(_)) => false,
    }
}

/// Whether `pattern` matches all of `names`.
fn matches(pattern: &[&str], names: &[String]) -> bool {
    match (pattern.split_first(), names.split_first()) {
        (None, None) | (Some((&"**", [])), Some(_)) => true,
        // A trailing `**`: something under the folder, not the folder itself.
        (Some((&"**", [])), None) => false,
        (Some((&"**", rest)), _) => (0..=names.len()).any(|i| matches(rest, &names[i..])),
        (Some((p, rest)), Some((n, names))) => name_matches(p, n) && matches(rest, names),
        _ => false,
    }
}

/// A name against a pattern with at most one `*`.
fn name_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((before, after)) => {
            name.len() >= before.len() + after.len() && name.starts_with(before) && name.ends_with(after)
        }
        None => pattern == name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::fold;

    fn kind_of(path: &str) -> Option<GitKind> {
        let folded: Vec<String> = path.split('/').map(fold).collect();
        kind(&folded, false)
    }

    #[test]
    fn what_tools_run_unasked_waits_for_the_person() {
        for p in [
            ".husky/pre-commit",
            ".pre-commit-config.yaml",
            "lefthook.yml",
            ".lefthook-local.yaml",
            ".lefthook/pre-commit/lint.sh",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".claude/hooks/x.sh",
            "app/.mcp.json",
            ".cursor/mcp.json",
            ".gemini/settings.json",
            ".codex/config.toml",
            ".devcontainer/devcontainer.json",
            ".run/App.run.xml",
            "x.code-workspace",
            "mise.toml",
            ".config/mise/config.toml",
            ".gitattributes",
            ".opencode/config.json",
            "opencode.json",
            "sub/opencode.jsonc",
            ".copilot/mcp.json",
            ".github/hooks/pre-tool.sh",
            ".claude-plugin/plugin.json",
            ".claude/plugins/my-plugin/hooks.json",
            ".windsurf/hooks.json",
            ".cargo/config.toml",
            ".cargo/config",
            // As the Mac reads them.
            ".Claude/Settings.JSON",
            ".hu\u{17f}ky/pre-push",
            ".CARGO/Config.TOML",
            ".GitHub/Hooks/run.sh",
            "rust-toolchain",
            "sub/Rust-Toolchain.TOML",
            ".yarnrc.yml",
            ".yarn/releases/yarn-4.5.0.cjs",
            ".yarn/plugins/@yarnpkg/plugin-x.cjs",
            ".npmrc",
            ".fleet/run.json",
            "app.sublime-project",
        ] {
            assert_eq!(kind_of(p), Some(GitKind::Review), "{p}");
        }
        for p in [".hg/hgrc", "sub/.HG/hgrc", ".jj/repo/config.toml"] {
            assert_eq!(kind_of(p), Some(GitKind::Never), "{p}");
        }
        assert_eq!(kind_of(".vſcode/tasks.json"), Some(GitKind::HostOnly));
        assert_eq!(kind_of("sub/.idea/workspace.xml"), Some(GitKind::HostOnly));
        for p in [
            "src/main.rs",
            ".claude/commands/x.md",
            "package.json",
            ".run/notes.txt",
            ".husky",
            ".cargo/other.toml",
            ".github/workflows/ci.yml",
            ".yarn/cache/x.zip",
            ".hg/store/data/x.i",
        ] {
            assert_eq!(kind_of(p), None, "{p}");
        }
        let husky = vec![".husky".to_owned()];
        assert_eq!(kind(&husky, true), None, "the folder itself is made");
        let vscode = vec![".vscode".to_owned(), "x".to_owned()];
        assert_eq!(kind(&vscode, true), Some(GitKind::HostOnly));
    }

    #[test]
    fn symlinks_at_protected_ancestors_or_targets_are_blocked() {
        let protected = |path: &str| {
            let folded: Vec<String> = path.split('/').map(fold).collect();
            is_protected_symlink(&folded)
        };
        for p in [
            ".claude",
            "sub/.claude",
            ".CLAUDE",
            ".claude/hooks",
            ".claude/plugins",
            ".claude/settings.json",
            ".vscode",
            ".husky",
            ".cursor",
            ".gemini",
            ".codex",
            ".devcontainer",
            ".idea",
            ".zed",
            ".helix",
            ".mise",
            ".config",
            ".config/mise",
            ".run",
            ".opencode",
            "opencode.json",
            "opencode.jsonc",
            ".copilot",
            ".github",
            ".github/hooks",
            ".claude-plugin",
            ".windsurf",
            ".cargo",
            ".cargo/config.toml",
            ".mcp.json",
        ] {
            assert!(protected(p), "{p} must block symlink");
        }
        for ok in [
            "src",
            "src/link",
            "docs/readme.md",
            ".claude/commands",
            ".github/workflows",
            ".config/other",
        ] {
            assert!(!protected(ok), "{ok} should allow symlink");
        }
    }
}
