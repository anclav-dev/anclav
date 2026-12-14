//! Symlink chain resolution inside a project root, including dangling tails,
//! before a link is renamed into place.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Maximum symlink indirections followed before refusing as a loop (matches POSIX `SYMLOOP_MAX`).
const MAX_SYMLINK_HOPS: usize = 40;

/// Whether installing a symlink at `full` pointing to `target` stays strictly
/// inside `root` after following every existing symlink along the chain
/// (including dangling suffixes and loops).
pub(super) fn target_stays_inside_root(root: &Path, full: &Path, target: &str) -> bool {
    let Ok(canon_root) = root.canonicalize() else {
        return false;
    };
    let Some(parent) = full.parent() else {
        return false;
    };
    let Ok(mut cur) = parent.canonicalize() else {
        return false;
    };
    if !cur.starts_with(&canon_root) {
        return false;
    }
    let Some(file_name) = full.file_name() else {
        return false;
    };
    let canon_full = cur.join(file_name);
    let mut queue = VecDeque::new();
    if !push_front(&mut queue, Path::new(target), &canon_root, &mut cur) {
        return false;
    }
    let mut hops = 0usize;
    while let Some(seg) = queue.pop_front() {
        if seg == ".." {
            if !cur.pop() || !cur.starts_with(&canon_root) {
                return false;
            }
            continue;
        }
        let next = cur.join(&seg);
        if next == canon_full {
            hops += 1;
            if hops > MAX_SYMLINK_HOPS || !push_front(&mut queue, Path::new(target), &canon_root, &mut cur) {
                return false;
            }
            continue;
        }
        match next.symlink_metadata() {
            Ok(m) if m.is_symlink() => {
                hops += 1;
                if hops > MAX_SYMLINK_HOPS {
                    return false;
                }
                let Ok(linked) = fs::read_link(&next) else {
                    return false;
                };
                if !push_front(&mut queue, &linked, &canon_root, &mut cur) {
                    return false;
                }
            }
            Ok(_) => cur = next,
            Err(e) if e.kind() == io::ErrorKind::NotFound => cur = next,
            Err(_) => return false,
        }
    }
    cur.starts_with(&canon_root)
}

fn push_front(queue: &mut VecDeque<OsString>, path: &Path, canon_root: &Path, cur: &mut PathBuf) -> bool {
    let to_push = if path.is_absolute() {
        let Ok(rel) = path.strip_prefix(canon_root) else {
            return false;
        };
        *cur = canon_root.to_path_buf();
        rel
    } else {
        path
    };
    let mut parts = Vec::new();
    for c in to_push.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => parts.push(OsString::from("..")),
            Component::Normal(n) => parts.push(n.to_os_string()),
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    for part in parts.into_iter().rev() {
        queue.push_front(part);
    }
    true
}
