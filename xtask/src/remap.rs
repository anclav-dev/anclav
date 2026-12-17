//! Builds for people name no folder of the machine that made them (ENGINEERING.md,
//! «Privacy»). rustc writes the source path of every panic location and `tracing`
//! callsite into a binary; C compilers write `__FILE__` and debug info. Every folder
//! a build reads sources from is mapped to a fixed name: the home folder, Cargo's
//! and rustup's homes, the workspace and the target folder, then any the caller
//! adds (libkrun's checkout). Most specific last: rustc, clang and GCC apply the
//! last map that matches.
//!
//! `cargo xtask release-env [<dir>=<name>]…` prints the variables as `export`
//! lines for the release scripts' own builds (the desktop app, libkrun).

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::build::target_dir_from;

/// The workspace's name in a build: generic, because the guest agent is built
/// this way too and `xtask scan --our-files` refuses the project's name in it;
/// the folder the servers' remote parts are built in as well.
const WORKSPACE: &str = "/build/src";

/// One folder and the name it is written as.
pub type Map = (String, String);

/// The variables a release build gets: each existing value with the maps added.
const VARS: [(&str, &str); 3] = [
    ("RUSTFLAGS", "--remap-path-prefix"),
    ("CFLAGS", "-ffile-prefix-map"),
    ("CXXFLAGS", "-ffile-prefix-map"),
];

/// A folder as a map's source: absolute, and nothing a flag list or a shell
/// line would split or quote (RUSTFLAGS is split on spaces).
fn checked(dir: &str) -> Result<String> {
    let plain = |c: char| !c.is_whitespace() && !matches!(c, '\'' | '"' | '=' | '\\');
    if !dir.starts_with('/') || !dir.chars().all(plain) {
        bail!("cannot map {dir:?} out of a release build: not an absolute plain path");
    }
    Ok(dir.trim_end_matches('/').to_owned())
}

/// The maps for a build run in `root`, with `env` as its environment; `extra`
/// (`<dir>=<name>`) last.
pub fn maps(root: &Path, env: &dyn Fn(&str) -> Option<String>, extra: &[String]) -> Result<Vec<Map>> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty());
    let Some(home) = var("HOME") else {
        bail!("HOME is not set");
    };
    let cargo_home = var("CARGO_HOME").unwrap_or_else(|| format!("{home}/.cargo"));
    let rustup_home = var("RUSTUP_HOME").unwrap_or_else(|| format!("{home}/.rustup"));
    let target = target_dir_from(root, var("CARGO_TARGET_DIR").map(PathBuf::from).as_deref());
    let mut dirs = vec![
        (home, "/home/build".to_owned()),
        (cargo_home, "/cargo".to_owned()),
        (rustup_home, "/rustup".to_owned()),
        (root.display().to_string(), WORKSPACE.to_owned()),
        (target.display().to_string(), "/target".to_owned()),
    ];
    for e in extra {
        let Some((dir, name)) = e.rsplit_once('=') else {
            bail!("release-env: {e:?} is not <dir>=<name>");
        };
        dirs.push((dir.to_owned(), checked(name)?));
    }
    let mut out = Vec::new();
    for (dir, name) in dirs {
        let dir = checked(&dir)?;
        // A link in the path (macOS's /var, /tmp) is written resolved too.
        let real = std::fs::canonicalize(&dir).ok().map(|p| p.display().to_string());
        out.push((dir.clone(), name.clone()));
        if let Some(real) = real.filter(|r| *r != dir) {
            out.push((checked(&real)?, name));
        }
    }
    Ok(out)
}

/// The release variables: each variable's current value (from `env`) with the
/// flags for `maps` it does not already carry added.
pub fn vars(maps: &[Map], env: &dyn Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    VARS.iter()
        .map(|&(var, flag)| {
            let mut words: Vec<String> = env(var)
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            for (dir, name) in maps {
                let word = format!("{flag}={dir}={name}");
                if !words.contains(&word) {
                    words.push(word);
                }
            }
            (var, words.join(" "))
        })
        .collect()
}

