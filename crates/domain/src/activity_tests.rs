use super::*;

const TODAY: DayNumber = 20_432;

fn host(name: &str) -> Refuser {
    Refuser::Host(name.to_owned())
}

#[test]
fn a_new_day_starts_its_own_totals() {
    let mut a = Activity::default();
    a.add_active(TODAY - 1, 600);
    a.add_traffic(TODAY - 1, 10, 20);
    a.add_active(TODAY, 60);
    a.add_traffic(TODAY, 1, 2);
    a.add_traffic(TODAY, 1, 2);
    let days: Vec<_> = a
        .days
        .iter()
        .map(|d| (d.day, d.active_s, d.sent, d.received))
        .collect();
    assert_eq!(days, [(TODAY - 1, 600, 10, 20), (TODAY, 60, 2, 4)]);
}

#[test]
fn a_late_count_for_an_earlier_day_lands_in_order() {
    let mut a = Activity::default();
    a.add_active(TODAY, 1);
    a.add_active(TODAY - 2, 1);
    a.add_active(TODAY - 1, 1);
    let days: Vec<_> = a.days.iter().map(|d| d.day).collect();
    assert_eq!(days, [TODAY - 2, TODAY - 1, TODAY]);
}

#[test]
fn only_the_kept_days_stay() {
    let mut a = Activity::default();
    for day in (TODAY - 200)..=TODAY {
        a.add_active(day, 1);
    }
    assert_eq!(a.days.len(), KEPT_DAYS as usize);
    assert_eq!(a.days[0].day, TODAY - KEPT_DAYS + 1);
    a.add_active(TODAY - KEPT_DAYS, 5);
    assert_eq!(
        a.days[0].day,
        TODAY - KEPT_DAYS + 1,
        "a day past the window is not counted"
    );
}

#[test]
fn what_refused_is_named_for_a_week_then_only_counted() {
    let mut a = Activity::default();
    a.add_blocked(TODAY - NAMED_DAYS, host("ads.example"));
    a.add_blocked(TODAY - 1, host("ads.example"));
    a.add_blocked(TODAY, Refuser::Preset("claude-code".into()));
    let old = &a.days[0];
    assert_eq!(
        (old.blocked, old.blocked_by.len()),
        (1, 0),
        "a week ago: counted, unnamed"
    );
    assert_eq!(
        a.days[1].blocked_by,
        [RefusedBy {
            by: host("ads.example"),
            count: 1
        }]
    );
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(json.matches("ads.example").count(), 1, "{json}");
}

#[test]
fn a_day_names_a_few_refusers_and_counts_the_rest() {
    let mut a = Activity::default();
    for i in 0..(NAMED_PER_DAY + 5) {
        a.add_blocked(TODAY, host(&format!("h{i}.example")));
    }
    a.add_blocked(TODAY, host("h0.example"));
    let d = &a.days[0];
    assert_eq!(d.blocked, NAMED_PER_DAY as u64 + 6);
    assert_eq!(d.blocked_by.len(), NAMED_PER_DAY);
    assert_eq!(d.blocked_by[0].count, 2);
}

#[test]
fn the_record_holds_counts_and_nothing_of_where_traffic_went() {
    let mut a = Activity::default();
    a.add_traffic(TODAY, 1_000, 2_000);
    a.add_active(TODAY, 30);
    a.last_used = Some(1_765_000_000);
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "days": [{"day": TODAY, "active_s": 30, "sent": 1000, "received": 2000, "blocked": 0}],
            "last_used": 1_765_000_000_u64,
        })
    );
    let back: Activity = serde_json::from_value(json).unwrap();
    assert_eq!(back, a);
}

#[test]
fn since_gives_the_days_from_the_first_asked() {
    let mut a = Activity::default();
    for day in (TODAY - 10)..=TODAY {
        a.add_active(day, 1);
    }
    assert_eq!(a.since(TODAY - 6).count(), 7);
}
