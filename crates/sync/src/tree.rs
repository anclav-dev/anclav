//! A project's tree as both sides describe it: relative paths (with `/`) to entries.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// A blake3 hash of a file's content, as hex in JSON.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hash(pub [u8; 32]);

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.0 {
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Hash({})", &self.to_string()[..12])
    }
}

impl TryFrom<String> for Hash {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        let bad = || format!("not a hash: {s}");
        if s.len() != 64 {
            return Err(bad());
        }
        let mut out = [0u8; 32];
        for (i, o) in out.iter_mut().enumerate() {
            *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
        }
        Ok(Self(out))
    }
}

impl From<Hash> for String {
    fn from(h: Hash) -> Self {
        h.to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Entry {
    File {
        size: u64,
        /// Nanoseconds since the Unix epoch; decides which side of a conflict wins.
        mtime_ns: i64,
        hash: Hash,
        exec: bool,
    },
    Dir,
    Symlink {
        target: String,
    },
}

impl Entry {
    /// Whether two entries hold the same thing; times do not count.
    pub fn same(a: Option<&Self>, b: Option<&Self>) -> bool {
        match (a, b) {
            (None, None) | (Some(Self::Dir), Some(Self::Dir)) => true,
            (
                Some(Self::File {
                    hash: h1, exec: x1, ..
                }),
                Some(Self::File {
                    hash: h2, exec: x2, ..
                }),
            ) => h1 == h2 && x1 == x2,
            (Some(Self::Symlink { target: t1 }), Some(Self::Symlink { target: t2 })) => t1 == t2,
            _ => false,
        }
    }

    pub fn mtime_ns(&self) -> i64 {
        match self {
            Self::File { mtime_ns, .. } => *mtime_ns,
            _ => 0,
        }
    }

    pub fn hash(&self) -> Option<Hash> {
        match self {
            Self::File { hash, .. } => Some(*hash),
            _ => None,
        }
    }
}

pub type Tree = BTreeMap<String, Entry>;

/// What turns `old` into `new`: entries new or different, and paths gone.
pub fn changes(old: &Tree, new: &Tree) -> (Tree, Vec<String>) {
    let changed = new
        .iter()
        .filter(|(p, e)| old.get(*p) != Some(*e))
        .map(|(p, e)| (p.clone(), e.clone()))
        .collect();
    let removed = old.keys().filter(|p| !new.contains_key(*p)).cloned().collect();
    (changed, removed)
}

/// Applies [`changes`] to the older tree.
pub fn apply_changes(tree: &mut Tree, changed: Tree, removed: Vec<String>) {
    for p in removed {
        tree.remove(&p);
    }
    tree.extend(changed);
}

/// The parent of a relative path, if it has one.
pub fn parent(path: &str) -> Option<&str> {
    path.rsplit_once('/').map(|(p, _)| p)
}

/// Remove the exact path and its descendants without visiting unrelated entries.
pub(crate) fn remove_under<V>(map: &mut BTreeMap<String, V>, path: &str) {
    if path.is_empty() {
        map.clear();
        return;
    }
    map.remove(path);
    // '0' follows '/' in byte order, so this range covers exactly the "path/" prefix.
    let descendants = format!("{path}/")..format!("{path}0");
    map.extract_if(descendants, |_, _| true).for_each(drop);
}

/// Removes and returns the entries at `top` and under it (all when empty).
pub(crate) fn take_under(tree: &mut Tree, top: &str) -> Tree {
    if top.is_empty() {
        return std::mem::take(tree);
    }
    let keys: Vec<String> = tree
        .range(top.to_owned()..)
        .take_while(|(p, _)| p.starts_with(top))
        .filter(|(p, _)| crate::scan::under(p, top))
        .map(|(p, _)| p.clone())
        .collect();
    keys.into_iter().filter_map(|k| tree.remove_entry(&k)).collect()
}

pub(crate) fn take_under_set(set: &mut BTreeSet<String>, top: &str) -> Vec<String> {
    let keys: Vec<String> = set
        .range(top.to_owned()..)
        .take_while(|p| p.starts_with(top))
        .filter(|p| crate::scan::under(p, top))
        .cloned()
        .collect();
    for k in &keys {
        set.remove(k);
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_round_trip_as_hex() {
        let h = Hash([0xAB; 32]);
        let s: String = h.into();
        assert_eq!(s.len(), 64);
        assert_eq!(Hash::try_from(s).unwrap(), h);
        assert!(Hash::try_from("zz".to_owned()).is_err());
    }

    #[test]
    fn sameness_ignores_times() {
        let f = |mtime_ns| Entry::File {
            size: 1,
            mtime_ns,
            hash: Hash([1; 32]),
            exec: false,
        };
        assert!(Entry::same(Some(&f(1)), Some(&f(2))));
        assert!(!Entry::same(Some(&f(1)), Some(&Entry::Dir)));
        assert!(!Entry::same(Some(&f(1)), None));
        assert_eq!(parent("a/b/c"), Some("a/b"));
        assert_eq!(parent("a"), None);
    }

    #[test]
    fn changes_turn_one_tree_into_the_other() {
        let f = |n: u8| Entry::File {
            size: 1,
            mtime_ns: 1,
            hash: Hash([n; 32]),
            exec: false,
        };
        let old: Tree = [("a".into(), f(1)), ("b".into(), f(2))].into();
        let new: Tree = [("a".into(), f(1)), ("c".into(), Entry::Dir), ("b".into(), f(3))].into();
        let (changed, removed) = changes(&old, &new);
        assert_eq!(changed.len(), 2);
        assert!(removed.is_empty());
        let mut back = old.clone();
        apply_changes(&mut back, changed, removed);
        assert_eq!(back, new);
        let (changed, removed) = changes(&new, &old);
        let mut back = new;
        apply_changes(&mut back, changed, removed);
        assert_eq!(back, old);
    }
}
