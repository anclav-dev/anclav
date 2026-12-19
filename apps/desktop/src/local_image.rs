//! Auto-detecting a ready local guest image for 1-click install (strictly
//! read-only on the source directory): checks `$ANCLAV_LOCAL_IMAGE`,
//! executable-relative `build/image` (requiring a `Cargo.toml` repo marker),
//! and legacy/alternate macOS data dirs
//! (`~/Library/Application Support/Enclave/images/<current>`). A folder found
//! by itself counts only when it and every folder it hangs from (the repo, the
//! images folder) are the person's alone: never a shared place such as `/tmp`. Importing uses
//! `FsImages::import_checked` (instant APFS clone copy) and NEVER modifies or
//! deletes the source. `import_image_from` only accepts paths that match a
//! discovered valid candidate.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anclav_app::MachineRuntime;
use anclav_store_fs::{FsImages, LocalImageInspect};
use serde::Serialize;
use tauri::AppHandle;

use crate::core::Core;
use crate::error::{Code, CommandError, CommandResult};
use crate::off_main;
use crate::profile_rows::Scope;
use crate::settings::{self, AppSettingsView};

const LOCAL_IMAGE_ENV: &str = "ANCLAV_LOCAL_IMAGE";
const MAX_EXE_ANCESTORS: usize = 6;
const LEGACY_IMAGES_SUBPATH: &str = "Library/Application Support/Enclave/images";
const DEFAULT_IMAGES_SUBPATH: &str = "Library/Application Support/Anclav/images";
const CURRENT_FILE: &str = "current";
const REPO_MARKER: &str = "Cargo.toml";

/// A discovered, compatible local guest image ready for 1-click APFS clone import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalImageView {
    /// Canonical filesystem path, validated again by `import_image_from`.
    pub path: String,
    /// Human-friendly display path (`~` substituted for `$HOME`).
    pub display_path: String,
    pub id: String,
    pub kernel: String,
    pub built: String,
    pub size_mib: u64,
    pub has_browser: bool,
}

#[derive(Debug, Clone)]
struct Candidate {
    canonical: PathBuf,
    info: LocalImageInspect,
}

fn read_current_subdir(images_dir: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(images_dir.join(CURRENT_FILE)).ok()?;
    let id = raw.trim();
    if !anclav_domain::is_image_id(id) {
        return None;
    }
    let base = fs::canonicalize(images_dir).ok()?;
    let target = fs::canonicalize(images_dir.join(id)).ok()?;
    if !target.starts_with(&base) {
        return None;
    }
    Some(target)
}

/// A folder to look in; for one found by itself, the folder from which down
/// all must be the person's alone (no other user can plant an image to offer).
struct Place {
    dir: PathBuf,
    trust_from: Option<PathBuf>,
}

fn raw_candidate_dirs(env_path: Option<&Path>, exe: Option<&Path>, home: Option<&Path>) -> Vec<Place> {
    let mut dirs = Vec::new();
    if let Some(p) = env_path.filter(|p| !p.as_os_str().is_empty()) {
        dirs.push(Place {
            dir: p.to_path_buf(),
            trust_from: None,
        });
    }
    if let Some(exe) = exe {
        for ancestor in exe.ancestors().skip(1).take(MAX_EXE_ANCESTORS) {
            let marker = ancestor.join(REPO_MARKER);
            if marker.is_file() && anclav_store_fs::only_ours(&marker) {
                dirs.push(Place {
                    dir: ancestor.join("build/image"),
                    trust_from: Some(ancestor.to_path_buf()),
                });
            }
        }
    }
    if let Some(home) = home {
        for subpath in [LEGACY_IMAGES_SUBPATH, DEFAULT_IMAGES_SUBPATH] {
            let images = home.join(subpath);
            if let Some(found) = read_current_subdir(&images) {
                dirs.push(Place {
                    dir: found,
                    trust_from: Some(images),
                });
            }
        }
    }
    dirs
}

