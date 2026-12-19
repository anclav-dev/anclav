//! What the page was told of every profile: one row each (its summary and its
//! projects), kept so that a change in one machine reads that machine alone and
//! the page hears only what changed.

use std::collections::{BTreeMap, HashMap};

use anclav_app::{
    AppError, BaseImage, ImageCatalog, MachineState, ProfileStore, ProxyStore, RuntimeStatus, SinceBoot,
};
use anclav_domain::{
    Failure, Fault, Location, Profile, ProfileId, ProxyId, PublicExit, SavedProxy, ServerId,
};

use crate::core::Core;
use crate::error::CommandResult;
use crate::ports::{self, PortView};
use crate::project_views::{self, ProjectView};
use crate::views::{self, BrowserCap, Doing, ProfileState, ProfileSummary};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub summary: ProfileSummary,
    pub projects: Vec<ProjectView>,
    pub ports: Vec<PortView>,
    /// Why the machine failed, in the log's English: for `app.log`, never the page.
    pub failure: Option<String>,
    /// Whether this profile runs on this computer (`Location::Local`).
    pub local: bool,
}

/// Snapshot of shared metadata preloaded once per [`crate::machines::Machines::publish`]
/// pass so refreshing N profiles never re-reads `images/current` or `proxies.json` N times.
#[derive(Debug)]
pub struct PublishBatch {
    pub current_image: Option<BaseImage>,
    pub active_browser_override: Option<String>,
    proxies: Option<HashMap<ProxyId, SavedProxy>>,
    servers: Option<HashMap<ServerId, String>>,
}

impl PublishBatch {
    pub fn load(core: &Core) -> Self {
        let current_image = core.images.current().ok().flatten();
        let active_browser_override =
            anclav_app::active_browser_override_sha256(current_image.as_ref(), &core.images)
                .ok()
                .flatten();
        Self {
            current_image,
            active_browser_override,
            proxies: None,
            servers: None,
        }
    }

    pub fn server_name(&mut self, core: &Core, location: &Location) -> Option<String> {
        let sid = location.server()?;
        let map = self.servers.get_or_insert_with(|| {
            core.servers()
                .list()
                .unwrap_or_default()
                .into_iter()
                .map(|s| (s.id, s.name.to_string()))
                .collect()
        });
        map.get(sid).cloned()
    }

    pub fn saved_proxy(&mut self, core: &Core, exit: &PublicExit) -> Option<&SavedProxy> {
        let PublicExit::Saved { id } = exit else {
            return None;
        };
        let map = self.proxies.get_or_insert_with(|| {
            core.proxies
                .list()
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id.clone(), p))
                .collect()
        });
        map.get(id)
    }
}

/// Preloaded single-profile snapshot for [`crate::profiles::detail`] so status,
/// saved proxy, booted state, and current image are each read at most once.
pub struct DetailSnapshot {
    pub status: RuntimeStatus,
    pub saved_proxy: Option<SavedProxy>,
    pub changed: SinceBoot,
    pub image_older: bool,
    pub browser_cap: BrowserCap,
}

impl DetailSnapshot {
    pub fn load(core: &Core, profile: &Profile) -> CommandResult<Self> {
        let status = core
            .runtime
            .status_for(profile)
            .map_err(|e| AppError::at("machine status", e))?;
        Self::from_status(core, profile, status)
    }

    pub(crate) fn from_status(core: &Core, profile: &Profile, status: RuntimeStatus) -> CommandResult<Self> {
        let running = matches!(status, RuntimeStatus::Running { .. });
        let saved_proxy = match &profile.exit {
            PublicExit::Saved { id } if running => core
                .proxies
                .load(id)
                .map_err(|e| AppError::at("load saved proxy", e))?,
            PublicExit::Saved { id } => core.proxies.load(id).ok().flatten(),
            _ => None,
        };
        let booted = (running && !profile.is_direct_host())
            .then(|| {
                core.profiles
                    .state(&profile.id)
                    .map_err(|e| AppError::at("load machine state", e))
            })
            .transpose()?;
        let current_image = if booted.as_ref().and_then(|s| s.image.as_deref()).is_some() {
            core.images
                .current()
                .map_err(|e| AppError::at("read the current image", e))?
        } else {
            core.images.current().ok().flatten()
        };
        let active_override =
            anclav_app::active_browser_override_sha256(current_image.as_ref(), &core.images)
                .ok()
                .flatten();
        let changed = match &booted {
            Some(state) => {
                let exit = saved_proxy
                    .as_ref()
                    .map_or_else(|| profile.exit.clone(), SavedProxy::public_exit);
                SinceBoot::of_resolved(profile, &exit, &status, state)
                    .with_fonts(profile, state, &core.disks)?
                    .with_browser_override(profile, state, active_override.as_deref())
            }
            None => SinceBoot::default(),
        };
        let image_older = image_older(booted.as_ref(), current_image.as_ref()) || changed.browser_override;
        let browser_cap = core
            .browser()
            .capability_with(profile, &status, booted.as_ref(), current_image.as_ref())
            .into();
        Ok(Self {
            status,
            saved_proxy,
            changed,
            image_older,
            browser_cap,
        })
    }
}

