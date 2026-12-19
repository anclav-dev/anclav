//! The Linux cage's second layer ([ADR 0037]): inside bubblewrap, a small
//! helper restricts itself with Landlock (the files it may read and run, and
//! the few it may write) and then becomes the run's program, which keeps the
//! restriction for itself and all it starts.
//!
//! The helper is the VMM's own program started with [`CAGE_EXEC_FLAG`]
//! (`crates/vmm` calls [`landlock_exec_main`]), so no `unsafe` hook runs between
//! fork and exec. Landlock is best effort: a kernel without it (or with it
//! turned off) still gets bubblewrap's cage, and the run's outcome says so
//! (`BuildOutcome::landlock`); the runner learns it once, from a throwaway
//! thread that restricts itself the same way ([`landlock_available`]). When the
//! kernel has it, a helper that cannot restrict itself refuses to run anything.
//!
//! [ADR 0037]: ../../docs/adr/0037-computer-tools.md

use std::ffi::OsString;
use std::path::PathBuf;

/// The first argument that makes the VMM the cage's helper.
pub const CAGE_EXEC_FLAG: &str = "--cage-exec";
/// The helper's exit code when its arguments are wrong or it could not restrict itself.
#[cfg(target_os = "linux")]
const HELPER_FAILED: i32 = 126;
/// The helper's exit code when the program could not be started.
#[cfg(target_os = "linux")]
const PROGRAM_NOT_STARTED: i32 = 127;

/// What the helper is told: the folders to read, those to write, the program and its arguments.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HelperArgs {
    pub(crate) read: Vec<PathBuf>,
    pub(crate) write: Vec<PathBuf>,
    pub(crate) program: OsString,
    pub(crate) args: Vec<OsString>,
}

/// The helper's arguments up to the program: `--cage-exec --ro <p>… --rw <p>… --`.
pub(crate) fn helper_argv(read: &[PathBuf], write: &[PathBuf]) -> Vec<OsString> {
    let mut a = vec![OsString::from(CAGE_EXEC_FLAG)];
    for (flag, paths) in [("--ro", read), ("--rw", write)] {
        for path in paths {
            a.push(flag.into());
            a.push(path.into());
        }
    }
    a.push("--".into());
    a
}

/// Reads the helper's arguments after [`CAGE_EXEC_FLAG`]; everything after
/// `--` is the program and its arguments, taken as they are.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_helper_args(
    args: impl IntoIterator<Item = OsString>,
) -> Result<HelperArgs, &'static str> {
    let mut args = args.into_iter();
    let (mut read, mut write) = (Vec::new(), Vec::new());
    loop {
        let flag = args.next().ok_or("the cage helper got no program")?;
        let into = match flag.to_str() {
            Some("--") => break,
            Some("--ro") => &mut read,
            Some("--rw") => &mut write,
            _ => return Err("the cage helper got an unknown argument"),
        };
        let path = PathBuf::from(args.next().ok_or("a cage helper rule names no folder")?);
        if !path.is_absolute() {
            return Err("a cage helper rule names a relative folder");
        }
        into.push(path);
    }
    let program = args.next().ok_or("the cage helper got no program")?;
    Ok(HelperArgs {
        read,
        write,
        program,
        args: args.collect(),
    })
}

/// The helper: restricts itself as `args` say, then becomes the program. Never
/// returns; on any failure it writes why to stderr (the run's output) and exits.
#[cfg(target_os = "linux")]
pub fn landlock_exec_main(args: impl IntoIterator<Item = OsString>) -> ! {
    use std::os::unix::process::CommandExt;

    let helper = match parse_helper_args(args) {
        Ok(helper) => helper,
        Err(why) => fail(why, HELPER_FAILED),
    };
    if restrict(&helper.read, &helper.write).is_err() {
        fail("the cage could not restrict its files", HELPER_FAILED);
    }
    let err = std::process::Command::new(&helper.program)
        .args(&helper.args)
        .exec();
    let code = if err.kind() == std::io::ErrorKind::NotFound {
        PROGRAM_NOT_STARTED
    } else {
        HELPER_FAILED
    };
    fail("the program could not be started in the cage", code)
}

#[cfg(target_os = "linux")]
fn fail(why: &str, code: i32) -> ! {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "cage: {why}");
    std::process::exit(code)
}

/// Whether this computer's kernel enforces Landlock: a throwaway thread
/// restricts itself as a run would (a restriction holds for its thread only).
#[cfg(target_os = "linux")]
pub(crate) fn landlock_available() -> bool {
    std::thread::Builder::new()
        .name("landlock-probe".into())
        .spawn(|| restrict(&[], &[]).is_ok_and(|held| held))
        .ok()
        .and_then(|probe| probe.join().ok())
        .unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn landlock_available() -> bool {
    false
}

/// Restricts the calling thread (and what it starts) to reading and running
/// `read` and fully using `write`: whether the kernel enforces it.
#[cfg(target_os = "linux")]
fn restrict(read: &[PathBuf], write: &[PathBuf]) -> Result<bool, landlock::RulesetError> {
    use landlock::{
        ABI, Access, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, path_beneath_rules,
    };
    // The newest file rights this code knows; an older kernel enforces what it
    // has (best effort), an absent one nothing.
    let abi = ABI::V5;
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))?
        .create()?
        .add_rules(path_beneath_rules(
            read.iter().filter(|p| p.exists()),
            AccessFs::from_read(abi),
        ))?
        .add_rules(path_beneath_rules(
            write.iter().filter(|p| p.exists()),
            AccessFs::from_all(abi),
        ))?
        .restrict_self()?;
    Ok(status.ruleset != RulesetStatus::NotEnforced)
}

#[cfg(test)]
#[path = "cage_exec_tests.rs"]
mod tests;
