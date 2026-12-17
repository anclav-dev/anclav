//! A pack from the guest on the Mac. Git trusts a pack's index for which object
//! is where, so the guest's index is never taken ([`crate::gitobject`]): once
//! the pack is in place, the Mac's own git builds its index from the pack itself
//! (`git index-pack` hashes every object it lists). Until then git ignores the
//! pack; one git cannot index is removed and the change refused. Git runs outside
//! any repository, with no configuration but its defaults (nothing of the
//! project's, the person's or the guest's), no terminal, and a time limit.
//! When the guest deletes a pack, the indexes the Mac made for it go with it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anclav_host_program::{RunError, RunLimits, run_bounded};

use crate::fsops::{Refusal, Root};
use crate::gitobject::{ObjectFile, object_file};
use crate::ignore::TEMP_PREFIX;
use crate::tree::Entry;

/// The longest an index may take to build (a pack of the size limit is minutes).
const INDEX_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// What git derives from a pack, beside it.
const COMPANIONS: [&str; 6] = ["idx", "rev", "bitmap", "mtimes", "keep", "promisor"];
/// Git's index of several packs, which may name a pack that went.
const MULTI_PACK_INDEX: &str = "multi-pack-index";

/// A file just written on the Mac at `rel` (`landed`): a pack gets its index made
/// by the Mac's git, or goes again and is refused.
pub(crate) fn after_landing(
    root: &Root,
    rel: &str,
    landed: Result<Entry, Refusal>,
) -> Result<Entry, Refusal> {
    let entry = landed?;
    let Some(ObjectFile::Pack { sha256 }) = object_file(rel) else {
        return Ok(entry);
    };
    let full = root.resolve(rel)?;
    match index(&full, sha256) {
        Ok(()) => Ok(entry),
        Err(why) => {
            let _ = fs::remove_file(&full);
            Err(Refusal(format!("{rel} from the machine was not taken: {why}")))
        }
    }
}

/// Builds `pack`'s index beside it (`pack-<hash>.idx`), first under a temporary
/// name the sync ignores.
fn index(pack: &Path, sha256: bool) -> Result<(), String> {
    let git = crate::hostgit::gits()
        .into_iter()
        .next()
        .ok_or("no git on this computer to index it")?;
    let idx = pack.with_extension("idx");
    let name = idx
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("not a pack name")?;
    let tmp = idx.with_file_name(format!("{TEMP_PREFIX}{name}"));
    let mut cmd = Command::new(git);
    cmd.arg("index-pack");
    if sha256 {
        cmd.arg("--object-format=sha256");
    }
    cmd.arg("--no-rev-index")
        .arg("-o")
        .arg(&tmp)
        .arg(pack)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir("/");
    let ran = run(&mut cmd);
    let done = ran.and_then(|()| fs::rename(&tmp, &idx).map_err(|e| e.to_string()));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Runs `cmd` to its end within [`INDEX_TIMEOUT`].
fn run(cmd: &mut Command) -> Result<(), String> {
    match run_bounded(cmd, RunLimits::new(INDEX_TIMEOUT, 0, 0)) {
        Ok(out) if out.status.success() => Ok(()),
        Ok(_) => Err("git could not index it: not a whole, valid pack".to_owned()),
        Err(RunError::Spawn(e)) => Err(format!("git could not start: {e}")),
        Err(RunError::Wait(e)) => Err(e.to_string()),
        Err(RunError::TimedOut) => Err("indexing it took too long".to_owned()),
    }
}

/// The guest deleted the pack at `rel` on the Mac: what git derived from it goes
/// too (an index without its pack breaks reads), and the multi-pack index, which
/// git makes again.
pub(crate) fn forget_companions(root: &Root, rel: &str) {
    if !matches!(object_file(rel), Some(ObjectFile::Pack { .. })) {
        return;
    }
    let Ok(pack) = root.resolve(rel) else { return };
    let mut gone: Vec<PathBuf> = COMPANIONS.iter().map(|ext| pack.with_extension(ext)).collect();
    gone.push(pack.with_file_name(MULTI_PACK_INDEX));
    for p in gone {
        let _ = fs::remove_file(p);
    }
}
