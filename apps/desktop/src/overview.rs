//! The Overview across all profiles: what each machine did day by day (ADR
//! 0020), what it needs (a harness update), whether
//! its last privacy check found this computer, and what the profiles and
//! images take on the disk. The page asks while it shows the Overview, again
//! when the profiles change; nothing here runs on its own.

use std::collections::BTreeMap;

use anclav_app::{ActivityLog, AppError, RuntimeStatus};
use anclav_domain::{Activity, DayNumber, Harness, Profile, Refuser};
use serde::Serialize;
use tauri::AppHandle;

use crate::Shared;
use crate::error::CommandResult;
use crate::off_main;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewView {
    pub profiles: Vec<GlanceView>,
    pub disk: DiskView,
}

/// What the profiles' disks and the kept images really take on this computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskView {
    pub profiles: u64,
    pub images: u64,
}

/// One profile at a glance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlanceView {
    pub id: String,
    /// The days from the one asked for on, oldest first; a day without a
    /// record had nothing.
    pub days: Vec<DayView>,
    /// In use since then (seconds since the Unix epoch), while its machine runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy_since: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
    /// What refused over those days, the most first.
    pub blocked_by: Vec<RefusedView>,
    /// The installed harnesses.
    pub harnesses: Vec<HarnessTag>,
    /// Installed harnesses the catalog has a newer version of.
    pub updates: usize,
    /// A privacy check ran since its machine started.
    pub checked: bool,
    /// Its last privacy check found this computer.
    pub leak: bool,
    /// Actual disk bytes used by this profile's machine on this computer, if available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayView {
    /// Days since 1970-01-01, in this computer's time zone.
    pub day: DayNumber,
    pub active_s: u64,
    pub sent: u64,
    pub received: u64,
    pub blocked: u64,
}

/// A harness by its id (its icon) and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarnessTag {
    pub id: &'static str,
    pub title: &'static str,
}

/// What refused: a preset by its harness's name, or a host of the profile's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefusedView {
    pub name: String,
    pub count: u64,
}

/// A refuser as the page names it.
pub fn refuser_name(r: &Refuser) -> String {
    match r {
        Refuser::Preset(id) => Harness::from_id(id).map_or_else(|| id.clone(), |h| h.title().to_owned()),
        Refuser::Host(host) => host.clone(),
    }
}

/// The days of `a` from `from` on, and what refused over them.
fn days(a: &Activity, from: DayNumber) -> (Vec<DayView>, Vec<RefusedView>) {
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    let days = a
        .since(from)
        .map(|d| {
            for r in &d.blocked_by {
                *by.entry(refuser_name(&r.by)).or_default() += r.count;
            }
            DayView {
                day: d.day,
                active_s: d.active_s,
                sent: d.sent,
                received: d.received,
                blocked: d.blocked,
            }
        })
        .collect();
    let mut blocked_by: Vec<RefusedView> = by
        .into_iter()
        .map(|(name, count)| RefusedView { name, count })
        .collect();
    blocked_by.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    (days, blocked_by)
}

/// Installed harnesses the catalog has another version of.
fn updates(p: &Profile) -> usize {
    p.harnesses
        .iter()
        .filter(|(h, v)| h.package().version != v.as_str())
        .count()
}

fn glance(
    shared: &Shared,
    p: &Profile,
    from: DayNumber,
    disk_bytes: Option<u64>,
) -> CommandResult<GlanceView> {
    let status = shared
        .core
        .runtime
        .reported_status_for(p)
        .map_err(|e| AppError::at("machine status", e))?;
    let running = matches!(status, RuntimeStatus::Running { .. });
    let activity = shared.core.logs.activity(&p.id)?;
    let (days, blocked_by) = days(&activity, from);
    let id = p.id.as_str();
    let check = shared.machines.check(id);
    Ok(GlanceView {
        id: id.to_owned(),
        days,
        busy_since: activity.busy_since.filter(|_| running),
        last_used: activity.last_used,
        blocked_by,
        harnesses: p
            .harnesses
            .keys()
            .map(|h| HarnessTag {
                id: h.id(),
                title: h.title(),
            })
            .collect(),
        updates: updates(p),
        checked: check.is_some(),
        leak: check.is_some_and(|c| !c.ok),
        disk_bytes,
    })
}

/// Every profile at a glance, its days from `from` (the page's day six days
/// back) on.
#[tauri::command]
pub async fn overview(app: AppHandle, from: DayNumber) -> CommandResult<OverviewView> {
    off_main::run(app, move |_, shared| {
        let profiles = shared.core.profile_service().list()?;
        let mut disk = DiskView {
            images: shared.core.image_service().stored_bytes()?,
            ..DiskView::default()
        };
        let mut glances = Vec::with_capacity(profiles.len());
        for p in &profiles {
            let used_bytes = shared
                .core
                .disks
                .used_bytes_for(p)
                .map_err(|e| AppError::at("read the disk's size", e))?;
            disk.profiles += used_bytes.unwrap_or_default();
            glances.push(glance(shared, p, from, used_bytes)?);
        }
        Ok(OverviewView {
            profiles: glances,
            disk,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_days_asked_for_and_what_refused_over_them_most_first() {
        let mut a = Activity::default();
        a.add_active(99, 60);
        a.add_blocked(99, Refuser::Host("old.example".into()));
        for _ in 0..3 {
            a.add_blocked(100, Refuser::Host("ads.example".into()));
        }
        a.add_blocked(101, Refuser::Preset("claude-code".into()));
        a.add_traffic(101, 5, 7);
        let (days, by) = days(&a, 100);
        assert_eq!(days.iter().map(|d| d.day).collect::<Vec<_>>(), [100, 101]);
        assert_eq!((days[1].sent, days[1].received, days[1].blocked), (5, 7, 1));
        let names: Vec<_> = by.iter().map(|r| (r.name.as_str(), r.count)).collect();
        assert_eq!(names, [("ads.example", 3), ("Claude Code", 1)]);
    }
}
