//! A repository's object store is one whole. A repack or `git gc` in the machine
//! adds a pack and deletes the loose objects and packs it replaces; if the Mac
//! does not take the new pack (larger than the file limit, git could not index it,
//! the disk nearly full, still on its way), carrying the deletions out would leave
//! the person's repository without those objects. So a deletion under a
//! repository's `objects/` on one side waits while the other side has an object
//! or pack there that this side lacks, and is made once that is in. The same the
//! other way round, for a `git gc` on the Mac.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use crate::gitobject::object_file;
use crate::merge::{Action, Side};
use crate::names::fold;
use crate::tree::{Entry, Tree};

/// How often held object deletions are looked at again when nothing else makes a
/// cycle: the objects they wait for may have come meanwhile.
pub const OBJECTS_RECHECK: Duration = Duration::from_secs(30);

/// Deletions of git objects that wait for the objects replacing them: on the
/// machine's side (`on_guest`) or this computer's; `path` is one object or pack
/// the deleting side does not have yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectsWaiting {
    pub on_guest: bool,
    pub path: String,
}

/// The object deletions held in the last plan.
#[derive(Debug, Default)]
pub struct ObjectsHold {
    held: BTreeSet<String>,
    /// What to tell: an addition not on its way in this cycle.
    told: Option<ObjectsWaiting>,
}

/// The `objects` folder `path` (an object or a pack) is in, as the path names it.
fn objects_dir(path: &str) -> Option<String> {
    object_file(path)?;
    let parts: Vec<&str> = path.split('/').collect();
    let at = parts.iter().rposition(|p| fold(p) == "objects")?;
    Some(parts[..=at].join("/"))
}

/// An object or pack under `dir` that `other` has and `have` lacks.
fn missing(dir: &str, have: &Tree, other: &Tree) -> Option<String> {
    let prefix = format!("{dir}/");
    other
        .range(prefix.clone()..)
        .take_while(|(p, _)| p.starts_with(&prefix))
        .find(|(p, e)| {
            matches!(e, Entry::File { .. }) && object_file(p).is_some() && !Entry::same(have.get(*p), Some(e))
        })
        .map(|(p, _)| p.clone())
}

impl ObjectsHold {
    /// Takes out of `deletes` every deletion of an object or pack on a side
    /// whose repository lacks an object or pack the other side has there;
    /// `sending`: the actions of this cycle (what is on its way is not told).
    pub fn hold(&mut self, deletes: &mut Vec<Action>, sending: &[Action], host: &Tree, guest: &Tree) {
        self.held.clear();
        self.told = None;
        let on_way: BTreeSet<(Side, &str)> = sending
            .iter()
            .filter_map(|a| match a {
                Action::Send { to, path, .. } => Some((*to, path.as_str())),
                _ => None,
            })
            .collect();
        let mut lacking: HashMap<(Side, String), Option<String>> = HashMap::new();
        let mut first_told = None;
        deletes.retain(|a| {
            let Action::Delete { on, path, .. } = a else {
                return true;
            };
            let Some(dir) = objects_dir(path) else {
                return true;
            };
            let (have, other) = match on {
                Side::Host => (host, guest),
                Side::Guest => (guest, host),
            };
            let Some(wanted) = lacking
                .entry((*on, dir))
                .or_insert_with_key(|(_, d)| missing(d, have, other))
                .clone()
            else {
                return true;
            };
            let waiting = ObjectsWaiting {
                on_guest: *on == Side::Guest,
                path: wanted,
            };
            if first_told.is_none() && !on_way.contains(&(*on, waiting.path.as_str())) {
                first_told = Some(waiting.clone());
            }
            self.held.insert(path.clone());
            false
        });
        self.told = first_told;
    }

    /// The held deletions: each cycle looks at them again.
    pub fn held_paths(&self) -> impl Iterator<Item = &String> {
        self.held.iter()
    }

    /// Held deletions waiting for something not on its way.
    pub fn told(&self) -> Option<ObjectsWaiting> {
        self.told.clone()
    }

    /// When to look again, while deletions are held.
    pub fn next(&self) -> Option<Duration> {
        (!self.held.is_empty()).then_some(OBJECTS_RECHECK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Hash;

    fn file(h: u8) -> Entry {
        Entry::File {
            size: 1,
            mtime_ns: 0,
            hash: Hash([h; 32]),
            exec: false,
        }
    }

    const LOOSE: &str = ".git/objects/01/23456789abcdef0123456789abcdef01234567";
    const PACK: &str = ".git/objects/pack/pack-0123456789abcdef0123456789abcdef01234567.pack";

    fn delete_loose() -> Vec<Action> {
        vec![Action::Delete {
            on: Side::Host,
            path: LOOSE.into(),
            expect: file(1),
        }]
    }

    #[test]
    fn object_deletions_wait_for_the_pack_that_replaces_them() {
        let host = Tree::from([(LOOSE.to_owned(), file(1))]);
        let guest = Tree::from([(PACK.to_owned(), file(2))]);
        let mut hold = ObjectsHold::default();
        let mut d = delete_loose();
        let send = [Action::Send {
            to: Side::Host,
            path: PACK.into(),
            entry: file(2),
            expect: None,
        }];
        hold.hold(&mut d, &send, &host, &guest);
        assert!(d.is_empty(), "held while the pack is on its way");
        assert_eq!(hold.told(), None, "and not told: it is coming");
        let mut d = delete_loose();
        hold.hold(&mut d, &[], &host, &guest);
        assert!(d.is_empty());
        assert_eq!(
            hold.told(),
            Some(ObjectsWaiting {
                on_guest: false,
                path: PACK.into()
            })
        );
        assert_eq!(hold.next(), Some(OBJECTS_RECHECK));
        // The pack is in: the deletions go.
        let host = Tree::from([(LOOSE.to_owned(), file(1)), (PACK.to_owned(), file(2))]);
        let mut d = delete_loose();
        hold.hold(&mut d, &[], &host, &guest);
        assert_eq!(d.len(), 1);
        assert_eq!((hold.told(), hold.next()), (None, None));
    }

    #[test]
    fn other_deletions_and_other_repositories_go() {
        let guest = Tree::from([(format!("sub/{PACK}"), file(2))]);
        let mut d = delete_loose();
        d.push(Action::Delete {
            on: Side::Host,
            path: "src/a.rs".into(),
            expect: file(1),
        });
        ObjectsHold::default().hold(&mut d, &[], &Tree::new(), &guest);
        assert_eq!(d.len(), 2);
    }
}
