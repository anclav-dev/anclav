//! The profile's «Files» tab (ADR 0017): its machine's files browsed, previewed
//! and changed as its user, through the same use cases as `anclav files`.
//! Paths and names from the page are checked into the machine's types; what the
//! machine sends goes to the page as data (its hidden characters are shown
//! there by their codes). Transfers are in `files_transfer`.

use anclav_domain::{
    CHUNK_BYTES, EntryName, FileRefusal, FileRoot, GuestPath, IMAGE_MAX, Listing, PREVIEW_MAX, Preview,
    ProfileId, sniff, text_prefix,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use crate::AppHandle;

use crate::error::{Code, CommandError, CommandResult};
use crate::machine_projects::bound;
use crate::off_main;
use crate::views::profile_id;

/// A path the page names, as the machine's.
pub fn guest_path(path: &str) -> CommandResult<GuestPath> {
    GuestPath::try_from(path).map_err(|_| CommandError::new(Code::FileName))
}

/// A name the person typed, or the page names.
pub fn entry_name(name: &str) -> CommandResult<EntryName> {
    EntryName::try_from(name).map_err(|_| CommandError::new(Code::FileName))
}

/// Resolves `path` under an optional explorer `root`. When `root` is omitted,
/// `path` must already be a valid absolute [`GuestPath`] (backwards compatible).
/// When `forbid_protected_roots` is true, mutating `/`, `/tmp`, or `~` is
/// refused regardless of the active root (including `None` and `Root`).
fn resolve_path(
    shared: &crate::Shared,
    id: &ProfileId,
    path: &str,
    root: Option<FileRoot>,
    forbid_protected_roots: bool,
) -> CommandResult<GuestPath> {
    let home = if forbid_protected_roots || root == Some(FileRoot::Home) {
        Some(shared.core.files().home(id)?)
    } else {
        None
    };
    resolve_with_roots(path, root, home.as_ref(), forbid_protected_roots)
}

fn resolve_with_roots(
    path: &str,
    root: Option<FileRoot>,
    home: Option<&GuestPath>,
    forbid_protected_roots: bool,
) -> CommandResult<GuestPath> {
    let resolved = match root {
        None => guest_path(path)?,
        Some(FileRoot::Home) => {
            let anchor = home.ok_or_else(|| CommandError::new(Code::FileName))?;
            GuestPath::resolve_under(anchor, path).map_err(|_| CommandError::new(Code::FileName))?
        }
        Some(FileRoot::Tmp) => GuestPath::resolve_under(&GuestPath::tmp(), path)
            .map_err(|_| CommandError::new(Code::FileName))?,
        Some(FileRoot::Root) => GuestPath::resolve_under(&GuestPath::root(), path)
            .map_err(|_| CommandError::new(Code::FileName))?,
    };
    if forbid_protected_roots {
        let protected = home.map_or_else(
            || resolved.is_root() || resolved == GuestPath::tmp(),
            |h| resolved.is_protected_root(h),
        );
        if protected {
            return Err(CommandError::new(Code::File).with("why", FileRefusal::Denied.code()));
        }
    }
    Ok(resolved)
}

/// What a file looks like on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PreviewView {
    /// Text from `offset` to `next`; more follows while `next` is below `size`
    /// and [`PREVIEW_MAX`].
    Text { text: String, next: u64, size: u64 },
    /// An image the page shows from memory (`data` is base64).
    Image {
        mime: &'static str,
        data: String,
        size: u64,
    },
    /// An image larger than [`IMAGE_MAX`].
    TooLarge { size: u64 },
    /// Neither text nor one of the images shown.
    Nothing { size: u64 },
}

#[tauri::command]
pub async fn files_home(app: AppHandle, id: String) -> CommandResult<String> {
    off_main::run(app, move |_, shared| {
        Ok(shared.core.files().home(&profile_id(&id)?)?.into())
    })
    .await
}

