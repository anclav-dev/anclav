//! What a Direct VPS profile leaves in the server user's home (ADR 0032): the
//! profile runs as that user, so its browser's data (cookies, saved logins,
//! history, add-ons) and the harnesses' sign-ins live there, not in anclav's
//! per-profile folder. Forgetting the profile removes them with it; a new
//! profile on that user never starts in a deleted one's sessions.
//!
//! The harnesses' programs anclav installed go too. The browser's program
//! (`~/.local/share/anclav/browser`) stays: it holds nothing of a profile.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use anclav_domain::{BROWSER_ADDONS_DIR, BROWSER_DATA_DIR, Harness, TAB_SLEEPER_REL_DIR};
use anyhow::{Context, Result, bail};

use crate::machine::{Places, Units, direct_unit, is_running};

/// The browser's folders of the Direct VPS profile in the home.
const BROWSER_DIRS: [&str; 3] = [BROWSER_DATA_DIR, BROWSER_ADDONS_DIR, TAB_SLEEPER_REL_DIR];
/// Where anclav installs harnesses in the home, and where their commands are linked.
const HARNESSES_DIR: &str = anclav_domain::DIRECT_HARNESS_DIR;
const LEGACY_HARNESSES_DIR: &str = anclav_domain::LEGACY_DIRECT_HARNESS_DIR;
const BIN_DIR: &str = ".local/bin";
const SYSTEM_BIN_DIR: &str = "/usr/local/bin";
/// `OpenCode`'s sign-in file before it kept them in its database.
const OPENCODE_OLD_SIGN_IN: &str = ".local/share/opencode/auth.json";
/// The most of a sign-in file overwritten before it goes.
const OVERWRITE_MAX: u64 = 1 << 20;

/// Removes what a `DirectHost` profile made: anclav's service state
/// (`<data>/profiles/<id>`, `<run>/<id>`, `~/.config/env-bridge/env-<id>.sh`) and
/// what it left in the home (`direct_forget`: its browser's data, the
/// harnesses and their sign-ins); never `~` itself, `~/work` or `~/.ssh`.
pub fn forget_direct(places: &Places, id: &str, units: &impl Units, home: Option<&Path>) -> Result<()> {
    let direct_name = direct_unit(id);
    if is_running(&units.state(&direct_name)?) {
        bail!("the machine is running");
    }
    for dir in [places.profile(id), places.run(id)] {
        match fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    if let Some(home) = home {
        crate::direct_tools::cleanup_direct_tools(home, &places.run(id));
        crate::direct_mcp_wiring::remove_direct_mcp_wiring(home);
        let _ = crate::direct_endpoints::sync_direct_endpoints(home, &[]);
        forget_home(home)?;
        crate::direct_env::cleanup_env_file(home, id);
    }
    Ok(())
}

/// Removes from `home` what the Direct VPS profile made there: its browser's
/// data, the harnesses anclav installed, and the harnesses' sign-ins (their
/// token files, overwritten first; a link goes, never what it leads to).
pub fn forget_home(home: &Path) -> Result<()> {
    forget_home_with_system_bin(home, Path::new(SYSTEM_BIN_DIR))
}

pub(crate) fn forget_home_with_system_bin(home: &Path, system_bin: &Path) -> Result<()> {
    for dir in BROWSER_DIRS {
        remove_tree(&home.join(dir))?;
    }
    for dir in [HARNESSES_DIR, LEGACY_HARNESSES_DIR] {
        let harnesses = home.join(dir);
        unlink_commands(&home.join(BIN_DIR), &harnesses);
        unlink_commands(system_bin, &harnesses);
        remove_tree(&harnesses)?;
    }
    if let Some(legacy_parent) = home.join(LEGACY_HARNESSES_DIR).parent() {
        let _ = fs::remove_dir(legacy_parent);
    }
    for file in sign_ins(home) {
        forget_file(&file).with_context(|| format!("sign out: remove {}", file.display()))?;
    }
    Ok(())
}

/// Before profile `id`'s first start on this server user: a deleted
/// profile's browser data is removed (the person deleted that profile); with
/// another profile's folder there the data may be that profile's, and the
/// start is refused. A harness sign-in already there is refused as well: it is
/// an earlier profile's or the person's own, and either way the new profile
/// would start signed in to that account.
pub fn check_new(places: &Places, id: &str, home: &Path) -> Result<()> {
    let browser = home.join(BROWSER_DATA_DIR);
    if fs::symlink_metadata(&browser).is_ok() {
        if let Some(other) = other_profile(places, id)? {
            bail!(
                "this server user's home holds the browser data of profile {other} \
                 (~/{BROWSER_DATA_DIR}); a new profile here would open it. Delete that profile \
                 first, or use another server user"
            );
        }
        for dir in BROWSER_DIRS {
            remove_tree(&home.join(dir))?;
        }
    }
    let signed_in: Vec<String> = sign_ins(home)
        .into_iter()
        .filter(|f| fs::symlink_metadata(f).is_ok())
        .filter_map(|f| f.strip_prefix(home).ok().map(|p| format!("~/{}", p.display())))
        .collect();
    if !signed_in.is_empty() {
        bail!(
            "this server user is signed in to harness accounts ({}), from an earlier profile or \
             its own use; a new profile here would start signed in to them. Sign them out on the \
             server or remove those files, then start again",
            signed_in.join(", ")
        );
    }
    Ok(())
}

/// The harnesses' sign-in files under `home`, from the catalog.
fn sign_ins(home: &Path) -> Vec<PathBuf> {
    Harness::ALL
        .iter()
        .flat_map(|h| h.sign_in().files())
        .chain([OPENCODE_OLD_SIGN_IN])
        .map(|token| home.join(token))
        .collect()
}

/// Another profile's folder in this server part's data, if any.
fn other_profile(places: &Places, id: &str) -> Result<Option<String>> {
    let all = places.data.join("profiles");
    let entries = match fs::read_dir(&all) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("read {}", all.display())),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type()?.is_dir() && name.as_str() != id {
            return Ok(Some(name.trim_end_matches(".crypt").to_owned()));
        }
    }
    Ok(None)
}

/// Removes `path` whole: a folder with what it holds, a link as a link.
fn remove_tree(path: &Path) -> Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match removed {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Removes the links in `bin` that lead into `harnesses`.
fn unlink_commands(bin: &Path, harnesses: &Path) {
    let Ok(entries) = fs::read_dir(bin) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink())
            && fs::read_link(&path).is_ok_and(|target| target.starts_with(harnesses))
        {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Zeros over a sign-in file's bytes, then the file goes; a link goes, never
/// what it leads to; a missing one is done already.
fn forget_file(path: &Path) -> std::io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        return Ok(());
    }
    if meta.is_file() {
        let mut file = OpenOptions::new().write(true).open(path)?;
        let len = usize::try_from(meta.len().min(OVERWRITE_MAX)).unwrap_or(0);
        file.write_all(&vec![0u8; len])?;
        file.sync_all()?;
    }
    fs::remove_file(path)
}

#[cfg(test)]
#[path = "direct_forget_tests.rs"]
mod tests;
