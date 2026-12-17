//! General rules for the arguments of any program the machine runs here ([ADR 0030]).
//!
//! Arguments arrive from the machine. They are passed as an argument vector,
//! never through a shell, with the environment the runner sets (the machine's own
//! never comes along). The same rules hold for every program, with no knowledge
//! of any program's options:
//!
//! - bounded: at most [`MAX_ARGS`] arguments of at most [`MAX_ARG_BYTES`] bytes,
//!   no NUL or control characters;
//! - no path outside the project: no part of an argument may be an absolute or
//!   home path (`/x`, `~/x`), or climb with `..` above the project's root
//!   (counted from where the program really runs, links resolved). The parts
//!   looked at are the argument and every word of it (split at spaces, quotes,
//!   shell and code punctuation, `,` and `=`), a word's leading `@` (response
//!   files) and a joined short option (`-I/x`), so `--opt=/x`, `KEY=/x`,
//!   `-Wl,-L/x`, `@/x` and `sh -c 'ls /x'` are refused alike. `/dev/null` is the
//!   one absolute path allowed.
//!
//! These rules catch mistakes and keep an honest build inside its project. They do
//! not make a program safe: a program can be told to build a path at run time
//! (`$HOME`, a script file). In Restricted mode the sandbox is what holds; in Full
//! mode nothing does (ADR 0030).

use std::path::{Component, Path};

use crate::error::HostBuildError;

/// Maximum number of arguments accepted per build request.
pub(crate) const MAX_ARGS: usize = 128;
/// Maximum byte length of a single build argument.
pub(crate) const MAX_ARG_BYTES: usize = 4096;
/// The one absolute path any program may be given.
const DEV_NULL: &str = "/dev/null";
const OUTSIDE: &str = "absolute or home paths are not allowed: use a path inside the project";

/// Checks `args` for a program run in `cwd_rel`: where it really runs, relative to
/// the project root (links resolved), so the climb rule counts real levels.
pub fn validate_args(args: &[String], cwd_rel: Option<&Path>) -> Result<(), HostBuildError> {
    let depth = cwd_rel.map_or(0, |cwd| {
        cwd.components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
    });
    check_args(args, depth)
}

/// Every rule but climbing, which needs the folder the program runs in resolved:
/// checked before anything touches the file system.
pub(crate) fn validate_args_before_cwd(args: &[String]) -> Result<(), HostBuildError> {
    check_args(args, usize::MAX / 2)
}

fn check_args(args: &[String], depth: usize) -> Result<(), HostBuildError> {
    if args.len() > MAX_ARGS {
        return Err(reject(&format!("{} args", args.len()), "too many arguments"));
    }
    for arg in args {
        if arg.len() > MAX_ARG_BYTES {
            return Err(reject(arg, "argument exceeds byte limit"));
        }
        if arg.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(reject(arg, "argument contains NUL or control characters"));
        }
        for part in path_parts(arg) {
            check_part(arg, part, depth)?;
        }
    }
    Ok(())
}

/// Characters that end a path inside an argument: spaces, quotes and the
/// punctuation of shell and code strings (`sh -c '…'`, `-c 'open("…")'`), lists
/// (`-Wl,a,b`) and assignments (`KEY=value`). A path keeps its `:` (URLs stay one piece).
fn ends_a_path(c: char) -> bool {
    c.is_whitespace() || "'\"`;|&<>(){}[]$,=".contains(c)
}

/// The pieces of `arg` that may name a path: every word of it, a word's response
/// file (`@x`) and a joined short option's value (`-I/x`).
fn path_parts(arg: &str) -> Vec<&str> {
    let mut parts = vec![arg];
    for word in arg.split(ends_a_path).filter(|w| !w.is_empty()) {
        parts.push(word);
        if let Some(rest) = word.strip_prefix('@') {
            parts.push(rest);
        }
        if word.len() > 2 && word.starts_with('-') && !word.starts_with("--") && word.is_char_boundary(2) {
            parts.push(&word[2..]);
        }
    }
    parts
}

fn check_part(arg: &str, part: &str, depth: usize) -> Result<(), HostBuildError> {
    if part == DEV_NULL {
        return Ok(());
    }
    if part.starts_with(['/', '~', '\\']) {
        return Err(reject(arg, OUTSIDE));
    }
    let mut level = depth;
    for comp in Path::new(part).components() {
        match comp {
            Component::ParentDir => {
                level = level
                    .checked_sub(1)
                    .ok_or_else(|| reject(arg, "a path must not climb above the project"))?;
            }
            Component::Normal(_) => level += 1,
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    Ok(())
}

pub(crate) fn reject(arg: &str, reason: &'static str) -> HostBuildError {
    HostBuildError::InvalidArgument {
        arg: arg.to_owned(),
        reason,
    }
}

#[cfg(test)]
#[path = "args_tests.rs"]
mod tests;
