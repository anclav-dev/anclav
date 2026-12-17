//! Which anclav install a profile's folder on this server belongs to.
//!
//! Profile ids are unique within one install's data only: two installs (two
//! computers, two users, a second data directory) that share a server account
//! can make profiles with the same id. Each command the app runs here says
//! which install sent it (`ANCLAV_OWNER`, a token the app derives for this
//! server alone, so servers cannot link one install across them); the install
//! that makes a profile's folder keeps its token in `profiles/<id>.owner`
//! (beside the folder: an encrypted profile's folder is a mountpoint), and a command
//! from another install is refused before anything is read, started, stopped,
//! forwarded or removed.
//!
//! A folder from before owners (made by 0.3.7 and older) has no owner. Reading
//! or tearing it down claims nothing, as before; only a command that makes or
//! starts the machine claims it, and only when the app says its own records
//! show it used that folder (`ANCLAV_USED_BEFORE=1`). Any other install's
//! start there is refused: the id is taken on this server. `adopt` hands a
//! folder to the asking install, after the person confirmed it in the app
//! (its data folder was restored or moved and its token changed).

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::crypt;
use crate::machine::{Places, private_dir};

/// The environment variable the app puts the install's token in.
pub const OWNER_VAR: &str = "ANCLAV_OWNER";
/// Set to `1` by the app when its own records show it used the profile's
/// folder here before owners existed.
pub const USED_BEFORE_VAR: &str = "ANCLAV_USED_BEFORE";
const PRIVATE_FILE: u32 = 0o600;
/// A token: lowercase hex of this length.
const TOKEN_LEN: usize = 32;

/// What a command does to a profile's folder, for whose it may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    /// Reads, stops, locks or removes it: claims nothing.
    Read,
    /// Makes or starts it; `used_before`: the app's records show this install
    /// used a folder that has no owner yet.
    Make { used_before: bool },
    /// Hands the folder to the asking install (the person confirmed it).
    Adopt,
}

impl Claim {
    /// The claim of helper command `command`; `used_before`: the value of
    /// [`USED_BEFORE_VAR`].
    pub fn of(command: &str, used_before: Option<&str>) -> Self {
        match command {
            "start" | "start-direct" | "disk" | "init-crypt" => Self::Make {
                used_before: used_before == Some("1"),
            },
            "adopt" => Self::Adopt,
            _ => Self::Read,
        }
    }
}

/// The install's token from the environment value `raw`, checked.
pub fn token(raw: Option<&str>) -> Result<Option<&str>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let plain = raw.len() == TOKEN_LEN && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !plain {
        bail!("{OWNER_VAR} is not an install's token");
    }
    Ok(Some(raw))
}