/// Whether a running machine's booted image differs from the current image.
pub fn image_older(booted: Option<&MachineState>, current: Option<&BaseImage>) -> bool {
    booted
        .and_then(|st| st.image.as_deref())
        .is_some_and(|b| current.is_some_and(|c| c.id != b))
}

/// Whether a running local machine with the browser component enabled booted
/// without the currently active Camoufox override (or with a different one).
pub fn browser_override_stale(
    profile: &Profile,
    booted: Option<&MachineState>,
    active_override: Option<&str>,
) -> bool {
    profile.location.is_local()
        && profile.has_browser()
        && booted.is_some_and(|st| st.browser_override.as_deref() != active_override)
}

/// Builds a [`Row`] from a profile's status (falling back to a failed row when
/// unreadable).
pub fn row_of(profile: &Profile, status: Result<RuntimeStatus, AppError>, doing: Option<Doing>) -> Row {
    let status = status.unwrap_or_else(|e| {
        eprintln!("anclav: the state of {} cannot be read: {e}", profile.id);
        RuntimeStatus::Stopped {
            last: None,
            applied_revision: None,
            error: Some(Failure::new(Fault::Unreadable, e.to_string())),
            idle: false,
        }
    });
    let (RuntimeStatus::Running { error, .. } | RuntimeStatus::Stopped { error, .. }) = &status;
    Row {
        summary: views::summary(profile, &status, doing),
        projects: project_views::projects(profile, &status),
        ports: ports::views(profile, &status),
        failure: error.as_ref().map(|f| f.detail.clone()),
        local: profile.location.is_local(),
    }
}

/// Whether a machine started, stopped or changed its state between two lists
/// (a profile made or removed included).
pub fn machines_moved(before: &[ProfileSummary], now: &[ProfileSummary]) -> bool {
    let states = |list: &[ProfileSummary]| list.iter().map(|p| (p.id.clone(), p.state)).collect::<Vec<_>>();
    states(before) != states(now)
}

/// Which rows to read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Every profile, and profiles made or removed.
    All,
    /// These profiles (one that is gone leaves the list).
    Only(Vec<String>),
}

impl Scope {
    pub fn one(id: impl Into<String>) -> Self {
        Self::Only(vec![id.into()])
    }
}

/// What the page must hear after a refresh.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct News {
    /// The whole list, when any summary in it changed.
    pub profiles: Option<Vec<ProfileSummary>>,
    /// Profiles whose projects changed, with their list.
    pub projects: Vec<(String, Vec<ProjectView>)>,
    /// Profiles whose listening/forwarded/pinned ports changed.
    pub ports: Vec<(String, Vec<PortView>)>,
}

#[derive(Debug, Default)]
pub struct Rows {
    /// By profile id, in the order the page lists them. `None` until the
    /// first refresh of every profile.
    told: Option<BTreeMap<String, Row>>,
}

impl Rows {
    /// Whether the first full listing has populated the cache.
    pub fn initialized(&self) -> bool {
        self.told.is_some()
    }

