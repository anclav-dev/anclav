//! Where everything lives under the data directory.

use std::io;
use std::path::{Path, PathBuf};

use anclav_domain::{FolderGuard, ProfileId};
use thiserror::Error;

/// UNIX socket paths are limited to 104 bytes on macOS; run directories get short
/// names so `<run>/control.sock` always fits.
pub(crate) const RUN_NAME_HEX: usize = 12;
/// Where a guest image's files wait while they arrive under `images/`.
pub(crate) const IMAGE_DOWNLOADS: &str = ".download";
const HOME_ENV: &str = "ANCLAV_HOME";
const KNOWN_HOSTS: &str = "known_hosts";

/// Why a folder cannot be a project's.
#[derive(Debug, Error)]
pub enum ProjectFolderError {
    #[error("find {0}: {1}")]
    Missing(PathBuf, io::Error),
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    /// Inside Anclav's data, or holding it: the disks would sync into themselves.
    #[error("a project cannot be inside anclav's own data or hold it")]
    OverlapsData,
    #[error(transparent)]
    Forbidden(anclav_domain::ProjectError),
}

#[derive(Debug, Clone)]
pub struct Layout {
    home: PathBuf,
}

impl Layout {
    pub fn new(home: impl Into<PathBuf>) -> Self {
        Self { home: home.into() }
    }

    /// `ANCLAV_HOME`, else the platform's place for application data.
    pub fn from_env() -> Self {
        std::env::var_os(HOME_ENV).map_or_else(Self::platform_default, Self::new)
    }

    /// The platform's place for application data, where the data lives unless
    /// `ANCLAV_HOME` says otherwise.
    pub fn platform_default() -> Self {
        let user_home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        if cfg!(target_os = "macos") {
            Self::new(user_home.join("Library/Application Support/Anclav"))
        } else {
            if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
            {
                return Self::new(xdg.join("anclav"));
            }
            Self::new(user_home.join(".local/share/anclav"))
        }
    }

    /// Where no project folder may be (see [`FolderGuard`]): the person's home from
    /// the user database (or Windows home under `/mnt/` when running inside WSL2),
    /// this data directory, wherever `ANCLAV_HOME` put it, and the person's own
    /// folders as their system names them.
    pub fn folder_guard(&self) -> io::Result<FolderGuard> {
        let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
        let linux_home = canonical(&database_home()?);
        let mut extra_forbidden = Vec::new();
        let home = if let Some(win_home) = wsl_mnt_env_dir("ANCLAV_WIN_HOME_WSL") {
            let win_home = canonical(&win_home);
            extra_forbidden.push(linux_home);
            extra_forbidden.push(canonical(&win_home.join("AppData")));
            win_home
        } else {
            linux_home
        };
        if let Some(appdata) = wsl_mnt_env_dir("ANCLAV_WIN_APPDATA_WSL") {
            extra_forbidden.push(canonical(&appdata));
        }
        if let Some(local) = wsl_mnt_env_dir("ANCLAV_WIN_LOCALAPPDATA_WSL") {
            let local = canonical(&local);
            extra_forbidden.push(canonical(&local.join("anclav")));
            extra_forbidden.push(local);
        }
        let personal = crate::user_dirs::personal_folders(&home)
            .iter()
            .map(|p| canonical(p))
            .collect();
        Ok(FolderGuard {
            data_dir: canonical(&self.home),
            home,
            personal,
            extra_forbidden,
        })
    }