#[tauri::command]
pub async fn files_list(
    app: AppHandle,
    id: String,
    path: String,
    root: Option<FileRoot>,
) -> CommandResult<Listing> {
    off_main::run(app, move |_, shared| {
        let pid = profile_id(&id)?;
        let target = resolve_path(shared, &pid, &path, root, false)?;
        Ok(shared.core.files().list(&pid, target)?)
    })
    .await
}

/// The file at `path` from `offset`: text a chunk at a time, an image whole.
#[tauri::command]
pub async fn files_preview(
    app: AppHandle,
    id: String,
    path: String,
    offset: u64,
    root: Option<FileRoot>,
) -> CommandResult<PreviewView> {
    off_main::run(app, move |_, shared| {
        let pid = profile_id(&id)?;
        let path = resolve_path(shared, &pid, &path, root, false)?;
        let files = shared.core.files();
        let (head, size) = files.peek(&pid, path.clone(), offset)?;
        if offset > 0 {
            return Ok(text(&head, offset, size));
        }
        match sniff(&head) {
            Preview::Text => Ok(text(&head, offset, size)),
            Preview::None => Ok(PreviewView::Nothing { size }),
            Preview::Image(_) if size > IMAGE_MAX => Ok(PreviewView::TooLarge { size }),
            Preview::Image(kind) => {
                let mut bytes = head;
                // The guest's size is a bound, never trusted past the cap.
                while (bytes.len() as u64) < size.min(IMAGE_MAX) {
                    let (more, _) = files.peek(&pid, path.clone(), bytes.len() as u64)?;
                    if more.is_empty() {
                        break;
                    }
                    bytes.extend(more);
                }
                bytes.truncate(usize::try_from(IMAGE_MAX).unwrap_or(usize::MAX));
                Ok(PreviewView::Image {
                    mime: kind.mime(),
                    data: STANDARD.encode(&bytes),
                    size,
                })
            }
        }
    })
    .await
}

fn text(bytes: &[u8], offset: u64, size: u64) -> PreviewView {
    match text_prefix(bytes) {
        Some(text) => {
            let next = offset.saturating_add(text.len() as u64);
            // Virtual files (such as /proc entries) can report size 0 while returning bytes.
            let size = size.max(next);
            // A part that ended inside a character, at its file's end, has no more.
            let next = if bytes.len() < CHUNK_BYTES {
                next.max(size)
            } else {
                next
            };
            PreviewView::Text {
                text: text.to_owned(),
                next: next.min(PREVIEW_MAX.max(offset)),
                size,
            }
        }
        None => PreviewView::Nothing { size },
    }
}

#[tauri::command]
pub async fn files_make_folder(
    app: AppHandle,
    id: String,
    folder: String,
    name: String,
    root: Option<FileRoot>,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let pid = profile_id(&id)?;
        let path = resolve_path(shared, &pid, &folder, root, false)?
            .join(&entry_name(&name)?)
            .map_err(|_| CommandError::new(Code::FileName))?;
        Ok(shared.core.files().make_folder(&pid, path)?)
    })
    .await
}

#[tauri::command]
pub async fn files_rename(
    app: AppHandle,
    id: String,
    path: String,
    name: String,
    root: Option<FileRoot>,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let target = resolve_path(shared, &profile.id, &path, root, true)?;
        let to = entry_name(&name)?;
        Ok(shared
            .core
            .files()
            .rename(&profile.id, target, to, &bound(&profile))?)
    })
    .await
}

