//! Whether the profile's exit lets its agents through (ADR 0022): checked
//! after an exit is saved, after a machine starts and on the person's ask. The
//! last outcome per profile stays in this process's memory, never on disk; a
//! check that runs is sent to the page as it ends (`EXIT_REACH_EVENT`).

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anclav_domain::{ExitReach, HostReach, NeededBy, ProfileId};
use serde::Serialize;
use tauri::{Emitter, Manager};
use crate::AppHandle;

use crate::Shared;
use crate::error::{CommandError, CommandResult};
use crate::off_main;

/// A check ended (or began): `{ id, reach }`.
pub const EXIT_REACH_EVENT: &str = "exit-reach";

/// The last check of each profile, by id.
#[derive(Debug, Default)]
pub struct Reaches(Mutex<HashMap<String, ReachView>>);

impl Reaches {
    fn get(&self, id: &str) -> Option<ReachView> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    /// The hosts the profile's last check found its exit refusing.
    pub fn refused(&self, id: &str) -> BTreeSet<String> {
        self.get(id)
            .map(|v| {
                v.hosts
                    .into_iter()
                    .filter(|h| h.outcome == "refused")
                    .map(|h| h.host)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn set(&self, id: &str, view: ReachView) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned(), view);
    }
}

/// What the page shows: `state` is `checking`, `checked` (with `hosts`),
/// `noExit`, `tunnel`, `elsewhere` or `failed` (with `error`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReachView {
    pub state: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<HostView>,
    /// When it was checked, in seconds since the Unix epoch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CommandError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostView {
    pub host: String,
    pub port: u16,
    /// `open`, `refused`, `unreachable`, `timedOut`, `notResolved`, `exitDown`.
    pub outcome: &'static str,
    /// The network's code when the exit is down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The proxy's own answer, in the log's English; for «Copy details».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The harnesses (ids) and endpoints (names) that need it.
    pub harnesses: Vec<&'static str>,
    pub endpoints: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct Ended<'a> {
    id: &'a str,
    reach: &'a ReachView,
}

const CHECKING: ReachView = ReachView {
    state: "checking",
    hosts: Vec::new(),
    at: None,
    error: None,
};

fn view(found: Result<ExitReach, CommandError>) -> ReachView {
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs_f64());
    let (state, hosts, error) = match found {
        Ok(ExitReach::Checked(hosts)) => ("checked", hosts.iter().map(host_view).collect(), None),
        Ok(ExitReach::NoExit) => ("noExit", Vec::new(), None),
        Ok(ExitReach::Tunnel) => ("tunnel", Vec::new(), None),
        Ok(ExitReach::Tor) => ("tor", Vec::new(), None),
        Ok(ExitReach::Elsewhere) => ("elsewhere", Vec::new(), None),
        Err(e) => ("failed", Vec::new(), Some(e)),
    };
    ReachView {
        state,
        hosts,
        at,
        error,
    }
}

pub(crate) fn host_view(h: &HostReach) -> HostView {
    let by = &h.needed.by;
    HostView {
        host: h.needed.host.clone(),
        port: h.needed.port,
        outcome: h.reached.outcome.code(),
        why: h.reached.why.clone(),
        detail: h.reached.detail.as_deref().map(anclav_domain::redact),
        harnesses: by
            .iter()
            .filter_map(|b| match b {
                NeededBy::Harness(h) => Some(h.id()),
                NeededBy::Endpoint(_) => None,
            })
            .collect(),
        endpoints: by
            .iter()
            .filter_map(|b| match b {
                NeededBy::Endpoint(e) => Some(e.as_str().to_owned()),
                NeededBy::Harness(_) => None,
            })
            .collect(),
    }
}

/// Checks now, keeps the outcome and tells the page; on the caller's thread.
fn check(app: &AppHandle, shared: &Shared, id: &ProfileId) -> ReachView {
    let reaches = &shared.reaches;
    let tell = |view: &ReachView| {
        let _ = app.emit_to(
            crate::window::MAIN,
            EXIT_REACH_EVENT,
            Ended {
                id: id.as_str(),
                reach: view,
            },
        );
    };
    reaches.set(id.as_str(), CHECKING);
    tell(&CHECKING);
    let found = view(shared.core.check_reach(id).map_err(CommandError::from));
    reaches.set(id.as_str(), found.clone());
    tell(&found);
    if found.state == "checked" {
        let open = found.hosts.iter().filter(|h| h.outcome == "open").count();
        crate::events::reach(app, &shared.core, id, found.hosts.len(), open);
    }
    found
}

/// Checks on a thread of its own: after a save or a start, which do not wait for it.
pub fn refresh(app: &AppHandle, id: &ProfileId) {
    let (app, id) = (app.clone(), id.clone());
    let _ = std::thread::Builder::new()
        .name("exit-reach".into())
        .spawn(move || check(&app, &app.state::<Shared>(), &id));
}

/// The last check (`again`: a new one, waited for); none before the first.
#[tauri::command]
pub async fn exit_reach(app: AppHandle, id: String, again: bool) -> CommandResult<Option<ReachView>> {
    off_main::run(app, move |app, shared| {
        let id = crate::views::profile_id(&id)?;
        Ok(if again {
            Some(check(app, shared, &id))
        } else {
            shared.reaches.get(id.as_str())
        })
    })
    .await
}