    /// The person's home for removing what Anclav put in it: from the user
    /// database (an empty or relative `HOME`, as under `env -i` or launchd,
    /// would name folders relative to wherever this runs). A test build takes
    /// an absolute `HOME`, so tests stay in a folder of their own.
    pub fn user_home() -> io::Result<PathBuf> {
        #[cfg(any(debug_assertions, feature = "test-hooks"))]
        if let Some(home) = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute())
        {
            return Ok(home);
        }
        database_home()
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Whether this is the platform's own data directory (not a test copy's).
    pub fn is_platform_default(&self) -> bool {
        let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
        canonical(&self.home) == canonical(Self::platform_default().home())
    }
    pub fn images(&self) -> PathBuf {
        self.home.join("images")
    }
    /// A downloaded image's files while they arrive (ADR 0027): under `images/`
    /// (kept out of backups), a dot name so it is never taken for an image.
    pub fn image_downloads(&self) -> PathBuf {
        self.images().join(IMAGE_DOWNLOADS)
    }
    /// The disks of the person's fonts for a Windows or macOS persona (ADR 0013).
    pub fn fonts(&self) -> PathBuf {
        self.home.join("fonts")
    }
    /// Locally downloaded Camoufox browser override disk and state.
    pub fn browser_override(&self) -> PathBuf {
        self.home.join("browser-override")
    }
    /// Host-side caches kept out of backups (`cache/`).
    pub fn cache(&self) -> PathBuf {
        self.home.join("cache")
    }
    /// Host-side SHA-256-verified harness binary cache (`cache/harnesses/`).
    pub fn harness_cache(&self) -> PathBuf {
        self.cache().join("harnesses")
    }
    pub fn profiles(&self) -> PathBuf {
        self.home.join("profiles")
    }
    pub fn profile(&self, id: &ProfileId) -> PathBuf {
        self.profiles().join(id.as_str())
    }
    /// Local encrypted sparsebundle container for an encrypted local profile.
    pub fn vault_bundle(&self, id: &ProfileId) -> PathBuf {
        self.profile(id).join(crate::local_crypt::VAULT_BUNDLE)
    }
    /// Mountpoint for an encrypted local profile's container while its VM runs (on
    /// macOS only that of a machine an older version started: see `local_crypt_place`).
    pub fn vault_mount(&self, id: &ProfileId) -> PathBuf {
        self.profile(id).join(crate::local_crypt::MOUNT_DIR)
    }
    /// APFS copy-on-write disk snapshots for a local profile (`<profile_dir>/snapshots`).
    pub fn snapshots(&self, id: &ProfileId) -> PathBuf {
        self.profile(id).join("snapshots")
    }
    /// The host keys ssh recorded of the profile's machine.
    pub fn known_hosts(&self, id: &ProfileId) -> PathBuf {
        self.profile(id).join(KNOWN_HOSTS)
    }
    /// The profiles' locks: outside their folders, so removing a folder never
    /// removes a lock another thread or process waits for.
    pub fn locks(&self) -> PathBuf {
        self.home.join("locks")
    }
    pub fn lock(&self, id: &ProfileId) -> PathBuf {
        self.locks().join(format!("{}.lock", id.as_str()))
    }
    /// Held while the machine of profile `id` starts (ids have no dots, so it
    /// never names another profile's lock).
    pub fn machine_lock(&self, id: &ProfileId) -> PathBuf {
        self.locks().join(format!("{}.machine.lock", id.as_str()))
    }
    /// Held while profile `id`'s events change, and while its folder goes.
    pub fn events_lock(&self, id: &ProfileId) -> PathBuf {
        self.locks().join(format!("{}.events.lock", id.as_str()))
    }
    /// Held by the session that made disposable profile `id`.
    pub fn lease(&self, id: &ProfileId) -> PathBuf {
        self.locks().join(format!("{}.session.lock", id.as_str()))
    }
    pub fn runs(&self) -> PathBuf {
        self.home.join("run")
    }
    /// The app's own log: failures beyond what the page says.
    pub fn app_log(&self) -> PathBuf {
        self.home.join("app.log")
    }
    /// The ssh `Host` entries for agent apps (Settings → SSH for agent apps).
    pub fn ssh_entries(&self) -> PathBuf {
        self.home.join("ssh_config")
    }
    /// The launcher other programs keep for the command line when this run's own
    /// path is gone when it ends (an `AppImage`'s mount): see `stable_cli`.
    pub fn cli_launcher(&self) -> PathBuf {
        self.home.join("cli")
    }
    /// The scripts (and greetings) the system's Terminal runs for «Open in Terminal».
    pub fn terminal_scripts(&self) -> PathBuf {
        self.home.join("terminal")
    }
    /// Locally staged browser session transfers waiting for review (mode 0700, 15-min TTL).
    pub fn pending_transfers(&self) -> PathBuf {
        self.home.join("pending-transfers")
    }

    /// Run directory of a profile's machine: a short stable name derived from the id.
    pub fn run(&self, id: &ProfileId) -> PathBuf {
        self.runs().join(short_name(id.as_str()))
    }

    /// Transient start-source marker (`ssh` or `cli`) inside a profile's run directory.
    pub fn start_source(&self, id: &ProfileId) -> PathBuf {
        self.run(id).join(crate::start_source::START_SOURCE_FILE)
    }

    /// A folder to bind as a project, as its real path (links resolved, each name
    /// as the disk spells it, so one folder reads alike however it was typed): it must
    /// exist, be a folder, neither lie inside the data directory nor hold it, and pass
    /// the general rule ([`FolderGuard`]: not the home or above, not in its hidden
    /// folders or `~/Library`).
    pub fn project_folder(&self, folder: &Path) -> Result<PathBuf, ProjectFolderError> {
        let real = folder
            .canonicalize()
            .map(|real| crate::disk_names::as_on_disk(&real))
            .map_err(|e| ProjectFolderError::Missing(folder.to_owned(), e))?;
        if !real.is_dir() {
            return Err(ProjectFolderError::NotAFolder(real));
        }
        let home = self.home.canonicalize().unwrap_or_else(|_| self.home.clone());
        if real.starts_with(&home) || home.starts_with(&real) {
            return Err(ProjectFolderError::OverlapsData);
        }
        // The home folder or above it, its hidden folders, ~/Library.
        let guard = self
            .folder_guard()
            .map_err(|e| ProjectFolderError::Missing(real.clone(), e))?;
        guard.check(&real).map_err(ProjectFolderError::Forbidden)?;
        Ok(real)
    }
}