#[tauri::command]
pub async fn files_delete(
    app: AppHandle,
    id: String,
    path: String,
    root: Option<FileRoot>,
) -> CommandResult<()> {
    off_main::run(app, move |_, shared| {
        let profile = shared.core.profile(&id)?;
        let target = resolve_path(shared, &profile.id, &path, root, true)?;
        Ok(shared
            .core
            .files()
            .delete(&profile.id, target, &bound(&profile))?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_a_part_at_a_time_and_stops_at_the_cap() {
        let PreviewView::Text {
            text: shown, next, ..
        } = text(b"hello", 0, 5)
        else {
            unreachable!("text")
        };
        assert_eq!((shown.as_str(), next), ("hello", 5));
        let cut = "a\u{444}".as_bytes();
        let full = vec![b'a'; CHUNK_BYTES - 1]
            .into_iter()
            .chain(cut.iter().copied().take(2));
        let part: Vec<u8> = full.collect();
        let PreviewView::Text { next, .. } = text(&part, 0, 10 << 20) else {
            unreachable!("text")
        };
        assert_eq!(
            next, CHUNK_BYTES as u64,
            "the cut character waits for the next part"
        );
        assert!(matches!(text(b"\0bin", 0, 4), PreviewView::Nothing { .. }));
        let PreviewView::Text { next, .. } = text(b"x", PREVIEW_MAX, PREVIEW_MAX + 9) else {
            unreachable!("text")
        };
        assert_eq!(next, PREVIEW_MAX, "nothing past the cap");
    }

    #[test]
    fn a_preview_serializes_with_the_names_the_page_reads() {
        let image = PreviewView::Image {
            mime: "image/png",
            data: "AA==".into(),
            size: 1,
        };
        assert_eq!(
            serde_json::to_value(image).unwrap(),
            serde_json::json!({"kind": "image", "mime": "image/png", "data": "AA==", "size": 1})
        );
        assert_eq!(
            serde_json::to_value(PreviewView::TooLarge { size: 2 }).unwrap(),
            serde_json::json!({"kind": "tooLarge", "size": 2})
        );
    }

    #[test]
    fn virtual_file_with_zero_reported_size_uses_read_length() {
        let PreviewView::Text {
            text: shown,
            next,
            size,
        } = text(b"Linux version 6.12", 0, 0)
        else {
            unreachable!("text")
        };
        assert_eq!(shown, "Linux version 6.12");
        assert_eq!(next, 18);
        assert_eq!(size, 18);
    }

    #[test]
    fn root_confinement_blocks_traversal_escape_and_mutating_protected_roots() {
        let home = GuestPath::try_from("/home/dev").unwrap();
        assert_eq!(
            resolve_with_roots("/tmp", Some(FileRoot::Tmp), Some(&home), false)
                .unwrap()
                .as_str(),
            "/tmp"
        );
        assert_eq!(
            resolve_with_roots("cf-origin.pem", Some(FileRoot::Tmp), Some(&home), true)
                .unwrap()
                .as_str(),
            "/tmp/cf-origin.pem"
        );
        assert_eq!(
            resolve_with_roots("/home/dev/work", Some(FileRoot::Root), Some(&home), true)
                .unwrap()
                .as_str(),
            "/home/dev/work"
        );
        let denied = CommandError::new(Code::File).with("why", FileRefusal::Denied.code());
        assert_eq!(
            resolve_with_roots("../etc/passwd", Some(FileRoot::Tmp), Some(&home), false).unwrap_err(),
            CommandError::new(Code::FileName)
        );
        assert_eq!(
            resolve_with_roots("/etc/passwd", Some(FileRoot::Tmp), Some(&home), false).unwrap_err(),
            CommandError::new(Code::FileName)
        );
        assert_eq!(
            resolve_with_roots("/tmp2/evil", Some(FileRoot::Tmp), Some(&home), false).unwrap_err(),
            CommandError::new(Code::FileName)
        );

        // Mutating any protected root (/, /tmp, ~) must return File(why=denied) under Root AND None.
        for root in [Some(FileRoot::Root), None] {
            for protected in ["/", "/tmp", "/home/dev"] {
                assert_eq!(
                    resolve_with_roots(protected, root, Some(&home), true).unwrap_err(),
                    denied,
                    "mutating {protected} under {root:?} must be denied"
                );
                assert!(
                    resolve_with_roots(protected, root, Some(&home), false).is_ok(),
                    "reading {protected} under {root:?} must be allowed"
                );
            }
        }
        assert_eq!(
            resolve_with_roots("/tmp", Some(FileRoot::Tmp), Some(&home), true).unwrap_err(),
            denied
        );
        assert_eq!(
            resolve_with_roots("/home/dev", Some(FileRoot::Home), Some(&home), true).unwrap_err(),
            denied
        );
    }
}