/// Lets `owner` act on profile `id` as `how` says, or refuses.
pub fn claim(places: &Places, id: &str, owner: Option<&str>, how: Claim) -> Result<()> {
    let path = owner_file(places, id);
    let kept = match fs::read_to_string(&path) {
        Ok(text) => Some(text.trim().to_owned()),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let there = places.profile(id).exists() || crypt::cipher_dir(places, id).exists();
    match (kept, owner, how) {
        (Some(kept), Some(owner), _) if kept == owner => Ok(()),
        (_, Some(owner), Claim::Adopt) => {
            if !there {
                bail!("profile {id} has no folder on this server; nothing was taken over");
            }
            replace(&path, owner)
        }
        (_, None, Claim::Adopt) => bail!("only an install that names itself can take a profile over"),
        (Some(_), _, _) => bail!(
            "profile {id} on this server belongs to another anclav install (another computer or data \
             folder using this server account); nothing of it was touched. If it is this install's \
             (its data folder was restored or moved), take it over with `anclav server adopt {id}`"
        ),
        (None, None, _) | (None, Some(_), Claim::Read) => Ok(()),
        (None, Some(owner), Claim::Make { used_before }) => {
            if there && !used_before {
                bail!(
                    "profile id {id} is taken on this server by a folder an older anclav made, which \
                     this install has no record of using; nothing was touched. If it is this \
                     install's, take it over with `anclav server adopt {id}`"
                );
            }
            private_dir(&places.data.join("profiles"))?;
            write_new(&path, owner)?;
            // Another install may have claimed it at the same moment: the file
            // that won is the answer.
            claim(places, id, Some(owner), Claim::Read)
        }
    }
}

/// Lets go of profile `id` once its folders are gone (`forget`).
pub fn release(places: &Places, id: &str) -> Result<()> {
    match fs::remove_file(owner_file(places, id)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn owner_file(places: &Places, id: &str) -> PathBuf {
    places.data.join("profiles").join(format!("{id}.owner"))
}

/// `owner` written whole to a private file beside `path`, whose path is
/// returned.
fn written_beside(path: &Path, owner: &str) -> std::io::Result<PathBuf> {
    let tmp = path.with_extension(format!("owner.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&tmp)?;
    file.write_all(format!("{owner}\n").as_bytes())?;
    file.sync_all()?;
    Ok(tmp)
}

/// Writes `owner` to a new file at `path`, whole: it is written beside, then
/// linked into place, so no reader sees it half-written. One there already is
/// left as it is.
fn write_new(path: &Path, owner: &str) -> Result<()> {
    let linked = written_beside(path, owner).and_then(|tmp| {
        let linked = match fs::hard_link(&tmp, path) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(e),
            _ => Ok(()),
        };
        let _ = fs::remove_file(&tmp);
        linked
    });
    linked.with_context(|| format!("write {}", path.display()))
}

/// Puts `owner` in place of whatever `path` held, whole.
fn replace(path: &Path, owner: &str) -> Result<()> {
    private_dir(path.parent().unwrap_or(path))?;
    let moved = written_beside(path, owner).and_then(|tmp| {
        let moved = fs::rename(&tmp, path);
        if moved.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        moved
    });
    moved.with_context(|| format!("write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP: &str = "0123456789abcdef0123456789abcdef";
    const DESKTOP: &str = "fedcba9876543210fedcba9876543210";

    fn places(dir: &Path) -> Places {
        Places {
            data: dir.join("data"),
            runs: dir.join("run"),
        }
    }

    const MAKE: Claim = Claim::Make { used_before: false };

    #[test]
    fn a_profile_made_by_one_install_is_refused_to_another() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        claim(&places, "work", Some(LAPTOP), MAKE).unwrap();
        assert!(owner_file(&places, "work").exists());
        claim(&places, "work", Some(LAPTOP), Claim::Read).unwrap();

        let refused = claim(&places, "work", Some(DESKTOP), MAKE).unwrap_err();
        assert!(
            refused.to_string().contains("another anclav install"),
            "{refused}"
        );
        assert!(
            refused.to_string().contains("anclav server adopt work"),
            "{refused}"
        );
        assert!(
            claim(&places, "work", None, Claim::Read).is_err(),
            "an app that names no install"
        );
        assert_eq!(
            fs::read_to_string(owner_file(&places, "work")).unwrap(),
            format!("{LAPTOP}\n")
        );

        // Once the laptop forgets it, the id is free for whoever makes it next.
        release(&places, "work").unwrap();
        claim(&places, "work", Some(DESKTOP), MAKE).unwrap();
    }

    #[test]
    fn reading_or_tearing_down_a_folder_from_before_owners_claims_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        fs::create_dir_all(places.profile("old")).unwrap();
        for command in ["status", "stop", "lock", "unlock", "forget", "forget-direct"] {
            claim(&places, "old", Some(DESKTOP), Claim::of(command, Some("1"))).unwrap();
            assert!(!owner_file(&places, "old").exists(), "{command} claimed it");
        }
        claim(&places, "old", None, MAKE).unwrap();
        assert!(!owner_file(&places, "old").exists(), "an old app claims nothing");
    }

    #[test]
    fn only_the_install_that_used_a_folder_from_before_owners_claims_it_by_starting() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        fs::create_dir_all(places.profile("old")).unwrap();
        let refused = claim(&places, "old", Some(DESKTOP), Claim::of("start", None)).unwrap_err();
        assert!(refused.to_string().contains("taken on this server"), "{refused}");
        assert!(!owner_file(&places, "old").exists());

        claim(&places, "old", Some(LAPTOP), Claim::of("disk", Some("1"))).unwrap();
        assert!(claim(&places, "old", Some(DESKTOP), Claim::Read).is_err());
        claim(&places, "old", Some(LAPTOP), Claim::of("start", None)).unwrap();
    }

    #[test]
    fn adopting_hands_an_existing_folder_to_the_asking_install() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        claim(&places, "work", Some(LAPTOP), MAKE).unwrap();
        fs::create_dir_all(places.profile("work")).unwrap();
        claim(&places, "work", Some(DESKTOP), Claim::of("adopt", None)).unwrap();
        claim(&places, "work", Some(DESKTOP), Claim::Read).unwrap();
        assert!(claim(&places, "work", Some(LAPTOP), Claim::Read).is_err());
        assert!(claim(&places, "gone", Some(DESKTOP), Claim::Adopt).is_err());
        assert!(claim(&places, "work", None, Claim::Adopt).is_err());
        let mode = fs::metadata(owner_file(&places, "work")).unwrap().permissions();
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777, 0o600);
    }

    #[test]
    fn asking_after_a_missing_profile_makes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let places = places(dir.path());
        claim(&places, "gone", Some(LAPTOP), Claim::Read).unwrap();
        assert!(!owner_file(&places, "gone").exists());
    }

    #[test]
    fn only_a_plain_token_names_an_install() {
        assert_eq!(token(None).unwrap(), None);
        assert_eq!(token(Some(LAPTOP)).unwrap(), Some(LAPTOP));
        for bad in ["", "../x", "0123456789ABCDEF0123456789ABCDEF", "0123"] {
            assert!(token(Some(bad)).is_err(), "{bad}");
        }
    }
}
