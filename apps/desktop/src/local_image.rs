//! Auto-detecting a ready local guest image for 1-click install (strictly
//! read-only on the source directory): checks `$ANCLAV_LOCAL_IMAGE`,
//! executable-relative `build/image` (requiring a `Cargo.toml` repo marker),
//! and legacy/alternate macOS data dirs
//! (`~/Library/Application Support/Enclave/images/<current>`). Importing uses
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

fn raw_candidate_dirs(env_path: Option<&Path>, exe: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = env_path.filter(|p| !p.as_os_str().is_empty()) {
        dirs.push(p.to_path_buf());
    }
    if let Some(exe) = exe {
        for ancestor in exe.ancestors().skip(1).take(MAX_EXE_ANCESTORS) {
            if ancestor.join(REPO_MARKER).is_file() {
                dirs.push(ancestor.join("build/image"));
            }
        }
    }
    if let Some(home) = home {
        for subpath in [LEGACY_IMAGES_SUBPATH, DEFAULT_IMAGES_SUBPATH] {
            if let Some(found) = read_current_subdir(&home.join(subpath)) {
                dirs.push(found);
            }
        }
    }
    dirs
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
    for dir in raw_candidate_dirs(env_path, exe, home) {
        let Ok(canonical) = fs::canonicalize(&dir) else {
            continue;
        };
        if own_canonical
            .as_ref()
            .is_some_and(|own| canonical.starts_with(own))
        {
            continue;
        }
        if !seen.insert(canonical.clone()) {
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
        crate::old_images::tidy(&shared.core);
        settings::prune_stale_browser_override(&shared.core);
        shared.machines.publish(app, &shared.core, &Scope::All);
        settings::view(&shared.core)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use anclav_domain::{IMAGE_BROWSER_LAYER, IMAGE_FILES, IMAGE_MANIFEST};
    use anclav_store_fs::{ImageManifest, Layout};

    fn write_image(dir: &Path, protocol: Option<u32>, with_browser: bool) {
        fs::create_dir_all(dir).unwrap();
        for f in IMAGE_FILES {
            fs::write(dir.join(f), format!("data:{f}")).unwrap();
        }
        if with_browser {
            fs::write(dir.join(IMAGE_BROWSER_LAYER), "browser").unwrap();
        }
        let manifest = ImageManifest {
            os: "Debian".into(),
            kernel_release: "6.12.48".into(),
            kernel_format: "raw".into(),
            root_partition: 1,
            base_fs_uuid: "u1".into(),
            base_part_uuid: "u2".into(),
            built_at: "2026-12-12T03:00:00Z".into(),
            packages: 10,
            guest_protocol: protocol,
            browser_version: None,
        };
        fs::write(dir.join(IMAGE_MANIFEST), serde_json::to_vec(&manifest).unwrap()).unwrap();
    }

    #[test]
    fn discovers_env_repo_and_legacy_candidates_and_requires_repo_marker() {
        let root = tempfile::tempdir().unwrap();
        let own_home = root.path().join("own");
        let own_images = own_home.join("images");
        write_image(&own_images.join("cur"), Some(7), true);

        let fake_home = root.path().join("home");
        let legacy_root = fake_home.join(LEGACY_IMAGES_SUBPATH);
        let legacy_img = legacy_root.join("debian-13-20261212t030000z");
        write_image(&legacy_img, Some(7), true);
        fs::write(legacy_root.join(CURRENT_FILE), "debian-13-20261212t030000z\n").unwrap();

        // A non-repo directory (e.g. ~/Downloads/build/image) without Cargo.toml is ignored.
        let downloads = root.path().join("Downloads");
        let app_exe = downloads.join("anclav.app/Contents/MacOS/anclav-desktop");
        fs::create_dir_all(app_exe.parent().unwrap()).unwrap();
        fs::write(&app_exe, "bin").unwrap();
        write_image(&downloads.join("build/image"), Some(7), false);
        let from_downloads = discover_in(&own_images, 7, None, Some(&app_exe), None);
        assert!(from_downloads.is_empty(), "non-repo ancestor must not be probed");

        // A real repo with Cargo.toml IS probed for build/image.
        let repo = root.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join(REPO_MARKER), "[workspace]\n").unwrap();
        let exe = repo.join("target/debug/anclav-desktop");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "bin").unwrap();
        let repo_img = repo.join("build/image");
        write_image(&repo_img, Some(7), false);

        // Wrong protocol candidate in env is ignored; falls through to repo build/image and legacy.
        let wrong_proto = root.path().join("wrong-proto");
        write_image(&wrong_proto, Some(6), false);

        let found = discover_in(&own_images, 7, Some(&wrong_proto), Some(&exe), Some(&fake_home));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].canonical, fs::canonicalize(&repo_img).unwrap());
        assert!(!found[0].info.has_browser);
        assert_eq!(found[1].canonical, fs::canonicalize(&legacy_img).unwrap());
        assert!(found[1].info.has_browser);

        // Passing own_images via env is excluded.
        let own_only = discover_in(&own_images, 7, Some(&own_images.join("cur")), None, None);
        assert!(own_only.is_empty());
    }

    #[test]
    fn symlink_escape_and_invalid_image_ids_are_rejected_and_display_path_is_component_safe() {
        let root = tempfile::tempdir().unwrap();
        let fake_home = root.path().join("home");
        let legacy_root = fake_home.join(LEGACY_IMAGES_SUBPATH);
        let outside = root.path().join("outside");
        write_image(&outside, Some(7), true);
        fs::create_dir_all(&legacy_root).unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, legacy_root.join("debian-13-20261212t030000z")).unwrap();
            fs::write(legacy_root.join(CURRENT_FILE), "debian-13-20261212t030000z").unwrap();
            assert!(
                read_current_subdir(&legacy_root).is_none(),
                "symlink escape refused"
            );
        }

        for bad in ["../outside", "UPPER", ".hidden", "a/b", ""] {
            fs::write(legacy_root.join(CURRENT_FILE), bad).unwrap();
            assert!(read_current_subdir(&legacy_root).is_none(), "{bad:?}");
        }

        // Path-component prefix check: /Users/al must not corrupt /Users/alice/foo.
        let home = Path::new("/Users/al");
        assert_eq!(
            display_path(Path::new("/Users/alice/foo"), Some(home)),
            "/Users/alice/foo"
        );
        assert_eq!(display_path(Path::new("/Users/al/foo"), Some(home)), "~/foo");
        assert_eq!(display_path(Path::new("/Users/al"), Some(home)), "~");
    }

    #[test]
    fn resolve_allowed_rejects_arbitrary_paths_and_import_checked_preserves_source() {
        let root = tempfile::tempdir().unwrap();
        let own_home = root.path().join("own");
        let source = root.path().join("src-image");
        let unapproved = root.path().join("other-image");
        write_image(&source, Some(7), true);
        write_image(&unapproved, Some(7), true);

        let candidates = discover_in(&own_home.join("images"), 7, Some(&source), None, None);
        assert!(resolve_allowed(&candidates, &unapproved).is_none());
        let cand = resolve_allowed(&candidates, &source).expect("discovered candidate allowed");

        let images = FsImages::new(Layout::new(&own_home));
        let imported_id = images.import_checked(&cand.canonical, &cand.info.id, 7).unwrap();
        assert_eq!(imported_id, "debian-13-20261212t030000z");
        for f in IMAGE_FILES {
            assert_eq!(fs::read_to_string(source.join(f)).unwrap(), format!("data:{f}"));
        }
    }
}