    /// Reads again what `scope` names (every profile the first time): `all`
    /// lists every profile's row (`None`: the list cannot be read, nothing
    /// changes), `one` a profile's (`None`: it is gone).
    pub fn refresh(
        &mut self,
        scope: &Scope,
        all: impl FnOnce() -> Option<Vec<(String, Row)>>,
        mut one: impl FnMut(&str) -> Option<Row>,
    ) -> News {
        let mut news = News::default();
        let listed;
        if let (Scope::Only(ids), Some(told)) = (scope, self.told.as_mut()) {
            let mut changed = false;
            for id in ids {
                let fresh = one(id);
                let old = told.get(id);
                changed |= old.map(|r| &r.summary) != fresh.as_ref().map(|r| &r.summary);
                if let Some(row) = &fresh
                    && old.map(|r| &r.projects) != Some(&row.projects)
                {
                    news.projects.push((id.clone(), row.projects.clone()));
                }
                if let Some(row) = &fresh
                    && old.map(|r| &r.ports) != Some(&row.ports)
                {
                    news.ports.push((id.clone(), row.ports.clone()));
                }
                match fresh {
                    Some(row) => told.insert(id.clone(), row),
                    None => told.remove(id),
                };
            }
            listed = changed;
        } else {
            let Some(all) = all() else {
                return news;
            };
            let fresh: BTreeMap<String, Row> = all.into_iter().collect();
            let old = self.told.as_ref();
            listed = old.map(summaries).as_ref() != Some(&summaries(&fresh));
            news.projects = fresh
                .iter()
                .filter(|(id, row)| old.and_then(|o| o.get(*id)).map(|r| &r.projects) != Some(&row.projects))
                .map(|(id, row)| (id.clone(), row.projects.clone()))
                .collect();
            news.ports = fresh
                .iter()
                .filter(|(id, row)| old.and_then(|o| o.get(*id)).map(|r| &r.ports) != Some(&row.ports))
                .map(|(id, row)| (id.clone(), row.ports.clone()))
                .collect();
            self.told = Some(fresh);
        }
        if listed {
            news.profiles = Some(self.list());
        }
        news
    }

    /// Whether the profile's browser runs, as the page was last told.
    pub fn browser_runs(&self, id: &str) -> bool {
        self.told
            .as_ref()
            .and_then(|told| told.get(id))
            .is_some_and(|row| row.summary.browser.run.is_some())
    }

    /// The list as the page was last told it.
    pub fn list(&self) -> Vec<ProfileSummary> {
        self.told.as_ref().map(summaries).unwrap_or_default()
    }

    /// Non-stopped local profile ids from the cache; `None` before the first full listing.
    pub fn running_local_ids(&self) -> Option<Vec<ProfileId>> {
        let told = self.told.as_ref()?;
        Some(
            told.iter()
                .filter(|(_, row)| row.local && row.summary.state != ProfileState::Stopped)
                .filter_map(|(id, _)| ProfileId::try_from(id.as_str()).ok())
                .collect(),
        )
    }

    /// Non-stopped local profile `(id, name)` pairs from the cache; `None` before the first full listing.
    pub fn running_local_profiles(&self) -> Option<Vec<(ProfileId, String)>> {
        let told = self.told.as_ref()?;
        Some(
            told.iter()
                .filter(|(_, row)| row.local && row.summary.state != ProfileState::Stopped)
                .filter_map(|(id, row)| {
                    ProfileId::try_from(id.as_str())
                        .ok()
                        .map(|pid| (pid, row.summary.name.clone()))
                })
                .collect(),
        )
    }

    /// Server profile ids whose machine is not stopped, from the cache; `None`
    /// before the first full listing.
    pub fn live_server_ids(&self) -> Option<Vec<ProfileId>> {
        let told = self.told.as_ref()?;
        Some(
            told.iter()
                .filter(|(_, row)| !row.local && row.summary.state != ProfileState::Stopped)
                .filter_map(|(id, _)| ProfileId::try_from(id.as_str()).ok())
                .collect(),
        )
    }

    /// Server profile ids currently known in the cache.
    pub fn server_ids(&self) -> Vec<ProfileId> {
        self.told
            .as_ref()
            .into_iter()
            .flat_map(|told| told.iter())
            .filter(|(_, row)| !row.local)
            .filter_map(|(id, _)| ProfileId::try_from(id.as_str()).ok())
            .collect()
    }
}

fn summaries(rows: &BTreeMap<String, Row>) -> Vec<ProfileSummary> {
    rows.values().map(|r| r.summary.clone()).collect()
}

#[cfg(test)]
#[path = "profile_rows_tests.rs"]
mod tests;