/// Whether `canonical` lies under `root` and it and every folder above it are
/// the person's alone.
fn trusted(canonical: &Path, root: Option<&Path>) -> bool {
    let Some(root) = root else {
        return true;
    };
    fs::canonicalize(root).is_ok_and(|root| canonical.starts_with(root))
        && anclav_store_fs::only_ours_from_root(canonical)
}

/// Strictly read-only discovery of valid, compatible local guest image folders,
/// excluding anything inside `own_images`.
fn discover_in(
    own_images: &Path,
    expected_protocol: u32,
    env_path: Option<&Path>,
    exe: Option<&Path>,
    home: Option<&Path>,
) -> Vec<Candidate> {
    let own_canonical = fs::canonicalize(own_images).ok();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for place in raw_candidate_dirs(env_path, exe, home) {
        let Ok(canonical) = fs::canonicalize(&place.dir) else {
            continue;
        };
        if own_canonical
            .as_ref()
            .is_some_and(|own| canonical.starts_with(own))
        {
            continue;
        }
        if !trusted(&canonical, place.trust_from.as_deref()) || !seen.insert(canonical.clone()) {
            continue;
        }
        let Some(info) = FsImages::inspect_dir(&canonical) else {
            continue;
        };
        if info.manifest.guest_protocol != Some(expected_protocol) {
            continue;
        }
        found.push(Candidate { canonical, info });
    }
    found
}

fn discover_for_core(core: &Core) -> Vec<Candidate> {
    let env_path = std::env::var_os(LOCAL_IMAGE_ENV).map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    discover_in(
        &core.layout.images(),
        core.runtime.guest_protocol(),
        env_path.as_deref(),
        exe.as_deref(),
        home.as_deref(),
    )
}

fn display_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home
        && !home.as_os_str().is_empty()
        && let Ok(rest) = path.strip_prefix(home)
    {
        return if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~/{}", rest.display())
        };
    }
    path.display().to_string()
}

fn to_view(c: Candidate, home: Option<&Path>) -> LocalImageView {
    LocalImageView {
        display_path: display_path(&c.canonical, home),
        path: c.canonical.to_string_lossy().into_owned(),
        id: c.info.id,
        kernel: format!("Linux {}", c.info.manifest.kernel_release),
        built: c.info.manifest.built_at,
        size_mib: c.info.rootfs_bytes >> 20,
        has_browser: c.info.has_browser,
    }
}

/// Validates that `requested` matches one of the discovered valid local image
/// candidates so arbitrary filesystem paths are never accepted.
fn resolve_allowed<'a>(candidates: &'a [Candidate], requested: &Path) -> Option<&'a Candidate> {
    let canonical = fs::canonicalize(requested).ok()?;
    candidates.iter().find(|c| c.canonical == canonical)
}

#[tauri::command]
pub async fn find_local_image(app: AppHandle) -> CommandResult<Option<LocalImageView>> {
    off_main::run(app, |_, shared| {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        Ok(discover_for_core(&shared.core)
            .into_iter()
            .next()
            .map(|c| to_view(c, home.as_deref())))
    })
    .await
}

/// Imports a previously discovered local guest image via APFS clone copy without
/// touching the source directory. Refuses any path outside discovered candidates
/// and re-verifies the manifest id and guest protocol at import time.
#[tauri::command]
pub async fn import_image_from(app: AppHandle, path: String) -> CommandResult<AppSettingsView> {
    off_main::run(app, move |app, shared| {
        let candidates = discover_for_core(&shared.core);
        let Some(cand) = resolve_allowed(&candidates, Path::new(&path)) else {
            return Err(CommandError::new(Code::Missing).with("path", path));
        };
        shared.core.images.import_checked(
            &cand.canonical,
            &cand.info.id,
            shared.core.runtime.guest_protocol(),
        )?;
        crate::telemetry::note_milestone(&shared.core, "image_ready");
        crate::old_images::tidy(&shared.core);
        settings::prune_stale_browser_override(&shared.core);
        shared.machines.publish(app, &shared.core, &Scope::All);
        settings::view(&shared.core)
    })
    .await
}

#[cfg(test)]
#[path = "local_image_tests.rs"]
mod tests;
