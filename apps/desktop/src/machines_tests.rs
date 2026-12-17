use anclav_app::MachinePhase;

use super::*;

#[test]
fn one_start_or_stop_at_a_time_per_machine() {
    let m = Machines::default();
    let work = m.begin("work", Doing::Starting).unwrap();
    assert!(m.begin("work", Doing::Stopping).is_err());
    let _other = m.begin("other", Doing::Stopping).unwrap();
    assert_eq!(m.doing("work"), Some(Doing::Starting));
    drop(work);
    assert_eq!(m.doing("work"), None);
    let _work = m.begin("work", Doing::Stopping).unwrap();
}

#[test]
fn a_machine_that_becomes_ready_has_its_agent_entries_written_again() {
    let work = views::tests::profile("work");
    let row = |state| {
        let mut s = views::summary(
            &work,
            &RuntimeStatus::Stopped {
                last: None,
                applied_revision: None,
                error: None,
                idle: false,
            },
            None,
        );
        s.state = state;
        s
    };
    let booting = [row(views::ProfileState::Starting)];
    let ready = [row(views::ProfileState::Running)];
    assert!(machines_moved(&booting, &ready), "booting, then ready");
    assert!(machines_moved(&[], &booting), "the first list");
    let mut waiting = ready.clone();
    waiting[0].browser.waiting = true;
    assert!(
        !machines_moved(&ready, &waiting),
        "a page in its browser changes nothing"
    );
}

impl Machines {
    pub(crate) fn seed_rows_for_tests(&self, rows: Vec<(String, Row)>) {
        let mut slot = Some(rows);
        locked(&self.rows).refresh(&Scope::All, || slot.take(), |_| None);
    }

    pub(crate) fn row_for_tests(&self, profile: &Profile, status: Result<RuntimeStatus, AppError>) -> Row {
        profile_rows::row_of(profile, status, self.doing(profile.id.as_str()))
    }
}

#[test]
fn a_status_that_cannot_be_read_shows_in_its_own_row() {
    let profile = views::tests::profile("work");
    let error = AppError::NotFound(profile.id.clone());
    let row = Machines::default().row_for_tests(&profile, Err(error));
    assert_eq!(row.summary.state, views::ProfileState::Failed);
    assert!(row.projects.is_empty());
}

#[test]
fn cached_list_returns_none_until_initialized_then_cached_summaries_and_servers() {
    let m = Machines::default();
    assert!(m.cached_list().is_none());
    let local = views::tests::profile("local-a");
    let mut remote = views::tests::profile("remote-a");
    remote.location = Location::Server(anclav_domain::ServerId::generate(
        &mut <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(5),
    ));
    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    m.seed_rows_for_tests(vec![
        (local.id.to_string(), m.row_for_tests(&local, Ok(stopped.clone()))),
        (remote.id.to_string(), m.row_for_tests(&remote, Ok(stopped))),
    ]);
    let (list, servers) = m.cached_list().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(servers, vec![remote.id]);
}

#[test]
fn track_grace_edge_triggers_once_until_profile_leaves_grace() {
    let m = Machines::default();
    assert!(!m.track_grace("work", false));
    assert!(m.track_grace("work", true), "freshly entered Grace");
    assert!(!m.track_grace("work", true), "still in Grace: no repeat");
    assert!(m.track_grace("other", true), "independent per profile");
    assert!(!m.track_grace("work", false), "left Grace");
    assert!(
        m.track_grace("work", true),
        "re-entered Grace after snooze/activity"
    );
}

fn test_core(dir: &std::path::Path) -> Core {
    let layout = anclav_store_fs::Layout::new(dir);
    let vault = anclav_store_fs::Vault::for_tests(&layout, anclav_store_fs::ProgramDirs::only(Vec::new()));
    Core::new(
        layout,
        vault,
        std::path::PathBuf::new(),
        std::path::PathBuf::new(),
    )
}

#[test]
fn auto_stopped_cache_applies_low_battery_and_clears_on_running_or_manual_clear() {
    let tmp = tempfile::tempdir().unwrap();
    let core = test_core(tmp.path());
    let profile = views::tests::profile("work");
    let stopped = RuntimeStatus::Stopped {
        last: Some(MachinePhase::Stopping),
        applied_revision: Some(1),
        error: None,
        idle: false,
    };
    let m = Machines::default();
    m.set_auto_stopped(
        "work",
        views::AutoStop {
            reason: views::StopReason::LowBattery,
            battery_percent: Some(15),
        },
    );
    let mut sum = views::summary(&profile, &stopped, None);
    m.apply_stop_reason(&core, &profile.id, &mut sum);
    assert_eq!(sum.stop_reason, Some(views::StopReason::LowBattery));
    assert_eq!(sum.stop_battery_percent, Some(15));
    assert!(!sum.stopped_idle);

    // Transition to Running clears the cached auto-stop reason.
    sum.state = views::ProfileState::Running;
    m.apply_stop_reason(&core, &profile.id, &mut sum);
    assert_eq!(sum.stop_reason, None);
    assert_eq!(sum.stop_battery_percent, None);

    // Subsequent manual stop stays clean (no stale lowBattery reason).
    let mut manual = views::summary(&profile, &stopped, None);
    m.apply_stop_reason(&core, &profile.id, &mut manual);
    assert_eq!(manual.stop_reason, None);
    assert_eq!(manual.stop_battery_percent, None);
}

#[test]
fn auto_stopped_cold_start_reads_latest_event_once() {
    let tmp = tempfile::tempdir().unwrap();
    let core = test_core(tmp.path());
    let profile = views::tests::profile("work");
    std::fs::create_dir_all(core.layout.profile(&profile.id)).unwrap();
    core.events
        .person(&profile.id, anclav_app::PersonDid::AutoStoppedLowBattery(12))
        .unwrap();
    let stopped = RuntimeStatus::Stopped {
        last: Some(MachinePhase::Stopping),
        applied_revision: Some(1),
        error: None,
        idle: false,
    };
    let m = Machines::default();
    let mut sum = views::summary(&profile, &stopped, None);
    m.apply_stop_reason(&core, &profile.id, &mut sum);
    assert_eq!(sum.stop_reason, Some(views::StopReason::LowBattery));
    assert_eq!(sum.stop_battery_percent, Some(12));
}

#[test]
fn auto_stopped_prunes_deleted_profiles_and_forgets_explicitly() {
    let m = Machines::default();
    let keep = views::tests::profile("keep");
    let drop_a = views::tests::profile("drop-a");
    let drop_b = views::tests::profile("drop-b");
    let low = views::AutoStop {
        reason: views::StopReason::LowBattery,
        battery_percent: Some(10),
    };
    m.set_auto_stopped(keep.id.as_str(), low);
    m.set_auto_stopped(drop_a.id.as_str(), low);
    m.set_auto_stopped(drop_b.id.as_str(), low);

    m.forget_auto_stopped(drop_a.id.as_str());
    assert!(!locked(&m.auto_stopped).contains_key("drop-a"));

    let stopped = RuntimeStatus::Stopped {
        last: None,
        applied_revision: None,
        error: None,
        idle: false,
    };
    let live = vec![views::summary(&keep, &stopped, None)];
    m.prune_auto_stopped(&live);
    assert!(locked(&m.auto_stopped).contains_key("keep"));
    assert!(!locked(&m.auto_stopped).contains_key("drop-b"));
}
