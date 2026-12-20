//! SSH private keys picked from a file for an SSH exit wait here, behind an
//! opaque expiring token, until a save uses them (and drops them): the page
//! never holds the key, as it never holds a picked upload or a saved password.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use rand::{Rng, rng};
use zeroize::Zeroizing;

use crate::error::{Code, CommandError, CommandResult};

/// Picks kept at once: the oldest goes first.
const KEPT: usize = 4;
/// A pick nobody saved is forgotten after this.
const TTL: Duration = Duration::from_secs(15 * 60);

type Picks = Vec<(String, Zeroizing<String>, Instant)>;

static PICKS: Mutex<Picks> = Mutex::new(Vec::new());

/// Keeps a picked key; returns the token the page sends instead of it.
pub(crate) fn remember(key: String) -> String {
    remember_in(&PICKS, Zeroizing::new(key), Instant::now())
}

/// The key the exit's token stands for (`None`: the exit names no picked
/// key). A token no longer kept is a pick that expired: the person picks the
/// file again (`why: keyFileExpired`).
pub(crate) fn picked_key(token: Option<&String>) -> CommandResult<Option<Zeroizing<String>>> {
    let Some(token) = token.map(|t| t.trim()).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    key_in(&PICKS, token, Instant::now())
        .map(Some)
        .ok_or_else(|| CommandError::new(Code::SshExit).with("why", "keyFileExpired"))
}

/// Drops a pick once the exit that used it is saved.
pub(crate) fn forget(token: &str) {
    forget_in(&PICKS, token);
}

/// Drops and zeroizes every pending picked SSH private key (e.g. on Panic Lock).
pub(crate) fn clear_all() {
    clear_in(&PICKS);
}

fn clear_in(picks: &Mutex<Picks>) {
    picks.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

fn forget_in(picks: &Mutex<Picks>, token: &str) {
    picks
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|(t, _, _)| t != token);
}

fn remember_in(picks: &Mutex<Picks>, key: Zeroizing<String>, now: Instant) -> String {
    let token = format!("{:032x}", rng().random::<u128>());
    let mut all = picks.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(_, _, at)| now.saturating_duration_since(*at) < TTL);
    if all.len() >= KEPT {
        all.remove(0);
    }
    all.push((token.clone(), key, now));
    token
}

fn key_in(picks: &Mutex<Picks>, token: &str, now: Instant) -> Option<Zeroizing<String>> {
    let mut all = picks.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(_, _, at)| now.saturating_duration_since(*at) < TTL);
    all.iter()
        .find(|(t, _, _)| t == token)
        .map(|(_, key, _)| key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_found_by_its_token_until_it_expires_or_is_pushed_out() {
        let picks = Mutex::new(Vec::new());
        let start = Instant::now();
        let first = remember_in(&picks, Zeroizing::new("key-1".into()), start);
        assert_eq!(
            key_in(&picks, &first, start).as_deref().map(String::as_str),
            Some("key-1")
        );
        assert!(key_in(&picks, "not-a-token", start).is_none());
        assert!(key_in(&picks, &first, start + TTL).is_none(), "expired");

        let tokens: Vec<String> = (0..=KEPT)
            .map(|i| remember_in(&picks, Zeroizing::new(format!("key-{i}")), start))
            .collect();
        assert!(
            key_in(&picks, &tokens[0], start).is_none(),
            "the oldest pick goes first"
        );
        assert!(key_in(&picks, &tokens[KEPT], start).is_some());
        forget_in(&picks, &tokens[KEPT]);
        assert!(
            key_in(&picks, &tokens[KEPT], start).is_none(),
            "a used pick is gone"
        );
    }

    #[test]
    fn a_pick_no_longer_kept_says_the_file_pick_expired() {
        let err = picked_key(Some(&"never-picked".to_owned())).unwrap_err();
        assert_eq!(err.code, Code::SshExit);
        assert!(format!("{err:?}").contains("keyFileExpired"), "{err:?}");
        assert!(picked_key(None).unwrap().is_none());
        assert!(picked_key(Some(&"  ".to_owned())).unwrap().is_none());
    }

    #[test]
    fn clear_all_invalidates_pending_tokens() {
        let picks = Mutex::new(Vec::new());
        let start = Instant::now();
        let t1 = remember_in(&picks, Zeroizing::new("key-1".into()), start);
        let t2 = remember_in(&picks, Zeroizing::new("key-2".into()), start);
        clear_in(&picks);
        assert!(key_in(&picks, &t1, start).is_none());
        assert!(key_in(&picks, &t2, start).is_none());
    }
}
