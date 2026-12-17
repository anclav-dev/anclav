//! The zero-build browser session-transfer extension staged for the app bundle
//! (`Contents/Resources/extensions/session-transfer`): an allowlist of its files, its
//! `_locales` catalogs and asset folders, and the ready-to-load `firefox/` copy.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use super::{
    EXTENSION_ASSETS, EXTENSION_FILES, EXTENSION_FIREFOX_DIR, EXTENSION_FIREFOX_FILES, EXTENSION_LOCALE_FILE,
    EXTENSION_LOCALES, EXTENSION_LOCALES_DIR, EXTENSION_SUBPATH, require_regular_dir, require_regular_file,
};

fn validate_extension_tree(dir: &Path, files: &[&str]) -> Result<()> {
    require_regular_dir(dir)?;
    for name in files {
        require_regular_file(&dir.join(name))?;
    }
    let locales = dir.join(EXTENSION_LOCALES_DIR);
    require_regular_dir(&locales)?;
    for lang in EXTENSION_LOCALES {
        let lang_dir = locales.join(lang);
        require_regular_dir(&lang_dir)?;
        require_regular_file(&lang_dir.join(EXTENSION_LOCALE_FILE))?;
    }
    for (sub, names) in EXTENSION_ASSETS {
        let assets = dir.join(sub);
        require_regular_dir(&assets)?;
        for name in names {
            require_regular_file(&assets.join(name))?;
        }
    }
    Ok(())
}

fn copy_extension_tree(src: &Path, dst: &Path, files: &[&str]) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("create {}", dst.display()))?;
    for name in files {
        let from = src.join(name);
        fs::copy(&from, dst.join(name)).with_context(|| format!("copy {}", from.display()))?;
    }
    let locales_src = src.join(EXTENSION_LOCALES_DIR);
    let locales_dst = dst.join(EXTENSION_LOCALES_DIR);
    for lang in EXTENSION_LOCALES {
        let from = locales_src.join(lang).join(EXTENSION_LOCALE_FILE);
        let to_dir = locales_dst.join(lang);
        fs::create_dir_all(&to_dir).with_context(|| format!("create {}", to_dir.display()))?;
        fs::copy(&from, to_dir.join(EXTENSION_LOCALE_FILE))
            .with_context(|| format!("copy {}", from.display()))?;
    }
    for (sub, names) in EXTENSION_ASSETS {
        let to_dir = dst.join(sub);
        fs::create_dir_all(&to_dir).with_context(|| format!("create {}", to_dir.display()))?;
        for name in names {
            let from = src.join(sub).join(name);
            fs::copy(&from, to_dir.join(name)).with_context(|| format!("copy {}", from.display()))?;
        }
    }
    Ok(())
}

/// Copies the zero-build browser session-transfer extension files (including the
/// ready-to-load `firefox/` subfolder) and locale catalogs into
/// `build/app/extensions/session-transfer`, replacing any stale directory so no
/// stray or test files enter the release bundle. Rejects symlinked source or
/// stage paths.
pub(super) fn stage_extension(root: &Path, stage: &Path) -> Result<()> {
    if let Ok(meta) = fs::symlink_metadata(stage)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", stage.display());
    }
    let src = root.join(EXTENSION_SUBPATH);
    validate_extension_tree(&src, &EXTENSION_FILES)?;
    let firefox_src = src.join(EXTENSION_FIREFOX_DIR);
    validate_extension_tree(&firefox_src, &EXTENSION_FIREFOX_FILES)?;
    let dst = stage.join(EXTENSION_SUBPATH);
    if let Some(parent) = dst.parent()
        && let Ok(meta) = fs::symlink_metadata(parent)
        && !meta.file_type().is_dir()
    {
        bail!("{} must be a regular directory (not a symlink)", parent.display());
    }
    if let Ok(meta) = fs::symlink_metadata(&dst) {
        if meta.file_type().is_dir() {
            fs::remove_dir_all(&dst).with_context(|| format!("remove stale {}", dst.display()))?;
        } else {
            fs::remove_file(&dst).with_context(|| format!("remove stale {}", dst.display()))?;
        }
    }
    copy_extension_tree(&src, &dst, &EXTENSION_FILES)?;
    copy_extension_tree(
        &firefox_src,
        &dst.join(EXTENSION_FIREFOX_DIR),
        &EXTENSION_FIREFOX_FILES,
    )?;
    Ok(())
}