/// [`vars`] for this process's environment.
pub fn release_vars(root: &Path, extra: &[String]) -> Result<Vec<(&'static str, String)>> {
    let env = |k: &str| std::env::var(k).ok();
    Ok(vars(&maps(root, &env, extra)?, &env))
}

/// `cargo xtask release-env`: the variables as shell `export` lines (values hold
/// no quote, [`checked`]).
pub fn print_env(root: &Path, extra: &[String]) -> Result<()> {
    let mut out = std::io::stdout().lock();
    for (var, value) in release_vars(root, extra)? {
        if value.contains('\'') {
            bail!("{var} holds a quote: refusing to print it as a shell line");
        }
        writeln!(out, "export {var}='{value}'")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn maps_every_source_folder_most_specific_last() {
        let env = env_of(&[
            ("HOME", "/Users/alice"),
            ("CARGO_HOME", "/Users/alice/b/cargo"),
            ("CARGO_TARGET_DIR", "/Users/alice/b/target-1"),
        ]);
        let got = maps(
            Path::new("/nonexistent-x/work-1"),
            &env,
            &["/nonexistent-x/k=/libkrun".to_owned()],
        )
        .expect("maps");
        let want = [
            ("/Users/alice", "/home/build"),
            ("/Users/alice/b/cargo", "/cargo"),
            ("/Users/alice/.rustup", "/rustup"),
            ("/nonexistent-x/work-1", "/build/src"),
            ("/Users/alice/b/target-1", "/target"),
            ("/nonexistent-x/k", "/libkrun"),
        ];
        let got: Vec<(&str, &str)> = got.iter().map(|(d, n)| (d.as_str(), n.as_str())).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn default_target_is_inside_the_workspace_and_mapped_after_it() {
        let env = env_of(&[("HOME", "/Users/alice")]);
        let got = maps(Path::new("/nonexistent-x/ws"), &env, &[]).expect("maps");
        assert_eq!(got[3], ("/nonexistent-x/ws".to_owned(), "/build/src".to_owned()));
        assert_eq!(
            got[4],
            ("/nonexistent-x/ws/target".to_owned(), "/target".to_owned())
        );
    }

    #[test]
    fn refuses_folders_a_flag_list_would_split() {
        let env = env_of(&[("HOME", "/Users/al ice")]);
        assert!(maps(Path::new("/w"), &env, &[]).is_err());
        let env = env_of(&[("HOME", "relative")]);
        assert!(maps(Path::new("/w"), &env, &[]).is_err());
        let env = env_of(&[("HOME", "/h")]);
        assert!(maps(Path::new("/w"), &env, &["no-name".to_owned()]).is_err());
        assert!(maps(Path::new("/w"), &env, &[]).is_ok());
        assert!(maps(Path::new("/w"), &env_of(&[]), &[]).is_err());
    }

    #[test]
    fn vars_keep_what_is_set_and_add_each_map_once() {
        let maps = vec![("/h".to_owned(), "/home/build".to_owned())];
        let env = env_of(&[
            (
                "RUSTFLAGS",
                "-C link-arg=-Wl,-soname,libkrun.so.1 --remap-path-prefix=/h=/home/build",
            ),
            ("CFLAGS", "-O2"),
        ]);
        let got = vars(&maps, &env);
        assert_eq!(
            got,
            vec![
                (
                    "RUSTFLAGS",
                    "-C link-arg=-Wl,-soname,libkrun.so.1 --remap-path-prefix=/h=/home/build".to_owned()
                ),
                ("CFLAGS", "-O2 -ffile-prefix-map=/h=/home/build".to_owned()),
                ("CXXFLAGS", "-ffile-prefix-map=/h=/home/build".to_owned()),
            ]
        );
    }
}