/// Reads a validated WSL2 `DrvFs` directory path (`/mnt/<drive>/...`) from `var`.
fn wsl_mnt_env_dir(var: &str) -> Option<PathBuf> {
    let raw = std::env::var_os(var).filter(|v| !v.is_empty())?;
    if raw.to_string_lossy().contains('\0') {
        return None;
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let mut comps = path.components();
    if !matches!(comps.next(), Some(std::path::Component::RootDir)) {
        return None;
    }
    let mnt = comps.next()?.as_os_str().to_str()?;
    if !mnt.eq_ignore_ascii_case("mnt") {
        return None;
    }
    let drive = comps.next()?.as_os_str().to_str()?;
    if drive.len() != 1 || !drive.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    // Require at least one subdirectory under `/mnt/<drive>/`.
    comps.next()?;
    Some(path)
}

/// FNV-1a: stable across versions and platforms, unlike `DefaultHasher`.
/// This user's home in the user database; refused when it is not an absolute path.
fn database_home() -> io::Result<PathBuf> {
    let user = nix::unistd::User::from_uid(nix::unistd::Uid::current())
        .map_err(io::Error::other)?
        .ok_or_else(|| io::Error::other("this user has no entry in the user database"))?;
    if !user.dir.is_absolute() {
        return Err(io::Error::other(
            "this user's home in the user database is not an absolute path",
        ));
    }
    Ok(user.dir)
}

fn short_name(s: &str) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let hash = s
        .bytes()
        .fold(OFFSET, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME));
    format!("{hash:016x}")[..RUN_NAME_HEX].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_dirs_are_short_and_stable() {
        let l = Layout::new("/h");
        let id = ProfileId::try_from("a".repeat(32)).unwrap();
        let name = l.run(&id).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name.len(), RUN_NAME_HEX);
        assert_eq!(l.run(&id), l.run(&id));
        assert_ne!(l.run(&id), l.run(&ProfileId::try_from("b").unwrap()));
        assert_eq!(short_name("work"), short_name("work"));
    }

    #[test]
    fn a_project_folder_is_a_real_folder_apart_from_the_data() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let data = root.join("data");
        let code = root.join("code");
        std::fs::create_dir_all(data.join("inside")).unwrap();
        std::fs::create_dir_all(&code).unwrap();
        std::fs::write(code.join("file"), "").unwrap();
        let l = Layout::new(&data);
        assert_eq!(l.project_folder(&code.join("../code")).unwrap(), code);
        // Typed in another case on a volume that ignores it: the same folder,
        // spelled alike, so two projects cannot share it.
        let other = root.join("CODE");
        if other.exists() {
            assert_eq!(l.project_folder(&other).unwrap(), code);
        }
        for refused in [
            data.join("inside"),
            root.clone(),
            code.join("file"),
            root.join("none"),
        ] {
            assert!(l.project_folder(&refused).is_err(), "{}", refused.display());
        }
    }
}
